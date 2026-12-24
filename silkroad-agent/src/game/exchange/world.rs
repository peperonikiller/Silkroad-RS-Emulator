//! World adapter for the opt-in player exchange. Reserve inventory changes
//! before Update and reconcile both wallets before releasing those holds.
use super::{
    actions::PeerChange,
    control::{Command, Response, Trader, View},
    settlement::{CommitError, Outcome, Participant},
    Error, Exchanges, Settlement,
};
use crate::{
    chat::guild::Directory,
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
        chest::AccountChest,
        logout::Logout,
        party::Parties,
        prompts::{Owner, Reply},
        recovery::Recovery,
        revival::Offers,
        target::OpenShop,
    },
    input::PlayerInputEvent,
    persistence::{flush_inventory, PairedWrite, ProgressionWrites, VitalWrites},
    tasks::TaskCreator,
};
use bevy::{
    ecs::{query::QueryData, system::SystemParam},
    prelude::*,
};
use silkroad_game_base::SpawningState;
use silkroad_protocol::{
    exchange::{ExchangeApproveResponse, ExchangeCancelled, ExchangeCompleted},
    party::InvitationAnswer,
};
use std::collections::HashSet;
use tokio::sync::oneshot::error::TryRecvError;

#[derive(QueryData)]
pub(super) struct Peer {
    player: &'static Player,
    object: &'static GameEntity,
    health: &'static Health,
    position: &'static Position,
    visibility: &'static Visibility,
    gold: &'static GoldPouch,
    chest: Option<&'static AccountChest>,
    online: Has<Client>,
    leaving: Has<Logout>,
    recovery: Has<Recovery>,
    shopping: Has<OpenShop>,
    returning: Has<PendingReturnScroll>,
    career: Option<&'static crate::game::jobs::Career>,
}

#[derive(SystemParam)]
pub(super) struct Live<'w, 's> {
    peers: Query<'w, 's, Peer>,
    bags: Query<'w, 's, &'static mut PlayerInventory>,
    parties: Res<'w, Parties>,
    guilds: Res<'w, Directory>,
    revivals: Res<'w, Offers>,
    clock: Res<'w, Time>,
    leaving: Local<'s, HashSet<Entity>>,
}

impl View for Live<'_, '_> {
    fn trader(&self, entity: Entity) -> Option<Trader<'_>> {
        let row = self.peers.get(entity).ok()?;
        let inventory = self.bags.get(entity).ok()?;
        if !row.online
            || self.leaving.contains(&entity)
            || row.leaving
            || row.player.character.state != SpawningState::Finished
            || row.health.is_dead()
        {
            return None;
        }
        Some(Trader {
            uid: row.object.unique_id,
            account: row.player.user.id,
            accepts: row.player.preferences.accepts_trades(),
            blocked: inventory.quest_pending
                || inventory.market_held
                || row.shopping
                || row.recovery
                || row.position.copy_number() != 0
                || row.returning
                || row.chest.and_then(AccountChest::open_npc).is_some()
                || self.parties.has_prompt(entity)
                || self.guilds.has_prompt(entity)
                || self.revivals.has_prompt(entity, self.clock.elapsed()),
            side: row.career.and_then(|_| crate::game::jobs::side_of(inventory)),
            inventory,
            gold: row.gold.amount(),
        })
    }

    fn visible(&self, viewer: Entity, uid: u32) -> Option<Entity> {
        self.peers
            .get(viewer)
            .ok()?
            .visibility
            .entities_in_radius
            .iter()
            .find(|r| r.1.unique_id == uid)
            .map(|r| r.0)
    }

    fn distance_squared(&self, [a, b]: [Entity; 2]) -> Option<f32> {
        Some(
            self.peers
                .get(a)
                .ok()?
                .position
                .distance_to(self.peers.get(b).ok()?.position),
        )
    }
}

fn respond(client: &Client, packet: Response) {
    match packet {
        Response::Prompt(p) => client.send(p),
        Response::Invitation(p) => client.send(p),
        Response::Start(p) => client.send(p),
        Response::Inventory(p) => client.send(p),
        Response::Peer(PeerChange::Update(p)) => client.send(p),
        Response::OwnerItems(p) => client.send(silkroad_protocol::exchange::ExchangeSnapshot::Local(p)),
        Response::Peer(PeerChange::Replace(p)) => client.send(silkroad_protocol::exchange::ExchangeSnapshot::Peer(p)),
        Response::Confirm(p) => client.send(p),
        Response::Confirmed(p) => client.send(p),
        Response::Approve(p) => client.send(p),
        Response::Cancel(p) => client.send(p),
        Response::Cancelled(p) => client.send(p),
    }
}

