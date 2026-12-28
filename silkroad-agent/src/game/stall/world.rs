//! World adapter. Answers requests, watches owners and visitors, and applies a
//! purchase only after its transaction is stored.
pub(super) mod network;

use super::{
    settlement::Sale,
    state::{Good, Stall, Visitor, VISITOR_LIMIT},
    Command, StallBanner, Stalls,
};
use crate::{
    agent::{goal::GoalTracker, state::Moving},
    chat::limits::chat_line,
    config::GameConfig,
    comp::{
        gold::GoldPouch,
        inventory::PlayerInventory,
        net::Client,
        player::{PendingReturnScroll, Player},
        pos::Position,
        visibility::Visibility,
        GameEntity, Health,
    },
    event::ClientDisconnectedEvent,
    ext::DbPool,
    game::{
        chest::{build_item_content_data, AccountChest},
        exchange::{CommitError, Exchanges, Outcome, Participant},
        logout::Logout,
        recovery::Recovery,
        target::OpenShop,
    },
    input::PlayerInputEvent,
    persistence::{flush_inventory, PairedWrite, ProgressionWrites, VitalWrites},
    tasks::TaskCreator,
    world::monster_data::is_town,
};
use bevy::{
    ecs::{query::QueryData, system::SystemParam},
    prelude::*,
};
use silkroad_game_base::{MainInventorySlot, SpawningState};
use silkroad_protocol::{inventory::InventoryOperationResult, stall::*, stall_network::{StallNetworkBuyResponse, StallNetworkCloseResponse}};
use skrillax_stream::stream::DynamicPacket;
use std::collections::HashSet;
use std::time::Duration;
use tokio::sync::oneshot::error::TryRecvError;

/// Local choices, in tenths of a metre like all positions.
const ENTER_RANGE_SQUARED: f32 = 100. * 100.;
const STAY_RANGE_SQUARED: f32 = 200. * 200.;
const SPOT_TOLERANCE_SQUARED: f32 = 1.;
const TITLE_LIMIT: usize = 64;

#[derive(QueryData)]
pub(super) struct Peer {
    player: &'static Player,
    object: &'static GameEntity,
    health: &'static Health,
    position: &'static Position,
    visibility: &'static Visibility,
    gold: &'static GoldPouch,
    chest: Option<&'static AccountChest>,
    goal: Option<&'static GoalTracker>,
    online: Has<Client>,
    leaving: Has<Logout>,
    recovery: Has<Recovery>,
    shopping: Has<OpenShop>,
    returning: Has<PendingReturnScroll>,
    moving: Has<Moving>,
}

type Operation = PairedWrite<Result<[Outcome; 2], CommitError>>;

struct Job {
    owner: Entity,
    buyer: Entity,
    buyer_name: String,
    slot: u8,
    /// Bought through the stall network.
    remote: bool,
    target: MainInventorySlot,
    write: Operation,
    discarding: bool,
}

#[derive(Resource, Default)]
pub(super) struct Pending(Vec<Job>);

#[derive(SystemParam)]
pub(super) struct Store<'w> {
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
    writes: ResMut<'w, ProgressionWrites>,
    vitals: ResMut<'w, VitalWrites>,
    pending: ResMut<'w, Pending>,
}

#[derive(SystemParam)]
pub(super) struct Live<'w, 's> {
    peers: Query<'w, 's, Peer>,
    bags: Query<'w, 's, &'static mut PlayerInventory>,
    clients: Query<'w, 's, &'static Client>,
    watchers: Query<'w, 's, (Entity, &'static Client, &'static Visibility), Without<Recovery>>,
    exchanges: Res<'w, Exchanges>,
    decorations: Query<'w, 's, &'static super::Decoration>,
    careers: Query<'w, 's, &'static crate::game::jobs::Career>,
    #[cfg(feature = "riding-horses")]
    rides: Res<'w, crate::game::mounts::Rides>,
    commands: Commands<'w, 's>,
    leaving: Local<'s, HashSet<Entity>>,
}

