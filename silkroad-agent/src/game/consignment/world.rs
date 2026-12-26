//! World adapter. Reads run in the background. A change locks the bag and the
//! wallet, and the player sees it only after its transaction is stored.
use super::{
    catalog,
    store::{self, Change, Done, Failure, Filter, Offer, Party},
    Command, DEPOSIT_PERCENT, FEE_PERCENT, LISTING_LIMIT, PRICE_LIMIT, RATES, SELLING_SECONDS,
};
use crate::{
    comp::{
        gold::GoldPouch,
        inventory::PlayerInventory,
        net::Client,
        npc::NPC,
        player::{PendingReturnScroll, Player},
        pos::Position,
        GameEntity, Health,
    },
    event::ClientDisconnectedEvent,
    ext::DbPool,
    game::{
        exchange::{CommitError, Exchanges, OfferedItem, Outcome, Participant},
        logout::Logout,
        recovery::Recovery,
        target::MAX_TARGET_DISTANCE,
    },
    input::PlayerInputEvent,
    persistence::{flush_inventory, BalanceWrite, HeldForReload, ProgressionWrites, VitalWrites},
    server_plugin::ServerId,
    tasks::TaskCreator,
};
use bevy::{
    ecs::{query::QueryData, system::SystemParam},
    prelude::*,
};
use silkroad_game_base::{Inventory, MainInventorySlot, SpawningState};
use silkroad_protocol::consignment::*;
use silkroad_protocol::inventory::{
    ConsignmentErrorCode, ConsignmentList, ConsignmentResponse, ConsignmentResult,
};
use silkroad_protocol::world::CharacterPointsUpdate;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// NPC_OPEN_MARKET_JUEL. One stands in three of the towns.
pub(super) const MARKET_NPC: u32 = 33343;
/// Unanswered searches and lists per player.
const READ_LIMIT: usize = 4;
/// The degree list of the window ends with an entry for special items.
const SPECIAL_CLASS: u8 = 0x15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Register,
    Cancel,
    Buy,
    Settle,
}

pub(super) type Operation = BalanceWrite<Result<(Outcome, Done), Failure>, 1>;

pub(super) enum Answer {
    List(ConsignmentResponse),
    Details(ConsignmentDetailsResponse),
    Search(ConsignmentSearchResponse),
    Names(ConsignmentNameSearchResponse),
}

#[derive(Resource, Default)]
pub(super) struct Pending {
    pub writes: Vec<(Entity, Kind, Operation)>,
    reads: Vec<(Entity, Receiver<Answer>)>,
    /// The client asks for its own list once per loading screen, right after
    /// 34C6 (00FF5497, 00FF557D). The request can arrive before the player is ready.
    lists: HashSet<Entity>,
    /// The last search by name, because a page turn names only the page.
    names: HashMap<Entity, Vec<u32>>,
}

#[derive(QueryData)]
pub(super) struct Trader {
    player: &'static Player,
    client: &'static Client,
    health: &'static Health,
    position: &'static Position,
    gold: &'static GoldPouch,
    leaving: Has<Logout>,
    recovery: Has<Recovery>,
    returning: Has<PendingReturnScroll>,
}

#[derive(SystemParam)]
pub(super) struct Store<'w> {
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
    server: Res<'w, ServerId>,
    writes: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    pending: ResMut<'w, Pending>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn refuse(client: &Client, kind: Kind, code: u16) {
    match kind {
        Kind::Register => client.send(ConsignmentRegisterResponse::Failure { code }),
        Kind::Cancel => client.send(ConsignmentCancelResponse::Failure { code }),
        Kind::Buy => client.send(ConsignmentBuyResponse::Failure { code }),
        Kind::Settle => client.send(ConsignmentSettleResponse::Failure { code }),
    }
}

/// The answer when the request could not be served right now.
fn unavailable(kind: Kind) -> u16 {
    match kind {
        Kind::Register => error::NOT_FOR_SALE,
        Kind::Cancel => error::CANNOT_CANCEL,
        Kind::Buy => error::NO_LONGER_FOR_SALE,
        Kind::Settle => error::ALREADY_SETTLED,
    }
}