type Operation = PairedWrite<Result<[Outcome; 2], CommitError>>;

struct Job {
    ticket: Settlement,
    approver: Entity,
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

fn enqueue(ticket: &Settlement, live: &mut Live, store: &mut Store) -> Result<Operation, Error> {
    let rows = live
        .peers
        .get_many(ticket.players)
        .map_err(|_| Error::InvalidParticipant)?;
    let mut bags = live
        .bags
        .get_many_mut(ticket.players)
        .map_err(|_| Error::InvalidParticipant)?;
    let plan = ticket.prepare([0, 1].map(|i| Participant {
        entity: ticket.players[i],
        account: rows[i].player.user.id,
        character: rows[i].player.character.id as i32,
        gold: rows[i].gold.amount(),
        inventory: &bags[i],
    }))?;
    for (row, bag) in rows.iter().zip(&mut bags) {
        flush_inventory(&mut store.writes, &store.tasks, &store.pool, row.player, bag);
    }
    plan.enqueue(&store.pool, &store.tasks, &mut store.writes, &mut store.vitals)
        .ok_or(Error::Busy)
}

pub(super) fn route(
    mut live: Live,
    mut store: Store,
    mut trades: ResMut<Exchanges>,
    clients: Query<&Client>,
    mut disconnected: MessageReader<ClientDisconnectedEvent>,
    mut replies: MessageReader<Reply>,
    mut commands: MessageReader<PlayerInputEvent<Command>>,
    time: Res<Time<Real>>,
) {
    live.leaving.clear();
    live.leaving.extend(disconnected.read().map(|event| event.0));
    let now = time.elapsed();
    let mut send = |entity, packet| {
        if let Ok(client) = clients.get(entity) {
            respond(client, packet);
        }
    };
    // Every answer belongs to a prompt that existed before this frame.
    // Snapshot both sides before pruning so a departed peer or a cancelled
    // exchange cannot leave the remaining player's bag locked.
    let participants: Vec<_> = trades.owner.keys().copied().collect();
    trades.prune(now, &live, &mut send);
    for reply in replies.read().filter(|r| r.owner == Owner::Exchange) {
        let accepted = matches!(reply.input, InvitationAnswer::Accept { answer: 1 });
        trades.dispatch(reply.player, &Command::Answer(accepted), now, &live, &mut send);
    }
    for command in commands.read() {
        let approver = command.player;
        let Some(ticket) = trades.dispatch(approver, &command.input, now, &live, &mut send) else {
            continue;
        };
        match enqueue(&ticket, &mut live, &mut store) {
            Ok(write) => store.pending.0.push(Job {
                ticket,
                approver,
                write,
                discarding: false,
            }),
            Err(error) => {
                let reason = match error {
                    Error::InventoryFull => 0x1822,
                    Error::InsufficientGold => 0x180F,
                    Error::MissingItem | Error::Stale => 0x1823,
                    Error::Busy => 0x181E,
                    _ => 0x182B,
                };
                send(approver, Response::Approve(ExchangeApproveResponse::Failure { reason }));
                for player in ticket.players {
                    send(player, Response::Cancelled(ExchangeCancelled { reason }));
                }
                trades.finish(ticket);
            },
        }
    }
    sync_holds(&trades, &mut live.bags, participants);
}

fn sync_holds(trades: &Exchanges, bags: &mut Query<&mut PlayerInventory>, participants: Vec<Entity>) {
    for entity in participants {
        if let Ok(mut bag) = bags.get_mut(entity) {
            let held = trades.holds_inventory(entity);
            if bag.exchange_held != held {
                bag.exchange_held = held;
            }
        }
    }
}

pub(super) fn reconcile(
    mut pending: ResMut<Pending>,
    mut trades: ResMut<Exchanges>,
    mut vitals: ResMut<VitalWrites>,
    mut players: Query<(&mut PlayerInventory, &mut GoldPouch)>,
    clients: Query<&Client>,
    entities: Query<Entity>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for i in (0..pending.0.len()).rev() {
        let job = &mut pending.0[i];
        let pair = job.ticket.players;
        if job.discarding {
            // Wait through the final disconnect save. It must still skip
            // gold even if this frame no longer has a Client component.
            if pair.iter().any(|&e| entities.contains(e)) {
                continue;
            }
        } else {
            match job.write.result.try_recv() {
                Err(TryRecvError::Empty) => continue,
                Ok(Ok(outcomes)) => {
                    for (entity, result) in pair.into_iter().zip(outcomes) {
                        if let Ok((mut bag, mut wallet)) = players.get_mut(entity) {
                            bag.apply_quest_inventory(result.inventory);
                            *wallet = GoldPouch::new(result.gold);
                            bag.exchange_held = false;
                        }
                    }
                    if let Ok(client) = clients.get(job.approver) {
                        client.send(ExchangeApproveResponse::Success);
                    }
                    for player in pair {
                        if let Ok(client) = clients.get(player) {
                            client.send(ExchangeCompleted);
                        }
                    }
                },
                Ok(Err(CommitError::Database(error))) => {
                    // Known rollback. No local changes were applied. Report
                    // only SQLSTATE, never database details or player data.
                    let code = error.as_database_error().and_then(|db| db.code());
                    tracing::warn!(sqlstate = code.as_deref().unwrap_or("unknown"), "Trade rolled back");
                    if let Ok(client) = clients.get(job.approver) {
                        client.send(ExchangeApproveResponse::Failure { reason: 0x182B });
                    }
                    for player in pair {
                        if let Ok((mut bag, _)) = players.get_mut(player) {
                            bag.exchange_held = false;
                        }
                        if let Ok(client) = clients.get(player) {
                            client.send(ExchangeCancelled { reason: 0x182B });
                        }
                    }
                },
                Ok(Err(CommitError::Stale | CommitError::Uncertain(_))) | Err(TryRecvError::Closed) => {
                    tracing::warn!("Exchange snapshots diverged or commit result was lost. Reloading both players.");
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
        let done = pending.0.swap_remove(i);
        done.write.release(&mut vitals);
        trades.finish(done.ticket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_game_base::{ChangeTracked, Inventory};
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    use tokio::runtime::Runtime;

    #[derive(Clone, Copy)]
    enum Case {
        Commit,
        OneGone,
        Rollback,
        Stale,
        Uncertain,
    }

    #[test]
    fn an_invitation_cannot_freeze_a_bag_and_acceptance_locks_both_until_cancel() {
        use bevy::ecs::system::SystemState;
        let mut world = World::new();
        let [a, b, bystander] = std::array::from_fn(|_| world.spawn(PlayerInventory::for_test(18)).id());
        let mut query = SystemState::<Query<&mut PlayerInventory>>::new(&mut world);
        let mut trades = Exchanges::default();
        trades.invite(a, b, Duration::from_secs(30)).unwrap();
        let involved = || vec![a, b];
        sync_holds(&trades, &mut query.get_mut(&mut world).unwrap(), involved());
        assert!(!world.get::<PlayerInventory>(a).unwrap().busy());
        assert!(!world.get::<PlayerInventory>(b).unwrap().busy());

        trades.answer(b, true, Duration::ZERO).unwrap();
        sync_holds(&trades, &mut query.get_mut(&mut world).unwrap(), involved());
        assert!(world.get::<PlayerInventory>(a).unwrap().busy());
        assert!(world.get::<PlayerInventory>(b).unwrap().busy());
        assert!(!world.get::<PlayerInventory>(bystander).unwrap().busy());
        trades.cancel(a).unwrap();
        world.despawn(a);
        sync_holds(&trades, &mut query.get_mut(&mut world).unwrap(), involved());
        assert!(!world.get::<PlayerInventory>(b).unwrap().busy());

        // Releasing trade state must never clear a separate owner's save.
        world.get_mut::<PlayerInventory>(b).unwrap().quest_pending = true;
        sync_holds(&trades, &mut query.get_mut(&mut world).unwrap(), involved());
        assert!(world.get::<PlayerInventory>(b).unwrap().busy());
    }

    /// Two groups in the same map cannot trade, and nobody trades inside a copy of a map.
    #[test]
    fn copies_of_a_map_keep_traders_apart() {
        use crate::comp::pos::Copied;
        use bevy::ecs::system::RunSystemOnce;
        use skrillax_server::Connection;
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<Parties>();
        world.init_resource::<Directory>();
        world.init_resource::<Offers>();
        let spot = silkroad_game_base::GlobalPosition(cgmath::Vector3::new(9_000., 0., 9_000.));
        let field = Position::new(spot, silkroad_game_base::Heading(0.));
        let copy = |number| field.inside(Copied::new(std::num::NonZeroU32::new(number).unwrap(), spot));
        let [outside, one, two] = [(1, field), (2, copy(1)), (3, copy(2))].map(|(uid, place)| {
            let mut player = Player::for_test("trader");
            player.character.state = SpawningState::Finished;
            let body = (GameEntity { unique_id: uid, ref_id: 1907 }, Health::new(100), place);
            let goods = (PlayerInventory::for_test(18), GoldPouch::new(0), Visibility::with_radius(500.));
            world.spawn((Client(Connection::detached().0), player, body, goods)).id()
        });
        world
            .run_system_once(move |live: Live| {
                assert_eq!([outside, one, two].map(|entity| live.trader(entity).unwrap().blocked), [false, true, true]);
                for pair in [[outside, one], [one, two]] {
                    assert_eq!(live.distance_squared(pair), Some(f32::INFINITY));
                }
            })
            .unwrap();
    }

    #[test]
    fn the_death_of_a_trader_ends_the_trade_and_frees_both_bags() {
        use crate::comp::EntityReference;
        use bevy::ecs::system::RunSystemOnce;
        use skrillax_server::Connection;
        let mut world = World::new();
        world.init_resource::<Time>();
        world.init_resource::<Parties>();
        world.init_resource::<Directory>();
        world.init_resource::<Offers>();
        let spot = Position::new(
            silkroad_game_base::GlobalPosition(cgmath::Vector3::new(9_000., 0., 9_000.)),
            silkroad_game_base::Heading(0.),
        );
        let pair: [EntityReference; 2] = std::array::from_fn(|i| {
            let id = GameEntity { unique_id: i as u32 + 1, ref_id: 1907 };
            let mut player = Player::for_test("trader");
            player.user.id = i as i32 + 1;
            player.preferences.set_trades(silkroad_protocol::inventory::TradesAllowedResponse::Allowed);
            player.character.state = SpawningState::Finished;
            let client = Client(Connection::detached().0);
            let bag = PlayerInventory::for_test(18);
            let body = (id, Health::new(100), spot, Visibility::with_radius(500.), GoldPouch::new(0));
            EntityReference(world.spawn((client, player, bag, body)).id(), id)
        });
        let [a, b] = [pair[0].0, pair[1].0];
        for (viewer, other) in [(a, pair[1]), (b, pair[0])] {
            world.get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(other);
        }
        let mut trades = Exchanges::default();
        trades.invite(a, b, Duration::from_secs(30)).unwrap();
        trades.answer(b, true, Duration::ZERO).unwrap();
        world.insert_resource(trades);
        let tick = |mut live: Live, mut trades: ResMut<Exchanges>| {
            let pair: Vec<_> = trades.owner.keys().copied().collect();
            trades.prune(Duration::ZERO, &live, &mut |_, _| {});
            sync_holds(&trades, &mut live.bags, pair);
        };
        let held = |world: &World| [a, b].map(|e| world.get::<PlayerInventory>(e).unwrap().exchange_held);
        world.run_system_once(tick).unwrap();
        assert_eq!(held(&world), [true, true]);
        world.get_mut::<Health>(b).unwrap().current_health = 0;
        world.run_system_once(tick).unwrap();
        assert_eq!(held(&world), [false, false]);
    }

    fn check(case: Case) {
        let runtime = Arc::new(Runtime::new().unwrap());
        let tasks = TaskCreator::from(runtime.clone());
        let _guard = runtime.enter();
        // No sockets. Drive the real systems with a controlled queue outcome.
        let pool = PgPoolOptions::new().connect_lazy_with(PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<Parties>()
            .init_resource::<Directory>()
            .init_resource::<Offers>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<Reply>()
            .add_message::<PlayerInputEvent<Command>>()
            .add_systems(Update, (reconcile, route).chain());
        let mut trades = Exchanges::default();
        let mut writes = ProgressionWrites::default();
        let mut vitals = VitalWrites::default();
        let [a, b] = std::array::from_fn(|_| {
            let mut bag = PlayerInventory::for_test(18);
            bag.wear.hits = 2;
            bag.exchange_held = true;
            app.world_mut().spawn((bag, GoldPouch::new(60))).id()
        });
        trades.invite(a, b, Duration::from_secs(30)).unwrap();
        trades.answer(b, true, Duration::ZERO).unwrap();
        trades.gold(a, 17, 60).unwrap();
        trades.confirm(a).unwrap();
        trades.confirm(b).unwrap();
        trades.approve(a).unwrap();
        let ticket = trades.approve(b).unwrap().unwrap();
        let (open, wait) = tokio::sync::oneshot::channel();
        let write = writes
            .enqueue_pair(&mut vitals, &tasks, [1, 2], [11, 22], async move {
                wait.await.unwrap();
                match case {
                    Case::Commit | Case::OneGone => Ok([43, 77].map(|gold| Outcome {
                        gold,
                        inventory: Inventory::new(19),
                    })),
                    Case::Rollback => Err(CommitError::Database(sqlx::Error::RowNotFound)),
                    Case::Stale => Err(CommitError::Stale),
                    Case::Uncertain => Err(CommitError::Uncertain(sqlx::Error::PoolClosed)),
                }
            })
            .unwrap();
        app.insert_resource(trades)
            .insert_resource(writes)
            .insert_resource(vitals)
            .insert_resource(tasks)
            .insert_resource(DbPool::from(pool))
            .insert_resource(Pending(vec![Job {
                ticket,
                approver: b,
                write,
                discarding: false,
            }]));
        app.update();
        for e in [a, b] {
            assert_eq!(app.world().get::<GoldPouch>(e).unwrap().amount(), 60);
            assert!(app.world().get::<PlayerInventory>(e).unwrap().exchange_held);
            assert!(app.world().resource::<Exchanges>().busy(e));
        }
        if matches!(case, Case::OneGone) {
            app.world_mut().despawn(a);
        }
        open.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            app.update();
            let jobs = &app.world().resource::<Pending>().0;
            if jobs.is_empty() || jobs[0].discarding {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        if matches!(case, Case::Stale | Case::Uncertain) {
            let leaving: Vec<_> = app
                .world_mut()
                .resource_mut::<Messages<ClientDisconnectedEvent>>()
                .drain()
                .map(|event| event.0)
                .collect();
            assert_eq!(leaving, [a, b]);
            app.world_mut().despawn(a);
            app.update();
            assert!(app.world().resource::<Exchanges>().busy(a));
            assert!(app.world().get::<PlayerInventory>(b).unwrap().exchange_held);
            assert_eq!(app.world().get::<GoldPouch>(b).unwrap().amount(), 60);
            app.world_mut().despawn(b);
            app.update();
        } else {
            let committed = !matches!(case, Case::Rollback);
            for (e, next) in [(a, 43), (b, 77)] {
                if e == a && matches!(case, Case::OneGone) {
                    continue;
                }
                assert_eq!(
                    app.world().get::<GoldPouch>(e).unwrap().amount(),
                    if committed { next } else { 60 }
                );
                let mut bag = app.world_mut().get_mut::<PlayerInventory>(e).unwrap();
                assert_eq!(bag.size(), if committed { 19 } else { 18 });
                assert_eq!(bag.wear.hits, 2);
                assert!(!bag.exchange_held);
                assert!(bag.changes().is_empty());
            }
        }
        assert!(app.world().resource::<Pending>().0.is_empty());
        assert!(app.world().resource::<Exchanges>().owner.is_empty());
    }

    #[test]
    fn both_wallets_and_inventories_wait_for_commit_or_rollback() {
        check(Case::Commit);
        check(Case::OneGone);
        check(Case::Rollback);
    }

    #[test]
    fn stale_or_uncertain_outcomes_hold_until_both_sessions_are_gone() {
        check(Case::Stale);
        check(Case::Uncertain);
    }
}
