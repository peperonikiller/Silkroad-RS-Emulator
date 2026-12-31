use super::store::{self, Actor, Outcome, Write};
use super::*;
use crate::comp::gold::GoldPouch;
use crate::comp::net::Client;
use crate::comp::npc::NPC;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::companions::{is_trade_goods, PetKeeper};
use crate::game::exchange::Exchanges;
use crate::game::recovery::Recovery;
use crate::game::target::MAX_TARGET_DISTANCE;
use crate::game::titles::{catalog::Deed, Achieved};
use crate::login::job_distribution::JobDistribution;
use crate::login::names::check_new_name;
use crate::persistence::{flush_inventory, BalanceWrite, HeldForReload, ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData};
use silkroad_game_base::{InventoryChange, SpawningState};
use silkroad_protocol::jobs::{JobError, JobResponse};
use tokio::sync::oneshot::error::TryRecvError;

/// Stated by the client's question before it asks.
pub(super) const LEAVE_FEE: u64 = 10_000_000;

pub(super) struct Change {
    pub player: Entity,
    pub character: u32,
    pub request: JobRequest,
    pub write: Write,
    pub result: BalanceWrite<Outcome, 1>,
    pub outcome: Option<Outcome>,
}

#[derive(Resource, Default)]
pub(crate) struct Pending(pub(super) Vec<Change>);

#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Worker {
    client: &'static Client,
    player: &'static mut Player,
    career: &'static mut Career,
    health: &'static Health,
    position: &'static Position,
    gold: &'static mut GoldPouch,
    bag: &'static mut PlayerInventory,
    recovering: Has<Recovery>,
    pets: Option<&'static mut PetKeeper>,
    book: Option<&'static crate::comp::skill::SkillBook>,
    quests: Option<&'static crate::game::quest::QuestJournal>,
}

#[derive(SystemParam)]
pub(crate) struct Store<'w> {
    pending: ResMut<'w, Pending>,
    writes: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

/// Apply finished transactions. The bag and wallet stay locked while a teleport
/// is running, so that the client learns about the change exactly once.
pub(super) fn settle(
    mut pending: ResMut<Pending>,
    mut workers: Query<Worker>,
    mut distribution: ResMut<JobDistribution>,
    mut commands: Commands,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    let waiting = std::mem::take(&mut pending.0);
    for mut change in waiting {
        if change.outcome.is_none() {
            change.outcome = match change.result.result.try_recv() {
                Err(TryRecvError::Empty) => None,
                result => Some(result.unwrap_or(Outcome::Reload)),
            };
            if change.outcome == Some(Outcome::Stored) && matches!(change.write, Write::Leave { .. }) {
                distribution.invalidate();
            }
        }
        let Some(outcome) = change.outcome else {
            pending.0.push(change);
            continue;
        };
        let Ok(mut worker) = workers.get_mut(change.player) else { continue };
        if worker.player.character.id != change.character {
            continue;
        }
        if outcome == Outcome::Reload {
            tracing::warn!(character = change.character, "Job change was not acknowledged. Reload required.");
            commands.entity(change.player).try_insert(HeldForReload(change.result.into_parts().1));
            disconnect.write(ClientDisconnectedEvent(change.player));
            continue;
        }
        if worker.recovering || worker.player.character.state != SpawningState::Finished {
            pending.0.push(change);
            continue;
        }
        worker.bag.quest_pending = false;
        let reply = match (outcome, change.write) {
            (Outcome::Refused(error), _) => JobResponse::failure(&change.request, error),
            (_, Write::Leave { fee, .. }) => {
                worker.gold.spend(fee);
                worker.player.user.job = 0;
                let shown = worker.career.shown;
                *worker.career = Career { shown, boxes: worker.career.boxes, ..Career::default() };
                JobResponse::left()
            },
            (_, Write::Trade(trade)) => {
                let deed = match trade {
                    runs::Trade::Collect => Some(Deed::Consignment),
                    runs::Trade::Deliver(_) => Some(Deed::TargetTrade),
                    _ => None,
                };
                if let Some(deed) = deed {
                    commands.write_message(Achieved { player: change.player, deed });
                }
                // A death can have reserved the sack for scattering while the
                // database write was in flight. Never restore its contents here.
                if trade.consumes() {
                    sack::clear_slots(worker.client, worker.career.boxes);
                    worker.career.boxes = 0;
                }
                if trade.target() {
                    worker.career.target_trade = matches!(trade, runs::Trade::Start(_)) && worker.career.boxes > 0;
                    if worker.career.target_trade && worker.player.user.job == 2 {
                        worker.client.send(silkroad_protocol::chat::ChatUpdate::new(
                            silkroad_protocol::chat::ChatSource::Notice,
                            "Thief Town delivery: dismiss your Bugle first. Travel on foot via Yumi or Kartino, or use a Thief Den Return Scroll. Settle at the Stolen Goods Dealer.".into(),
                        ));
                    }
                    if let Some(keeper) = worker.pets.as_deref_mut() {
                        keeper.target_trade = worker.career.target_trade;
                    }
                }
                if let Outcome::Paid(gain) = outcome {
                    worker.client.send(worker.career.grown(gain));
                }
                if trade.pays() {
                    worker.client.send(silkroad_protocol::item_chest::ItemChestNotify);
                }
                JobResponse::trade(&change.request)
            },
            (_, Write::Alias(alias)) => {
                worker.career.alias = Some(alias.clone());
                JobResponse::alias(alias)
            },
            (_, Write::Promote { to, fee, bag, .. }) => {
                worker.gold.spend(fee);
                worker.career.rank = to;
                for change in bag.iter() {
                    match change {
                        InventoryChange::AddItem { slot, item } => {
                            let _ = worker.bag.put_item_at(*slot, *item);
                        },
                        InventoryChange::RemoveItem { slot } => {
                            worker.bag.remove_from_slot(*slot);
                        },
                        _ => {},
                    }
                }
                JobResponse::promoted(to)
            },
        };
        worker.client.send(reply);
        // Dropping the write lets snapshots save the wallet again.
    }
}