impl Live<'_, '_> {
    fn send<T: Into<DynamicPacket> + std::fmt::Debug>(&self, player: Entity, packet: T) {
        if let Ok(client) = self.clients.get(player) {
            client.send(packet);
        }
    }

    fn mounted(&self, _player: Entity) -> bool {
        #[cfg(feature = "riding-horses")]
        return self.rides.mounted(_player);
        #[cfg(not(feature = "riding-horses"))]
        false
    }

    fn outfit_worn(&self, player: Entity) -> bool {
        self.careers.contains(player)
            && self.bags.get(player).is_ok_and(|bag| crate::game::jobs::side_of(bag).is_some())
    }

    /// The name that others see. A job outfit hides the real one.
    pub(super) fn shown_name(&self, player: Entity) -> Option<String> {
        let alias = self.careers.get(player).ok().and_then(|career| career.alias());
        match alias.filter(|_| self.outfit_worn(player)) {
            Some(alias) => Some(alias.to_owned()),
            None => self.peers.get(player).ok().map(|peer| peer.player.character.name.clone()),
        }
    }

    /// Present, alive and not on the way out.
    fn present(&self, player: Entity) -> Option<PeerItem<'_, '_>> {
        self.peers.get(player).ok().filter(|peer| {
            peer.online
                && !self.leaving.contains(&player)
                && !peer.leaving
                && !peer.recovery
                && !peer.returning
                && !peer.health.is_dead()
                && peer.player.character.state == SpawningState::Finished
        })
    }

    /// Present and not in another window that uses the bag.
    fn free(&self, player: Entity) -> Result<PeerItem<'_, '_>, u16> {
        let peer = self.present(player).ok_or(error::BUSY)?;
        let bag = self.bags.get(player).map_err(|_| error::BUSY)?;
        if bag.busy()
            || peer.shopping
            || peer.chest.and_then(AccountChest::open_npc).is_some()
            || self.exchanges.busy(player)
        {
            return Err(error::BUSY);
        }
        Ok(peer)
    }

    /// The item that the client shows as the stall, or 0 for the plain one.
    fn decoration(&self, player: Entity) -> u32 {
        self.decorations.get(player).map_or(0, |decoration| decoration.0)
    }

    fn hold(&mut self, player: Entity, held: bool) {
        if let Ok(mut bag) = self.bags.get_mut(player) {
            if bag.market_held != held {
                bag.market_held = held;
            }
        }
    }
}

impl Stalls {
    /// Remove the stall and tell everybody who can see it.
    fn close(&mut self, owner: Entity, live: &mut Live) {
        let Some(stall) = self.owners.remove(&owner) else { return };
        live.send(owner, StallCloseResponse::Success);
        let closed = StallClosed { owner: stall.uid, reason: 0 };
        let inside: Vec<_> = stall.audience(owner).collect();
        for &player in &inside {
            live.send(player, closed);
        }
        for (watcher, client, visibility) in &live.watchers {
            if !inside.contains(&watcher) && sees(visibility, owner) {
                client.send(closed);
            }
        }
        let owner_left = live.present(owner).is_none();
        for visitor in &stall.visitors {
            self.visits.remove(&visitor.entity);
            if owner_left {
                // Their client may forget the owner before it reads 30B9.
                live.send(visitor.entity, StallLeaveResponse::Success);
            }
        }
        if !stall.keep_locked {
            live.hold(owner, false);
        }
        if let Ok(mut entity) = live.commands.get_entity(owner) {
            entity.try_remove::<StallBanner>();
        }
    }

    fn leave(&mut self, visitor: Entity, live: &Live) {
        live.send(visitor, StallLeaveResponse::Success);
        let Some(owner) = self.visits.remove(&visitor) else { return };
        let Some(stall) = self.owners.get_mut(&owner) else { return };
        let Some(index) = stall.visitors.iter().position(|other| other.entity == visitor) else { return };
        let event = StallEvent::Left { visitor: stall.visitors.remove(index).uid };
        for other in stall.audience(owner) {
            live.send(other, event.clone());
        }
    }