/// Check every offer against the bag. Only the server's own category counts.
pub(super) fn offers(bag: &Inventory, request: &ConsignmentRegister) -> Result<Vec<Offer>, u16> {
    if request.offers.is_empty() || request.offers.len() > LISTING_LIMIT {
        return Err(error::NOT_FOR_SALE);
    }
    let mut seen = HashSet::new();
    request
        .offers
        .iter()
        .map(|offer| {
            let item = OfferedItem::from_bag(bag, offer.bag_slot).map_err(|_| error::NOT_FOR_SALE)?;
            let slot = MainInventorySlot::Bag(item.slot);
            // The client clears the whole bag slot, so a part cannot be offered.
            if !seen.insert(offer.bag_slot) || offer.reference != item.reference || offer.amount != item.data.amount() {
                return Err(error::NOT_FOR_SALE);
            }
            if !(1..=PRICE_LIMIT).contains(&offer.price) {
                return Err(error::PRICE_OUT_OF_RANGE);
            }
            let reference = bag.get_item_at(slot).ok_or(error::NOT_FOR_SALE)?.reference;
            Ok(Offer {
                bag_slot: slot,
                category: catalog::category(reference).ok_or(error::NOT_FOR_SALE)?,
                degree: catalog::degree(reference),
                reference: item.reference,
                price: offer.price,
                deposit: offer.price * DEPOSIT_PERCENT / 100,
                fee: offer.price * FEE_PERCENT / 100,
            })
        })
        .collect()
}

fn plan(bag: &Inventory, command: &Command) -> Option<(Kind, Result<Change, u16>)> {
    Some(match command {
        Command::Register(request) => (
            Kind::Register,
            offers(bag, request).map(|offers| Change::Register { offers, ends_at: now() + SELLING_SECONDS }),
        ),
        Command::Cancel(request) => (
            Kind::Cancel,
            Ok(Change::Cancel(match *request {
                ConsignmentCancel::All => None,
                ConsignmentCancel::One { listing } => Some(listing),
            })),
        ),
        Command::Buy(request) => {
            (Kind::Buy, Ok(Change::Buy { listing: request.listing, reference: request.reference }))
        },
        Command::Settle(request) => {
            let ids: HashSet<_> = request.listings.iter().copied().collect();
            let valid = !ids.is_empty() && ids.len() == request.listings.len() && ids.len() <= LISTING_LIMIT;
            (Kind::Settle, valid.then(|| Change::Settle(request.listings.clone())).ok_or(error::ALREADY_SETTLED))
        },
        _ => return None,
    })
}

/// `None` for a page turn without a search before it.
pub(super) fn category_filter(request: &ConsignmentSearch) -> Result<Option<Filter>, u16> {
    if !(1..=64).contains(&request.category) {
        return Err(error::INVALID_SEARCH);
    }
    match request.degree {
        0..=catalog::DEGREES => {
            Ok(Some(Filter::Category { category: request.category, degree: request.degree }))
        },
        // Which items count as special is unknown, so nothing is found.
        SPECIAL_CLASS => Ok(None),
        _ => Err(error::INVALID_SEARCH),
    }
}