pub(super) fn requests(
    mut events: MessageReader<PlayerInputEvent<JobRequest>>,
    mut workers: Query<Worker>,
    npcs: Query<(&NPC, &Position, Option<&crate::comp::GameEntity>)>,
    lookup: Res<EntityLookup>,
    companions: Option<Res<crate::game::companions::Companions>>,
    exchanges: Res<Exchanges>,
    settings: Res<GameConfig>,
    mut store: Store,
) {
    for event in events.read() {
        // Investments and target trades belong to a system of their own.
        if event.input.action() >= 4 && !settings.systems.job_progress {
            continue;
        }
        let Ok(mut worker) = workers.get_mut(event.player) else { continue };
        let request = &event.input;
        let refuse = |error| JobResponse::failure(request, error);
        if worker.recovering
            || worker.player.character.state != SpawningState::Finished
            || worker.health.is_dead()
            || worker.bag.busy()
            || exchanges.busy(event.player)
        {
            worker.client.send(refuse(JobError::InvalidOperation));
            continue;
        }
        let manager = lookup.get_entity_for_id(request.npc()).and_then(|npc| npcs.get(npc).ok());
        let plan = match manager {
            None => Err(JobError::InvalidTarget),
            Some((_, position, _)) if position.copy_number() != worker.position.copy_number()
                || position.distance_to(worker.position) >= MAX_TARGET_DISTANCE => Err(JobError::TooFar),
            Some((npc, _, object)) => plan(&worker, npc.option_mask, object.map(|o| o.ref_id), request),
        };
        let write = match plan {
            Ok(write) => write,
            Err(error) => {
                worker.client.send(refuse(error));
                continue;
            },
        };
        // Thieves register on foot. Their Bugle must be learned and their
        // transport slot free so they can summon it on leaving town.
        let register_on_foot = worker.player.user.job == 2
            && matches!(&write, Write::Trade(runs::Trade::Start(_)));
        if register_on_foot && (!worker.book.is_some_and(|book| book.entries().any(|(group, rank)| group == 984 && rank > 0))
            || !worker.pets.as_ref().is_some_and(|k| !k.has_cargo() || k.has_bugle_cart())) {
            worker.client.send(refuse(JobError::InvalidOperation));
            continue;
        }
        if worker.player.user.job != 2 && matches!(&write, Write::Trade(trade) if trade.target())
            && !manager.is_some_and(|(_, position, _)| companions.as_ref()
                .is_some_and(|pets| pets.bugle_near(event.player, position)))
        {
            worker.client.send(refuse(JobError::InvalidOperation));
            continue;
        }
        let player = &*worker.player;
        let actor = Actor {
            account: player.user.id,
            character: player.character.id,
            job: player.user.job,
            gold: worker.gold.amount(),
        };
        flush_inventory(&mut store.writes, &store.tasks, &store.pool, player, &mut worker.bag);
        let (pool, stored) = ((**store.pool).clone(), write.clone());
        let work = async move { store::commit(&pool, actor, &stored).await };
        let result =
            store.writes.enqueue_wallet(&mut store.vitals, &store.tasks, actor.account, actor.character, work);
        let Some(result) = result else {
            worker.client.send(refuse(JobError::InvalidOperation));
            continue;
        };
        worker.bag.quest_pending = true;
        store.pending.0.push(Change {
            player: event.player,
            character: actor.character,
            request: request.clone(),
            write,
            result,
            outcome: None,
        });
    }
}