    /// Close stalls whose owner cannot sell any more and send visitors away
    /// who are gone, dead or too far off. A purchase that is being saved
    /// finishes first, because its reply needs the open window.
    fn upkeep(&mut self, live: &mut Live) {
        let mut closing = Vec::new();
        for (&owner, stall) in &mut self.owners {
            let standing = live.present(owner).is_some_and(|peer| {
                is_town(peer.position.location().region())
                    && peer.position.distance_to(&stall.spot) <= SPOT_TOLERANCE_SQUARED
            }) && !live.mounted(owner);
            stall.ending |= !standing;
            if stall.ending && stall.selling_to.is_none() {
                closing.push(owner);
            }
        }
        for owner in closing {
            self.close(owner, live);
        }
        let strayed: Vec<_> = self
            .visits
            .iter()
            .filter(|&(&visitor, owner)| {
                let Some(stall) = self.owners.get(owner) else { return true };
                stall.selling_to != Some(visitor)
                    && !live
                        .present(visitor)
                        .is_some_and(|peer| peer.position.distance_to(&stall.spot) <= STAY_RANGE_SQUARED)
            })
            .map(|(&visitor, _)| visitor)
            .collect();
        for visitor in strayed {
            self.leave(visitor, live);
        }
    }

    fn create(&mut self, owner: Entity, request: &StallCreate, live: &mut Live) -> Result<(), u16> {
        if self.owners.contains_key(&owner) || self.visits.contains_key(&owner) {
            return Err(error::BUSY);
        }
        let (title, greeting) = (title(&request.title)?, greeting(&request.greeting)?);
        if live.mounted(owner) {
            return Err(error::RIDING);
        }
        if live.outfit_worn(owner) {
            return Err(error::JOB_OUTFIT);
        }
        let peer = live.free(owner)?;
        if peer.moving || peer.goal.is_some_and(GoalTracker::has_goal) || !is_town(peer.position.location().region()) {
            return Err(error::BUSY);
        }
        let (uid, spot) = (peer.object.unique_id, *peer.position);
        let sign = StallSign { title: title.clone(), decoration: live.decoration(owner) };
        self.owners.insert(owner, Stall::new(uid, title, greeting, spot));
        live.hold(owner, true);
        live.commands.entity(owner).try_insert(StallBanner(sign.clone()));
        live.send(owner, StallCreateResponse::Success);
        live.announce(owner, StallCreated { owner: uid, sign });
        Ok(())
    }

    fn enter(&mut self, visitor: Entity, uid: u32, live: &Live) -> Result<(), u16> {
        if self.owners.contains_key(&visitor) {
            return Err(error::BUSY);
        }
        let peer = live.free(visitor)?;
        let owner = peer
            .visibility
            .entities_in_radius
            .iter()
            .find(|seen| seen.1.unique_id == uid)
            .map(|seen| seen.0)
            .ok_or(error::MARKET_CLOSED)?;
        let stall = self.owners.get(&owner).filter(|stall| !stall.ending).ok_or(error::MARKET_CLOSED)?;
        if peer.position.distance_to(&stall.spot) > ENTER_RANGE_SQUARED {
            return Err(error::MARKET_CLOSED);
        }
        if !stall.is_open() {
            return Err(error::INVALID_HOST_STATE);
        }
        let inside = stall.visitors.iter().any(|other| other.entity == visitor);
        if !inside && stall.visitors.len() >= VISITOR_LIMIT {
            return Err(error::MARKET_FULL);
        }
        let visitor_uid = peer.object.unique_id;
        if !inside {
            if self.visits.contains_key(&visitor) {
                self.leave(visitor, live);
            }
            self.visits.insert(visitor, owner);
        }
        let stall = self.owners.get_mut(&owner).ok_or(error::MARKET_CLOSED)?;
        live.send(
            visitor,
            StallEnterResponse::Success {
                owner: stall.uid,
                greeting: stall.greeting.clone(),
                open: 1,
                network: 0,
                goods: stall.goods(),
                visitors: stall.visitors.iter().filter(|other| other.entity != visitor).map(|other| other.uid).collect(),
            },
        );
        if !inside {
            for other in stall.audience(owner) {
                live.send(other, StallEvent::Entered { visitor: visitor_uid });
            }
            stall.visitors.push(Visitor { entity: visitor, uid: visitor_uid });
        }
        Ok(())
    }