pub(super) fn serve(
    traders: Query<Trader>,
    mut bags: Query<&mut PlayerInventory>,
    npcs: Query<(&GameEntity, &Position), With<NPC>>,
    exchanges: Res<Exchanges>,
    careers: Query<(), With<crate::game::jobs::Career>>,
    mut store: Store,
    mut lists: MessageReader<PlayerInputEvent<ConsignmentList>>,
    mut requests: MessageReader<PlayerInputEvent<Command>>,
) {
    let Store { tasks, pool, server, writes, vitals, pending } = &mut store;
    let Pending { writes: jobs, reads, lists: asked, names } = &mut **pending;
    names.retain(|&player, _| traders.contains(player));
    let server = i32::from(server.0);
    let finished = |player: Entity| {
        traders.get(player).ok().filter(|trader| trader.player.character.state == SpawningState::Finished)
    };
    let mut read = |player: Entity, answer: std::pin::Pin<Box<dyn Future<Output = Answer> + Send>>| {
        // Only a client that floods the server gets here.
        if reads.iter().filter(|(other, _)| *other == player).count() >= READ_LIMIT {
            return;
        }
        let (reply, result) = tokio::sync::oneshot::channel();
        tasks.spawn(async move {
            let _ = reply.send(answer.await);
        });
        reads.push((player, result));
    };

    asked.extend(lists.read().map(|request| request.player));
    asked.retain(|&player| traders.contains(player));
    let ready: Vec<_> = asked.iter().copied().filter(|&player| finished(player).is_some()).collect();
    for player in ready {
        asked.remove(&player);
        let Some(trader) = finished(player) else { continue };
        // Without the rates the client shows a deposit of 0.
        trader.client.send(RATES);
        let (pool, seller) = ((***pool).clone(), trader.player.character.id as i32);
        read(
            player,
            Box::pin(async move {
                Answer::List(ConsignmentResponse::new(match store::own(&pool, server, seller, now()).await {
                    Ok(items) => ConsignmentResult::success(items),
                    Err(error) => {
                        tracing::warn!(%error, "Consignment list failed");
                        ConsignmentResult::error(ConsignmentErrorCode::ListUnavailable)
                    },
                }))
            }),
        );
    }

    for request in requests.read() {
        let player = request.player;
        let Some(trader) = finished(player) else { continue };
        let client = trader.client;
        let pool = (***pool).clone();
        match &request.input {
            Command::Close => {
                names.remove(&player);
                client.send(ConsignmentCloseResponse::Success);
                continue;
            },
            Command::Details(request) => {
                let request = request.clone();
                let owner = (request.view == 1).then_some(trader.player.character.id as i32);
                read(
                    player,
                    Box::pin(async move {
                        let found = store::details(&pool, server, request.listing, owner).await;
                        Answer::Details(match found {
                            Ok(Some((seller, item))) => ConsignmentDetailsResponse::Success {
                                view: request.view,
                                seller,
                                listing: request.listing,
                                item,
                            },
                            _ => ConsignmentDetailsResponse::Failure { code: error::NO_LONGER_FOR_SALE },
                        })
                    }),
                );
                continue;
            },
            Command::Search(request) => {
                let page = request.page;
                let filter = category_filter(request);
                read(
                    player,
                    Box::pin(async move {
                        Answer::Search(match find(&pool, server, filter, page).await {
                            Ok(page) => ConsignmentSearchResponse::Success { page },
                            Err(code) => ConsignmentSearchResponse::Failure { code },
                        })
                    }),
                );
                continue;
            },
            Command::SearchNames(request) => {
                if let Some(terms) = &request.terms {
                    names.insert(player, terms.references.clone());
                }
                let items = names.get(&player).filter(|items| !items.is_empty()).cloned();
                let page = request.page;
                read(
                    player,
                    Box::pin(async move {
                        Answer::Names(match find(&pool, server, Ok(items.map(Filter::Items)), page).await {
                            Ok(page) => ConsignmentNameSearchResponse::Success { page },
                            Err(code) => ConsignmentNameSearchResponse::Failure { code },
                        })
                    }),
                );
                continue;
            },
            _ => {},
        }

        let Ok(mut bag) = bags.get_mut(player) else { continue };
        let Some((kind, change)) = plan(&bag, &request.input) else { continue };
        let near = npcs.iter().any(|(npc, position)| {
            npc.ref_id == MARKET_NPC && trader.position.distance_to(position) < MAX_TARGET_DISTANCE
        });
        if !near
            || bag.busy()
            // "While assuming a Job, you cannot engage in consignment." (00D2E8D1)
            || (careers.contains(player) && crate::game::jobs::side_of(&bag).is_some())
            || exchanges.busy(player)
            || trader.health.is_dead()
            || trader.leaving
            || trader.recovery
            || trader.returning
        {
            refuse(client, kind, unavailable(kind));
            continue;
        }
        let change = match change {
            Ok(change) => change,
            Err(code) => {
                refuse(client, kind, code);
                continue;
            },
        };
        let (account, character) = (trader.player.user.id, trader.player.character.id);
        let gold = trader.gold.amount();
        let participant =
            Participant { entity: player, account, character: character as i32, gold, inventory: &bag };
        let Ok(snapshot) = participant.snapshot() else {
            refuse(client, kind, unavailable(kind));
            continue;
        };
        let party = Party {
            snapshot,
            live: Outcome { gold, inventory: bag.preview() },
            account,
            character: character as i32,
            server,
        };
        flush_inventory(writes, tasks, &pool, trader.player, &mut bag);
        let write = writes.enqueue_wallet(vitals, tasks, account, character, async move {
            store::change(&pool, party, change, now()).await
        });
        match write {
            Some(write) => {
                bag.market_held = true;
                jobs.push((player, kind, write));
            },
            None => refuse(client, kind, unavailable(kind)),
        }
    }
}