fn plan(worker: &WorkerItem, options: u64, npc: Option<u32>, request: &JobRequest) -> Result<Write, JobError> {
    let job = worker.player.user.job;
    if job_type(job) == JobType::None {
        return Err(JobError::NoJob);
    }
    if npc == Some(2177) && (worker.position.location().region().id() != 24758
        || !matches!(request, JobRequest::FinishTargetTrade {..})) {
        return Err(JobError::InvalidTarget);
    }
    if options & option_of(job) == 0 {
        return Err(JobError::InvalidTarget);
    }
    let dressed = side_of(&worker.bag).is_some();
    let career = &*worker.career;
    match request {
        JobRequest::SetAlias { alias, .. } => {
            if dressed {
                return Err(JobError::OutfitWorn);
            }
            // The client counts one alias for each job. A new one costs a permit.
            if career.alias.is_some() {
                return Err(JobError::InvalidOperation);
            }
            // Local choice: the same rules as for character names.
            if check_new_name(alias).is_err() {
                return Err(JobError::AliasNotAllowed);
            }
            Ok(Write::Alias(alias.to_string()))
        },
        JobRequest::Leave { .. } => {
            if dressed {
                return Err(JobError::LeaveWithOutfit);
            }
            if worker.bag.job_items().next().is_some() {
                return Err(JobError::LeaveWithEquipment);
            }
            // Without a job nobody could sell these goods.
            if worker.pets.as_deref().is_some_and(PetKeeper::leads_transport) {
                return Err(JobError::TransportOut);
            }
            if worker.pets.as_deref().is_some_and(PetKeeper::has_cargo) {
                return Err(JobError::TradeUnfinished);
            }
            if worker.gold.amount() < LEAVE_FEE {
                return Err(JobError::NotEnoughGold);
            }
            let outfits = WorldData::items().iter().filter(|item| is_job_gear(item)).map(|item| item.common.ref_id as i32);
            // While transports are off nobody can sell, so goods do not count.
            let goods = WorldData::items().iter().filter(|item| worker.pets.is_some() && is_trade_goods(item));
            let goods = goods.map(|item| item.common.ref_id as i32).collect();
            Ok(Write::Leave { fee: LEAVE_FEE, outfits: outfits.collect(), goods })
        },
        JobRequest::Promote { .. } => {
            let tables = TABLES.get().ok_or(JobError::InvalidOperation)?;
            let (to, cost) = tables.next(career.level, career.rank).ok_or(JobError::PromotionLevel)?;
            if worker.gold.amount() < cost.gold {
                return Err(JobError::PromotionGold);
            }
            let bag = take_items(&worker.bag, &cost.items).ok_or(JobError::PromotionItems)?;
            Ok(Write::Promote { level: career.level, from: career.rank, to, fee: cost.gold, bag: bag.into() })
        },
        _ if !dressed => Err(JobError::OutfitNeeded),
        _ if side_of(&worker.bag) != Some(job_type(job)) => Err(JobError::OutfitNeeded),
        JobRequest::Invest { .. } | JobRequest::StartTargetTrade { .. }
            if career.boxes > 0 && career.alias.is_some() && !worker.book.is_some_and(|book|
                u16::from(career.capacity(job, book.entries())) * 5 >= career.boxes)
            => Err(JobError::InvalidOperation),
        _ => runs::plan(request, job, career, npc, worker.pets.as_deref().is_some_and(PetKeeper::has_bugle_cart),
            worker.quests.is_some_and(crate::game::quest::QuestJournal::safe_mode)).map(Write::Trade),
    }
}

/// The bag slots after paying, or nothing if something is missing.
pub(super) fn take_items(bag: &PlayerInventory, cost: &[(String, u16)]) -> Option<Vec<InventoryChange>> {
    let mut after = bag.merchant_preview();
    for (code, count) in cost {
        let mut missing = *count;
        let stacks: Vec<_> = after
            .items()
            .filter(|(slot, item)| matches!(slot, MainInventorySlot::Bag(_)) && item.reference.common.id == *code)
            .map(|(slot, item)| (slot, item.stack_size()))
            .collect();
        for (slot, size) in stacks {
            let taken = size.min(missing);
            if taken == 0 {
                break;
            }
            after.take_from_slot(slot, taken).ok()?;
            missing -= taken;
        }
        if missing != 0 {
            return None;
        }
    }
    Some(after.take_final_slots())
}