    fn update(&mut self, owner: Entity, request: &StallUpdate, now: Duration, live: &Live) -> Result<(), u16> {
        let stall = self.owners.get_mut(&owner).ok_or(error::MARKET_CLOSED)?;
        let bag = live.bags.get(owner).map_err(|_| error::BUSY)?;
        let change = match *request {
            StallUpdate::Change { slot, amount, price } => {
                stall.change(bag, slot, amount, price)?;
                StallUpdated::Changed { slot, amount, price }
            },
            // The stall network finds the category itself.
            StallUpdate::Add { slot, bag_slot, amount, price, .. } => {
                stall.add(bag, slot, bag_slot, amount, price)?;
                StallUpdated::Added { goods: stall.goods() }
            },
            StallUpdate::Remove { slot } => {
                stall.remove(slot)?;
                StallUpdated::Removed { goods: stall.goods() }
            },
            StallUpdate::Network { .. } => {
                // The client never asks. Every open stall is listed.
                live.send(owner, StallUpdateResponse::Success { change: StallUpdated::Network { mode: 0 } });
                return Ok(());
            },
            StallUpdate::Open { open } => {
                stall.set_open(open == 1, now)?;
                StallUpdated::Open { open: u8::from(open == 1) }
            },
            StallUpdate::Greeting { ref text } => {
                stall.greeting = greeting(text)?;
                StallUpdated::Greeting { text: stall.greeting.clone() }
            },
            StallUpdate::Title { ref text } => {
                stall.title = title(text)?;
                live.send(owner, StallUpdateResponse::Success { change: StallUpdated::Title });
                live.announce(owner, StallTitle { owner: stall.uid, title: stall.title.clone() });
                return Ok(());
            },
        };
        for player in stall.audience(owner) {
            live.send(player, StallUpdateResponse::Success { change: change.clone() });
        }
        Ok(())
    }

    fn buy(&mut self, buyer: Entity, slot: u8, now: Duration, live: &mut Live, store: &mut Store) -> Result<(), u16> {
        let owner = *self.visits.get(&buyer).ok_or(error::MARKET_CLOSED)?;
        let stall = self.owners.get(&owner).ok_or(error::MARKET_CLOSED)?;
        let good = stall.for_sale(slot, now)?;
        self.settle([owner, buyer], slot, &good, false, live, store)
    }

    /// The only way to sell a good, at the stall and through the network. The
    /// caller got it from `Stall::for_sale` in the same call.
    fn settle(
        &mut self,
        pair: [Entity; 2],
        slot: u8,
        good: &Good,
        remote: bool,
        live: &mut Live,
        store: &mut Store,
    ) -> Result<(), u16> {
        let [owner, buyer] = pair;
        let stall = self.owners.get_mut(&owner).ok_or(error::MARKET_CLOSED)?;
        live.free(buyer)?;
        live.present(owner).ok_or(error::HOST_LEFT)?;
        let rows = live.peers.get_many(pair).map_err(|_| error::HOST_LEFT)?;
        let mut bags = live.bags.get_many_mut(pair).map_err(|_| error::HOST_LEFT)?;
        let sale = Sale::prepare(
            [0, 1].map(|i| Participant {
                entity: pair[i],
                account: rows[i].player.user.id,
                character: rows[i].player.character.id as i32,
                gold: rows[i].gold.amount(),
                inventory: &bags[i],
            }),
            good,
        )?;
        for (row, bag) in rows.iter().zip(&mut bags) {
            flush_inventory(&mut store.writes, &store.tasks, &store.pool, row.player, bag);
        }
        let target = sale.target();
        let pool = (**store.pool).clone();
        let write = store
            .writes
            .enqueue_pair(
                &mut store.vitals,
                &store.tasks,
                [0, 1].map(|i| rows[i].player.user.id),
                [0, 1].map(|i| rows[i].player.character.id),
                async move { sale.commit(&pool).await },
            )
            .ok_or(error::BUSY)?;
        let buyer_name = live.shown_name(buyer).unwrap_or_default();
        stall.selling_to = Some(buyer);
        live.hold(buyer, true);
        store.pending.0.push(Job { owner, buyer, buyer_name, slot, remote, target, write, discarding: false });
        Ok(())
    }
}