async fn find(
    pool: &sqlx::PgPool,
    server: i32,
    filter: Result<Option<Filter>, u16>,
    page: u8,
) -> Result<ConsignmentPage, u16> {
    let Some(filter) = filter? else { return Ok(ConsignmentPage::new(0, Vec::new())) };
    store::search(pool, server, &filter, page, now()).await.map_err(|error| {
        tracing::warn!(%error, "Consignment search failed");
        error::INVALID_SEARCH
    })
}

/// A player gets answers in the order of the requests.
pub(super) fn finish_reads(mut pending: ResMut<Pending>, clients: Query<&Client>) {
    let mut waiting = HashSet::new();
    pending.reads.retain_mut(|(player, result)| {
        let Ok(client) = clients.get(*player) else { return false };
        if waiting.contains(player) {
            return true;
        }
        match result.try_recv() {
            Err(TryRecvError::Empty) => {
                waiting.insert(*player);
                return true;
            },
            Err(TryRecvError::Closed) => {},
            Ok(Answer::List(packet)) => client.send(packet),
            Ok(Answer::Details(packet)) => client.send(packet),
            Ok(Answer::Search(packet)) => client.send(packet),
            Ok(Answer::Names(packet)) => client.send(packet),
        }
        false
    });
}

pub(super) fn reconcile(
    mut pending: ResMut<Pending>,
    mut vitals: ResMut<VitalWrites>,
    mut players: Query<(&Player, Option<&Client>, &mut PlayerInventory, &mut GoldPouch)>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
    mut commands: Commands,
) {
    for i in (0..pending.writes.len()).rev() {
        let result = match pending.writes[i].2.result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => Err(CommitError::Stale.into()),
            Ok(result) => result,
        };
        let (entity, kind, write) = pending.writes.swap_remove(i);
        let sold = match result {
            Err(Failure::Commit(CommitError::Stale | CommitError::Uncertain(_))) => {
                tracing::warn!(?kind, "Consignment change is in an unknown state. Reloading the player.");
                let (_, hold) = write.into_parts();
                // The bag and the wallet stay locked until the final save.
                if let Ok(mut player) = commands.get_entity(entity) {
                    player.try_insert(HeldForReload(hold));
                    disconnect.write(ClientDisconnectedEvent(entity));
                }
                continue;
            },
            Err(failure) => {
                let code = match failure {
                    Failure::Refused(code) => code,
                    Failure::Commit(error) => {
                        tracing::warn!(?kind, %error, "Consignment change rolled back");
                        unavailable(kind)
                    },
                };
                if let Ok((_, client, mut bag, _)) = players.get_mut(entity) {
                    bag.market_held = false;
                    if let Some(client) = client {
                        refuse(client, kind, code);
                    }
                }
                None
            },
            Ok((outcome, done)) => {
                let mut client = None;
                if let Ok((_, found, mut bag, mut wallet)) = players.get_mut(entity) {
                    bag.apply_quest_inventory(outcome.inventory);
                    bag.market_held = false;
                    // The client reads its own gold when B50A arrives (00F1FA00), so the
                    // new amount goes first and is not sent a second time by the sync.
                    *wallet.bypass_change_detection() = GoldPouch::new(outcome.gold);
                    if let Some(client) = found {
                        client.send(CharacterPointsUpdate::Gold { amount: outcome.gold, display: true });
                    }
                    client = found;
                }
                report(client, done)
            },
        };
        write.release(&mut vitals);
        if let Some((seller, notice)) = sold {
            if let Some(client) =
                players.iter().find(|(player, ..)| player.character.id == seller).and_then(|(_, client, ..)| client)
            {
                client.send(ConsignmentNotices { rows: vec![notice] });
            }
        }
    }
}

/// Returns the seller and the notice after a purchase.
fn report(client: Option<&Client>, done: Done) -> Option<(u32, ConsignmentNotice)> {
    match done {
        Done::Registered(rows) => {
            client?.send(ConsignmentRegisterResponse::Success { rows });
        },
        Done::Returned(rows) => {
            client?.send(ConsignmentCancelResponse::Success { rows });
        },
        Done::Settled(listings) => {
            client?.send(ConsignmentSettleResponse::Success { listings });
        },
        Done::Bought { listing, bag_slot, item, seller, ends_at } => {
            let reference = item.content.res_id;
            if let Some(client) = client {
                client.send(ConsignmentBuyResponse::Success { listing, bag_slot, item });
            }
            return Some((seller, ConsignmentNotice { listing, reference, state: state::SOLD, ends_at }));
        },
    }
    None
}