impl Live<'_, '_> {
    /// To the owner and to everybody who sees them.
    fn announce<T: Into<DynamicPacket> + std::fmt::Debug + Clone>(&self, owner: Entity, packet: T) {
        for (watcher, client, visibility) in &self.watchers {
            if watcher == owner || sees(visibility, owner) {
                client.send(packet.clone());
            }
        }
    }
}

fn sees(visibility: &Visibility, player: Entity) -> bool {
    visibility.entities_in_radius.iter().any(|seen| seen.0 == player)
}

fn title(text: &str) -> Result<String, u16> {
    chat_line(text)
        .filter(|line| line.encode_utf16().count() <= TITLE_LIMIT)
        .ok_or(error::NAME_NOT_ALLOWED)
}

/// The greeting may be empty.
fn greeting(text: &str) -> Result<String, u16> {
    if text.is_empty() {
        return Ok(String::new());
    }
    chat_line(text).ok_or(error::NAME_NOT_ALLOWED)
}

pub(super) fn serve(
    mut live: Live,
    mut store: Store,
    mut stalls: ResMut<Stalls>,
    mut disconnected: MessageReader<ClientDisconnectedEvent>,
    mut requests: MessageReader<PlayerInputEvent<Command>>,
    web_close: Query<Entity,With<super::web::Close>>,
    web_orders: Query<(Entity,&super::web::Order)>,
    time: Res<Time<Real>>,
    config: Res<GameConfig>,
) {
    live.leaving.clear();
    live.leaving.extend(disconnected.read().map(|event| event.0));
    stalls.searches.retain(|player, _| live.peers.contains(*player));
    let now = time.elapsed();
    stalls.upkeep(&mut live);
    stalls.answer_waiting(now, &live);
    for e in &web_close{
        live.commands.entity(e).remove::<super::web::Close>().remove::<super::web::ResultText>();
        if let Some(stall)=stalls.owners.get_mut(&e){
            stall.ending=true;
            if stall.selling_to.is_none(){stalls.close(e,&mut live)}
        }
    }
    for (e,order) in &web_orders {
        use super::web::{Order,Detached,ResultText};
        live.commands.entity(e).remove::<Order>();
        let opened=(|| -> Result<(),u16>{
            let client=live.clients.get(e).map_err(|_|error::BUSY)?;
            if client.is_disconnected(){return Err(error::BUSY)}
            let spot=*live.present(e).ok_or(error::BUSY)?.position;
            let mut draft=order.draft(live.bags.get(e).map_err(|_|error::BUSY)?,now,spot)?;
            stalls.create(e,&StallCreate{title:order.title.clone(),greeting:String::new()},&mut live)?;
            let original=stalls.owners.get_mut(&e).unwrap();
            draft.uid=original.uid;
            draft.title.clone_from(&original.title);
            *original=draft;
            live.send(e,StallUpdateResponse::Success{change:StallUpdated::Added{goods:original.goods()}});
            live.send(e,StallUpdateResponse::Success{change:StallUpdated::Open{open:1}});
            if order.offline {
                live.commands.entity(e).insert(Detached);
                if let Ok(c)=live.clients.get(e){c.close_transport()}
            }
            Ok(())
        })();
        live.commands.entity(e).insert(ResultText(if opened.is_ok(){"Stall opened"}else{"Could not open. Check items, position, mount, title and trading windows."}));
    }
    for request in requests.read() {
        let player = request.player;
        match &request.input {
            Command::Create(input) => {
                if let Err(code) = stalls.create(player, input, &mut live) {
                    live.send(player, StallCreateResponse::Failure { code });
                }
            },
            Command::Close => match stalls.owners.get_mut(&player) {
                Some(stall) => {
                    stall.ending = true;
                    if stall.selling_to.is_none() {
                        stalls.close(player, &mut live);
                    }
                },
                None => live.send(player, StallCloseResponse::Failure { code: error::MARKET_CLOSED }),
            },
            Command::Enter(input) => {
                if let Err(code) = stalls.enter(player, input.owner, &live) {
                    live.send(player, StallEnterResponse::Failure { code });
                }
            },
            Command::Leave => {
                let buying = stalls
                    .visits
                    .get(&player)
                    .and_then(|owner| stalls.owners.get(owner))
                    .is_some_and(|stall| stall.selling_to == Some(player));
                if buying {
                    live.send(player, StallLeaveResponse::Failure { code: error::BUSY });
                } else if !stalls.owners.contains_key(&player) {
                    stalls.leave(player, &live);
                }
            },
            Command::Update(input) => {
                if let Err(code) = stalls.update(player, input, now, &live) {
                    live.send(player, StallUpdateResponse::Failure { code });
                }
                if let (StallUpdate::Title { .. }, Some(stall)) = (input, stalls.owners.get(&player)) {
                    let sign = StallSign { title: stall.title.clone(), decoration: live.decoration(player) };
                    live.commands.entity(player).try_insert(StallBanner(sign));
                }
            },
            Command::Buy(input) => {
                if let Err(code) = stalls.buy(player, input.slot, now, &mut live, &mut store) {
                    live.send(player, StallBuyResponse::Failure { code });
                }
            },
            // While the network is off, its requests stay without a reply.
            Command::Search(_) | Command::EndSearch | Command::BuyRemote(_) if !config.systems.stall_network => {},
            Command::Search(input) => stalls.search(player, input, now, &live),
            Command::EndSearch => {
                stalls.end_search(player);
                live.send(player, StallNetworkCloseResponse { result: 1 });
            },
            Command::BuyRemote(input) => {
                if let Err(code) = stalls.buy_remote(player, input, now, &mut live, &mut store) {
                    live.send(player, StallNetworkBuyResponse::Failure { code });
                }
            },
        }
    }
}

/// Runs before `serve`, which then closes a stall that waited for this.
pub(super) fn reconcile(
    mut pending: ResMut<Pending>,
    mut stalls: ResMut<Stalls>,
    mut vitals: ResMut<VitalWrites>,
    mut players: Query<(&mut PlayerInventory, &mut GoldPouch)>,
    clients: Query<&Client>,
    entities: Query<Entity>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for i in (0..pending.0.len()).rev() {
        let job = &mut pending.0[i];
        let pair = [job.owner, job.buyer];
        if job.discarding {
            // The last save of both sessions must still skip the gold.
            if pair.iter().any(|&player| entities.contains(player)) {
                continue;
            }
        } else {
            let result = match job.write.result.try_recv() {
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Closed) => Err(CommitError::Stale),
                Ok(result) => result,
            };
            let stall = stalls.owners.get_mut(&job.owner);
            if let Some(stall) = stall {
                stall.selling_to = None;
                match &result {
                    Ok(_) => stall.sold(job.slot),
                    Err(CommitError::Database(_)) => {},
                    Err(_) => (stall.ending, stall.keep_locked) = (true, true),
                }
            }
            match result {
                Ok(outcomes) => {
                    for (player, outcome) in pair.into_iter().zip(outcomes) {
                        if let Ok((mut bag, mut wallet)) = players.get_mut(player) {
                            bag.apply_quest_inventory(outcome.inventory);
                            *wallet = GoldPouch::new(outcome.gold);
                        }
                    }
                    if let Ok((mut bag, _)) = players.get_mut(job.buyer) {
                        bag.market_held = false;
                    }
                    announce_sale(job, &stalls, &players, &clients);
                },
                Err(CommitError::Database(error)) => {
                    // Known rollback. Report only SQLSTATE, never player data.
                    let code = error.as_database_error().and_then(|db| db.code());
                    tracing::warn!(sqlstate = code.as_deref().unwrap_or("unknown"), "Stall sale rolled back");
                    if let Ok((mut bag, _)) = players.get_mut(job.buyer) {
                        bag.market_held = false;
                    }
                    if let Ok(client) = clients.get(job.buyer) {
                        if job.remote {
                            client.send(StallNetworkBuyResponse::Failure { code: error::BUSY });
                        } else {
                            client.send(StallBuyResponse::Failure { code: error::BUSY });
                        }
                    }
                },
                Err(CommitError::Stale | CommitError::Uncertain(_)) => {
                    tracing::warn!("Stall sale is in an unknown state. Reloading both players.");
                    job.discarding = true;
                    for player in pair {
                        if entities.contains(player) {
                            disconnect.write(ClientDisconnectedEvent(player));
                        }
                    }
                    continue;
                },
            }
        }
        pending.0.swap_remove(i).write.release(&mut vitals);
    }
}

fn announce_sale(
    job: &Job,
    stalls: &Stalls,
    players: &Query<(&mut PlayerInventory, &mut GoldPouch)>,
    clients: &Query<&Client>,
) {
    if let Ok(buyer) = clients.get(job.buyer) {
        if job.remote {
            // The client copies the item from its own search result.
            buyer.send(StallNetworkBuyResponse::Success);
        } else if clients.contains(job.owner) {
            buyer.send(StallBuyResponse::Success { slot: job.slot });
        } else if let Some(item) = players.get(job.buyer).ok().and_then(|(bag, _)| bag.get_item_at(job.target)) {
            // Without the owner the client may have closed the window from
            // which it copies the good. An ordinary pickup works anyway.
            buyer.send(InventoryOperationResult::success_gain_item(job.target.as_raw(), build_item_content_data(item)));
        }
    }
    let Some(stall) = stalls.owners.get(&job.owner) else { return };
    let sold = StallEvent::Sold { slot: job.slot, buyer: job.buyer_name.clone(), goods: stall.goods() };
    for player in stall.audience(job.owner) {
        if let Ok(client) = clients.get(player) {
            client.send(sold.clone());
        }
    }
}

#[cfg(test)]
impl Pending {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// Stands in for `Stalls::buy` with a database that always answers.
#[cfg(test)]
pub(super) fn stage_sale(world: &mut World, owner: Entity, buyer: Entity, remote: bool, unknown: bool) {
    let ids = [owner, buyer].map(|e| world.get::<Player>(e).unwrap().character.id);
    let mut stalls = world.remove_resource::<Stalls>().unwrap();
    let mut writes = world.remove_resource::<ProgressionWrites>().unwrap();
    let mut vitals = world.remove_resource::<VitalWrites>().unwrap();
    let stall = stalls.owners.get_mut(&owner).unwrap();
    let good = stall.for_sale(0, world.resource::<Time<Real>>().elapsed()).unwrap();
    let sale = Sale::prepare(
        [owner, buyer].map(|e| {
            let id = world.get::<Player>(e).unwrap().character.id as i32;
            Participant {
                entity: e,
                account: id,
                character: id,
                gold: world.get::<GoldPouch>(e).unwrap().amount(),
                inventory: world.get::<PlayerInventory>(e).unwrap(),
            }
        }),
        &good,
    )
    .unwrap();
    let target = sale.target();
    let outcome = if unknown { Err(CommitError::Uncertain(sqlx::Error::PoolClosed)) } else { Ok(sale.outcome()) };
    let write = writes
        .enqueue_pair(&mut vitals, world.resource::<TaskCreator>(), ids.map(|id| id as i32), ids, async { outcome })
        .unwrap();
    stall.selling_to = Some(buyer);
    world.get_mut::<PlayerInventory>(buyer).unwrap().market_held = true;
    let buyer_name = world.get::<Player>(buyer).unwrap().character.name.clone();
    let job = Job { owner, buyer, buyer_name, slot: 0, remote, target, write, discarding: false };
    world.resource_mut::<Pending>().0.push(job);
    world.insert_resource(stalls);
    world.insert_resource(writes);
    world.insert_resource(vitals);
}
