//! The whole way in and out, without a database: each test answers the
//! question about the entries itself.
use super::data::{fights, Fight, Wave, ARENAS};
use super::*;
use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::npc::{NpcBundle, NpcMenu};
use crate::comp::player::Player;
use crate::comp::visibility::Visibility;
use crate::comp::Health;
use crate::event::SpawnMonster;
use crate::ext::{DbPool, EntityIdPool};
use crate::game::party::Parties;
use crate::game::recovery::Recovery;
use crate::comp::{damage::DamageReceiver, monster::RandomStroll};
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use silkroad_game_base::{Heading, LocalPosition, SpawningState};
use silkroad_protocol::dungeon::*;
use silkroad_protocol::item_chest::ItemChestNotify;
use silkroad_protocol::world::{GameNotification, GateTravelResult, WorldReset};
use skrillax_server::{Connection, DetachedPeer};
use tokio::runtime::Runtime;

#[path = "tomb_tests.rs"]
mod tomb_tests;
#[path = "temple_tests.rs"]
mod temple_tests;
#[path = "arabia_tests.rs"]
mod arabia_tests;
#[path = "trial_tests.rs"]
mod trial_tests;
#[path = "vault_tests.rs"]
mod vault_tests;
#[path = "scene_tests.rs"]
mod scene_tests;
#[path = "forgotten_tests.rs"]
mod forgotten_tests;
#[path = "cave_tests.rs"]
mod cave_tests;
#[path = "shadows_tests.rs"]
mod shadows_tests;

const SOLO: usize = 0;
const PARTY: usize = 2;
const TOWN_NPC: u32 = 900;

struct Game {
    app: App,
    _runtime: Arc<Runtime>,
}

fn town() -> Position {
    let place = LocalPosition(silkroad_definitions::Region::new(25000), cgmath::Vector3::new(500., 0., 500.));
    Position::new(place.to_global(), Heading(0.))
}

/// Two waves of one monster, ten minutes in all.
/// An open battlefield without visitors. Returns its number.
pub(super) fn open_battlefield(app: &mut App, arena: &'static Arena) -> u32 {
    let mut instances = app.world_mut().resource_mut::<Instances>();
    let entrance = data::entrance();
    let fight = Arc::new(short_fight());
    instances.last_number += 1;
    let number = instances.last_number;
    instances.copies.insert(number, MapCopy {
        arena,
        party: None,
        entered: Default::default(),
        anchor: entrance.inside(crate::comp::pos::Copied::new(number.try_into().unwrap(), entrance.position())),
        stage: Stage::Waiting,
        news: Default::default(),
        closes_at: fight.lifetime,
        warned: 0,
        empty_since: None,
        fight: Some(fight),
        trial: None,
        vault: None, scene: None,
        shadows: None,
    });
    number
}

fn short_fight() -> Fight {
    let place = data::entrance().location();
    let wave = || Wave { time: Duration::from_secs(60), monsters: vec![(1, place)] };
    Fight { lifetime: Duration::from_secs(600), waves: vec![wave(), wave()], prey: vec![], morph_stones: vec![], stone: data::Stone { ref_id: 39_628, health: 500, place: data::entrance().position() } }
}

impl Game {
    fn new() -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let _guard = runtime.enter();
        // Nothing listens there. No test may reach a database.
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(50))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        let mut settings = GameConfig::default();
        settings.systems.dungeon_calls = true;
        settings.systems.battlefield_of_infinity = true;
        settings.systems.forgotten_world = false;
        settings.systems.vicious_shadows = false;
        settings.client_timeout = 60;
        app.insert_resource(settings)
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
            .init_resource::<Time<Real>>()
            .init_resource::<Parties>()
            .init_resource::<EntityLookup>()
            .init_resource::<crate::chat::guild::Directory>()
            .init_resource::<EntityIdPool>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<crate::game::stall::Stalls>()
            .init_resource::<crate::game::exchange::Exchanges>()
            .add_message::<PlayerInputEvent<GateTravel>>()
            .add_message::<SpawnMonster>();
        #[cfg(feature = "riding-horses")]
        app.init_resource::<crate::game::mounts::Rides>();
        install(&mut app);
        let open = [SOLO, PARTY].map(|index| (ARENAS[index].gate, Arc::new(short_fight())));
        app.world_mut().resource_mut::<Instances>().fights = Some(open.into());
        let mut game = Self { app, _runtime: runtime };
        game.npc(TOWN_NPC, TOWN_MANAGER, town());
        for arena in &ARENAS {
            game.npc(1000 + arena.manager, arena.manager, data::entrance());
        }
        game
    }

    fn npc(&mut self, uid: u32, reference: u32, place: Position) {
        let local = place.position().to_local();
        let npc = NpcBundle::new(uid, reference, local, 0, NpcMenu::Special, 0, Agent::default());
        let entity = self.app.world_mut().spawn(npc).id();
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
    }

    fn join(&mut self, id: u32, level: u8) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("Player{id}"));
        (player.user.id, player.character.id) = (id as i32, id);
        player.character.state = SpawningState::Finished;
        let entity = self.app.world_mut().spawn((
            (Client(connection), player, GameEntity { unique_id: id, ref_id: 1907 }, town(), Health::new(100)),
            (Leveled::new(level, level), PlayerInventory::for_test(20), Visibility::with_radius(500.)),
            (GoalTracker::default(), AgentStateQueue::default()),
        )).id();
        (entity, peer)
    }

    fn party(&mut self, members: &[Entity]) {
        self.app.insert_resource(Parties::for_test(members, 3));
    }

    fn step(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(seconds));
        self.app.update();
    }

    fn send<T: Send + Sync + 'static>(&mut self, player: Entity, input: T) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    /// Asks the arena manager. Returns whether an entry is being counted.
    fn ask(&mut self, player: Entity, arena: usize) -> bool {
        let target = GateTravelTarget::City(ARENAS[arena].gate.into());
        self.send(player, GateTravel { unique_id: TOWN_NPC, target });
        self.waiting() == 1
    }

    fn waiting(&self) -> usize {
        self.app.world().resource::<Instances>().admissions.len()
    }

    /// Answers for the database and finishes the loading screen.
    fn counted(&mut self, player: Entity, answer: bool) {
        let (reply, taken) = tokio::sync::oneshot::channel();
        reply.send(Ok(answer)).unwrap();
        self.app.world_mut().resource_mut::<Instances>().admissions[0].answer_for_test(taken);
        self.app.update();
        self.arrive(player);
    }

    /// Whether there was a teleport to finish.
    fn arrive(&mut self, player: Entity) -> bool {
        let mut player = self.app.world_mut().entity_mut(player);
        let Some(place) = player.get::<Recovery>().and_then(Recovery::destination) else { return false };
        player.insert(place).remove::<Recovery>();
        player.get_mut::<Player>().unwrap().character.state = SpawningState::Finished;
        true
    }

    fn enter(&mut self, player: Entity, arena: usize) -> u32 {
        assert!(self.ask(player, arena));
        self.counted(player, true);
        self.copy(player)
    }

    fn copy(&self, player: Entity) -> u32 {
        self.app.world().get::<Position>(player).unwrap().copy_number()
    }

    fn region(&self, player: Entity) -> u16 {
        self.app.world().get::<Position>(player).unwrap().position().region().id()
    }

    fn open_copies(&self) -> usize {
        self.app.world().resource::<Instances>().copies.len()
    }

    /// The manager inside a copy, as unique ID and menu bits.
    fn manager(&mut self, copy: u32) -> (u32, u64) {
        let mut npcs = self.app.world_mut().query::<(Entity, &GameEntity, &NPC, &Position)>();
        let found = npcs.iter(self.app.world()).find(|(.., place)| place.copy_number() == copy);
        let (entity, object, npc, _) = found.expect("a copy has its manager");
        let result = (object.unique_id, npc.option_mask);
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(result.0, entity);
        result
    }

    /// Lets the ordered monsters appear.
    fn monsters(&mut self) -> Vec<Entity> {
        let orders: Vec<_> = self.app.world_mut().resource_mut::<Messages<SpawnMonster>>().drain().collect();
        let rarity = silkroad_definitions::rarity::EntityRarity::new(
            false, silkroad_definitions::rarity::EntityRarityType::Normal,
        );
        orders.into_iter().map(|order| {
            let place = order.beside.unwrap();
            self.app.world_mut().spawn((Monster { target: None, rarity }, place, Health::new(10))).id()
        }).collect()
    }

    fn change(&mut self, player: Entity, change: impl FnOnce(&mut EntityWorldMut)) {
        change(&mut self.app.world_mut().entity_mut(player));
    }
}

fn sent<T: 'static>(peer: &DetachedPeer) -> Vec<T> {
    crate::chat::fixture::received(peer)
}

fn refused(peer: &DetachedPeer) -> Option<u16> {
    sent::<GateTravelResult>(peer).into_iter().find_map(|reply| match reply {
        GateTravelResult::Failure { code } => Some(code),
        GateTravelResult::Success => None,
    })
}

#[test]
fn the_manager_in_the_town_lists_the_open_battlefields() {
    let mut game = Game::new();
    let mut managers = game.app.world_mut().query::<(Entity, &GameEntity)>();
    let manager = managers.iter(game.app.world()).find(|(_, npc)| npc.ref_id == TOWN_MANAGER).unwrap().0;
    let read = move |menus: crate::game::arena::Menus| menus.menu(manager, manager, 1);
    let both = bevy::ecs::system::RunSystemOnce::run_system_once(game.app.world_mut(), read).unwrap();
    assert_eq!((both.battle_arena & 0xf, both.battlefields), (0, 0b1_0001), "next to the random match");
    game.app.world_mut().resource_mut::<GameConfig>().systems.battle_arena = false;
    let open = bevy::ecs::system::RunSystemOnce::run_system_once(game.app.world_mut(), read).unwrap();
    assert_eq!((open.option_mask, open.battle_arena), (1 | 1 << 0x1f, 4), "no entry of the battle arena");
    assert_eq!(open.battlefields, 0b1_0001, "solo-75 and party-75");
    game.app.world_mut().resource_mut::<Instances>().fights = Some(Default::default());
    let closed = bevy::ecs::system::RunSystemOnce::run_system_once(game.app.world_mut(), read).unwrap();
    assert_eq!((closed.option_mask, closed.battlefields), (1, 0));
}

#[test]
fn nostrum_permission_follows_character_and_copy_lifetime() {
    let mut game = Game::new();
    let (player, _peer) = game.join(1, 75);
    let copy = game.enter(player, SOLO);
    let place = *game.app.world().get::<Position>(player).unwrap();
    let mut worlds = game.app.world_mut().resource_mut::<Instances>();
    let end = worlds.copies[&copy].closes_at;
    assert!(!worlds.allows_nostrum(&town(), 1, Duration::ZERO));
    assert!(!worlds.allows_nostrum(&place, 2, Duration::ZERO));
    assert!(worlds.allows_nostrum(&place, 1, Duration::ZERO));
    assert!(!worlds.allows_nostrum(&place, 1, end));
    worlds.copies.get_mut(&copy).unwrap().stage = Stage::Over;
    assert!(!worlds.allows_nostrum(&place, 1, Duration::ZERO));
    worlds.copies.remove(&copy);
    assert!(!worlds.allows_nostrum(&place, 1, Duration::ZERO));
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn battle_nostrum_only_restores_both_bars_in_the_admitted_copy() {
    use crate::comp::{exp::SP, gold::GoldPouch, player::Buffed, status::ActiveStatusEffects, Mana};
    use crate::game::inventory;
    use crate::world::WorldData;
    use silkroad_game_base::{Item, ItemTypeData};
    use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};

    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let reference = WorldData::items().find_id(39746).unwrap();
    assert_eq!(reference.params, [0, 70, 0, 70]);
    let mut game = Game::new();
    game.app.init_resource::<Time>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<crate::persistence::VitalWrites>()
        .init_resource::<inventory::checkout::Pending>()
        .add_message::<crate::game::titles::Achieved>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<crate::game::titles::Achieved>()
        .add_systems(Update, inventory::handle_item_use_input);
    let (a, peer) = game.join(1, 75);
    let slot = game.app.world().get::<PlayerInventory>(a).unwrap().slot_from_raw(17).unwrap();
    game.change(a, |e| {
        e.insert((Mana::with_max(200), ActiveStatusEffects::default(), Agent::default(),
            SP::new(0), Buffed::default(), GoldPouch::new(0)));
        e.get_mut::<Health>().unwrap().current_health = 10;
        e.get_mut::<Mana>().unwrap().current_mana = 90;
        e.get_mut::<PlayerInventory>().unwrap().set_item(slot, Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
            type_data: ItemTypeData::Consumable { amount: 2 },
        }).unwrap();
    });
    let state = |g: &Game| {
        let world = g.app.world();
        (world.get::<Health>(a).unwrap().current_health, world.get::<Mana>(a).unwrap().current_mana,
            world.get::<PlayerInventory>(a).unwrap().get_item_at(slot).unwrap().stack_size())
    };
    let request = || ItemUseRequest { slot: 17, type_id: [0x31, 12, 1, 13], extra: vec![] };
    game.send(a, request());
    assert!(matches!(sent::<ItemUseResponse>(&peer).as_slice(), [ItemUseResponse::Failure { .. }]));
    assert_eq!(state(&game), (10, 90, 2));
    game.enter(a, SOLO);
    for bad in [ItemUseRequest { type_id: [0x30, 12, 1, 3], ..request() },
                ItemUseRequest { extra: vec![1], ..request() }] {
        game.send(a, bad);
        assert!(matches!(sent::<ItemUseResponse>(&peer).as_slice(), [ItemUseResponse::Failure { .. }]));
        assert_eq!(state(&game), (10, 90, 2));
    }
    game.send(a, request());
    assert!(matches!(sent::<ItemUseResponse>(&peer).as_slice(), [
        ItemUseResponse::Success { slot: 17, remaining_amount: 1, type_id: [0x31, 12, 1, 13] }
    ]));
    assert_eq!(state(&game), (80, 200, 1));
    game.send(a, request());
    assert!(matches!(sent::<ItemUseResponse>(&peer).as_slice(), [ItemUseResponse::Failure { .. }]));
    assert_eq!(state(&game), (80, 200, 1));
}

#[test]
fn one_player_enters_a_fresh_copy_and_returns_to_the_town() {
    let mut game = Game::new();
    let [(a, peer), (b, _pb)] = [1, 2].map(|id| game.join(id, 75));
    let first = game.enter(a, SOLO);
    assert!(sent::<GateTravelResult>(&peer).contains(&GateTravelResult::Success));
    let second = game.enter(b, SOLO);
    assert!(first != 0 && second != 0 && first != second, "each player has an own copy");
    assert_eq!((game.region(a), game.region(b), game.open_copies()), (27091, 27091, 2));

    let (manager, bits) = game.manager(first);
    assert_eq!(bits, 1 << menu::BEGIN_BATTLE | 1 << menu::LEAVE);
    // The manager of another copy stands at the same place and is out of reach.
    let (other, _) = game.manager(second);
    game.send(a, LeaveDungeonRequest { npc: other });
    assert_eq!(sent::<LeaveDungeonReply>(&peer), [LeaveDungeonReply::Failure { code: 3 }]);
    game.send(a, LeaveDungeonRequest { npc: manager });
    assert_eq!(sent::<LeaveDungeonReply>(&peer), [LeaveDungeonReply::Success]);
    assert!(game.arrive(a));
    assert_eq!((game.copy(a), game.region(a)), (0, 25000));

    // Nobody comes back, so the copy and its manager go away.
    for _ in 0..2 {
        game.step(301);
    }
    assert!(!game.app.world().resource::<Instances>().copies.contains_key(&first));
    let mut places = game.app.world_mut().query_filtered::<&Position, With<NPC>>();
    assert!(places.iter(game.app.world()).all(|place| place.copy_number() != first));
}

#[test]
fn the_return_box_works_like_the_exit() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    let copy = game.enter(a, SOLO);
    let (npc, _) = game.manager(copy);
    game.send(a, BattlefieldRequest::Return { npc: TOWN_NPC });
    assert!(sent::<BattlefieldReply>(&peer).is_empty() && !game.arrive(a));
    game.send(a, BattlefieldRequest::Return { npc });
    assert_eq!(sent::<BattlefieldReply>(&peer), [BattlefieldReply::success(3)]);
    assert!(game.arrive(a) && game.copy(a) == 0);
}

#[test]
fn whoever_is_not_ready_stays_outside_and_loses_no_entry() {
    use codes::enter::*;
    let no_change: fn(&mut EntityWorldMut) = |_| {};
    let cases: [(u8, usize, fn(&mut EntityWorldMut), u16); 9] = [
        // The limit is about the highest level ever reached.
        (75, SOLO, |player| { player.insert(Leveled::new(75, 85)); }, LEVEL),
        (70, SOLO, no_change, LEVEL),
        (81, SOLO, no_change, LEVEL),
        (75, PARTY, no_change, PARTY_MUST_SHARE),
        (85, 1, no_change, UNAVAILABLE), // Known to the data, but without a fight.
        (75, SOLO, |player| player.get_mut::<Health>().unwrap().current_health = 0, DEAD),
        (75, SOLO, |player| player.get_mut::<PlayerInventory>().unwrap().quest_pending = true, BUSY),
        (75, SOLO, |player| { player.insert(crate::game::free_pvp::FreePvp::in_team(1)); }, BUSY),
        (75, SOLO, |player| player.get_mut::<Player>().unwrap().character.state = SpawningState::Loading, BUSY),
    ];
    for (index, (level, arena, prepare, code)) in cases.into_iter().enumerate() {
        let mut game = Game::new();
        let (a, peer) = game.join(1, level);
        game.change(a, prepare);
        assert!(!game.ask(a, arena), "case {index}");
        assert_eq!((refused(&peer), game.open_copies()), (Some(code), 0), "case {index}");
    }
    // Far away from the manager, or with an NPC that is not the manager.
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    let target = GateTravelTarget::City(ARENAS[SOLO].gate.into());
    game.send(a, GateTravel { unique_id: 1000 + ARENAS[SOLO].manager, target });
    assert_eq!((refused(&peer), game.waiting()), (Some(UNAVAILABLE), 0));
}

#[test]
fn the_daily_limit_and_a_lost_database_keep_the_player_in_town() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    assert!(game.ask(a, SOLO));
    // A second request while the first is counted takes no second entry.
    assert!(game.ask(a, SOLO));
    assert_eq!(refused(&peer), Some(codes::enter::BUSY));
    game.counted(a, false);
    assert_eq!((refused(&peer), game.copy(a), game.open_copies()), (Some(codes::enter::NO_ENTRY_LEFT), 0, 0));

    assert!(game.ask(a, SOLO));
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(10));
        game.app.update();
        if game.waiting() == 0 {
            break;
        }
    }
    assert_eq!((refused(&peer), game.copy(a)), (Some(codes::enter::UNAVAILABLE), 0));
}

#[test]
fn a_player_who_changed_while_the_entry_was_counted_stays_in_town() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    assert!(game.ask(a, SOLO));
    game.change(a, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    game.counted(a, true);
    assert_eq!((refused(&peer), game.copy(a), game.open_copies()), (Some(codes::enter::DEAD), 0, 0));
    // Somebody who left the game in the meantime opens nothing either.
    let (b, _pb) = game.join(2, 75);
    assert!(game.ask(b, SOLO));
    game.app.world_mut().despawn(b);
    let (reply, taken) = tokio::sync::oneshot::channel();
    reply.send(Ok(true)).unwrap();
    game.app.world_mut().resource_mut::<Instances>().admissions[0].answer_for_test(taken);
    game.app.update();
    assert_eq!((game.waiting(), game.open_copies()), (0, 0));
}

#[test]
fn the_leader_opens_the_party_copy_and_members_follow_once() {
    let mut game = Game::new();
    let [(leader, _pl), (member, pm), (third, pt)] = [1, 2, 3].map(|id| game.join(id, 75));
    game.party(&[leader, member, third]);
    assert!(!game.ask(member, PARTY));
    assert_eq!(refused(&pm), Some(codes::enter::NOT_LEADER));
    assert!(!game.ask(leader, SOLO), "a party cannot enter a battlefield for one");
    let copy = game.enter(leader, PARTY);
    assert_eq!(game.enter(member, PARTY), copy);
    // Out and in again is not possible.
    let (npc, bits) = game.manager(copy);
    assert_ne!(bits & 1 << menu::CALL_PARTY, 0);
    game.send(member, LeaveDungeonRequest { npc });
    assert!(game.arrive(member));
    assert!(!game.ask(member, PARTY));
    assert_eq!(refused(&pm), Some(codes::enter::NO_ENTRY_LEFT));
    // Without shared experience and items nobody enters.
    game.app.insert_resource(Parties::for_test(&[leader, third], 1));
    assert!(!game.ask(third, PARTY));
    assert_eq!(refused(&pt), Some(codes::enter::PARTY_MUST_SHARE));
}

fn call_of(peer: &DetachedPeer) -> Option<CallQuestion> {
    sent::<CallQuestion>(peer).pop()
}

#[test]
fn a_called_member_moves_only_after_a_yes() {
    let mut game = Game::new();
    let [(leader, pl), (member, pm), (third, pt)] = [1, 2, 3].map(|id| game.join(id, 75));
    game.party(&[leader, member, third]);
    // Nobody calls from the town, and nobody but the leader calls at all.
    game.send(leader, CallRequest { member: 2 });
    assert_eq!(sent::<CallReply>(&pl), [CallReply::Failure { code: codes::call::BUSY }]);
    let copy = game.enter(leader, PARTY);
    sent::<GateTravelResult>(&pl);
    game.send(leader, CallRequest { member: 2 });
    assert_eq!(sent::<CallReply>(&pl), [CallReply::Sent]);
    let question = call_of(&pm).unwrap();
    assert_eq!(question.leader, "Player1");
    assert!(!game.arrive(member), "a question moves nobody");
    // The next call has to wait five seconds.
    game.send(leader, CallRequest { member: 3 });
    assert_eq!(sent::<CallReply>(&pl), [CallReply::Failure { code: codes::call::PENDING }]);

    // Somebody else cannot answer, and a no ends the question.
    let answer = |accepted| CallAnswer { call: question.call, unknown: 0, accepted };
    game.send(third, answer(1));
    assert_eq!(game.waiting(), 0);
    game.send(member, answer(0));
    game.send(member, answer(1));
    assert_eq!((game.waiting(), sent::<CallAnswerReply>(&pm).len()), (0, 0));

    game.step(6);
    game.send(leader, CallRequest { member: 3 });
    let question = call_of(&pt).unwrap();
    game.send(third, CallAnswer { call: question.call, unknown: 0, accepted: 1 });
    assert_eq!(game.waiting(), 1);
    game.counted(third, true);
    assert_eq!(sent::<CallAnswerReply>(&pt), [CallAnswerReply::Success]);
    assert_eq!(game.copy(third), copy);
}

#[test]
fn a_late_yes_or_one_after_a_party_change_is_refused() {
    let mut game = Game::new();
    let [(leader, _pl), (member, pm), (third, _pt)] = [1, 2, 3].map(|id| game.join(id, 75));
    game.party(&[leader, member, third]);
    game.enter(leader, PARTY);
    game.send(leader, CallRequest { member: 2 });
    let question = call_of(&pm).unwrap();
    game.step(26);
    game.send(member, CallAnswer { call: question.call, unknown: 0, accepted: 1 });
    assert_eq!((game.waiting(), game.copy(member)), (0, 0));

    game.send(leader, CallRequest { member: 2 });
    let question = call_of(&pm).unwrap();
    // A new party has a new number.
    let mut parties = Parties::for_test(&[leader, Entity::from_bits(9_999)], 3);
    parties.form_for_test(&[member, third], 3);
    game.app.insert_resource(parties);
    game.send(member, CallAnswer { call: question.call, unknown: 0, accepted: 1 });
    assert!(matches!(sent::<CallAnswerReply>(&pm)[..], [CallAnswerReply::Failure { .. }]));
    assert_eq!((game.waiting(), game.copy(member)), (0, 0));
}

#[test]
fn the_window_shows_who_can_be_called() {
    let mut game = Game::new();
    let [(leader, pl), (member, _pm), (low, _p3), (inside, _p4), (spent, _p5)] =
        [(1, 75), (2, 75), (3, 20), (4, 75), (5, 75)].map(|(id, level)| game.join(id, level));
    game.party(&[leader, member, low, inside, spent]);
    let copy = game.enter(leader, PARTY);
    game.enter(inside, PARTY);
    let (npc, _) = game.manager(copy);
    game.send(leader, CallListRequest { npc: TOWN_NPC });
    assert_eq!(sent::<CallListReply>(&pl), [CallListReply::Failure { code: codes::enter::BUSY }]);
    game.app.world_mut().write_message(PlayerInputEvent::new(leader, CallListRequest { npc }));
    game.app.update();
    let (reply, entries) = tokio::sync::oneshot::channel();
    reply.send(Ok([(2, 2), (3, 2), (4, 1), (5, 0)].into())).unwrap();
    game.app.world_mut().resource_mut::<Instances>().lists[0].answer_for_test(entries);
    game.app.update();
    let row = |member, state, level| CallRow { member, state, level, minutes_left: 10 };
    assert_eq!(sent::<CallListReply>(&pl), [CallListReply::Rows(vec![
        row(2, CallState::Possible, 75),
        row(3, CallState::Impossible, 20),
        row(4, CallState::Inside, 75),
        row(5, CallState::Impossible, 75),
    ])]);
}

#[test]
fn waves_follow_each_other_and_the_battle_starts_once() {
    let mut game = Game::new();
    let [(leader, pl), (member, pm)] = [1, 2].map(|id| game.join(id, 75));
    game.party(&[leader, member]);
    game.enter(leader, PARTY);
    game.enter(member, PARTY);
    game.send(member, BattlefieldRequest::Begin);
    let failure = |code| [BattlefieldReply::failure(1, code)];
    assert_eq!(sent::<BattlefieldReply>(&pm), failure(codes::battlefield::NOT_LEADER));
    assert!(game.monsters().is_empty());
    game.send(leader, BattlefieldRequest::Begin);
    assert_eq!(sent::<BattlefieldReply>(&pl), [BattlefieldReply::success(1)]);
    let first = game.monsters();
    assert_eq!(first.len(), 1);
    assert_eq!(game.copy(first[0]), game.copy(leader));
    game.send(leader, BattlefieldRequest::Begin);
    assert_eq!(sent::<BattlefieldReply>(&pl), failure(codes::battlefield::ALREADY_STARTED));

    game.step(10);
    assert!(game.monsters().is_empty(), "the first wave still lives");
    game.app.world_mut().get_mut::<Health>(first[0]).unwrap().current_health = 0;
    game.step(1);
    let second = game.monsters();
    assert_eq!(second.len(), 1);
    game.step(70);
    assert!(game.monsters().is_empty(), "nothing follows the last wave");
    game.app.world_mut().despawn(second[0]);
    game.step(1);
    let copy = game.copy(leader);
    assert_eq!(game.app.world().resource::<Instances>().copies[&copy].stage, Stage::Over);
    // The text gives three minutes, then everybody is sent home.
    game.step(178);
    assert!(!game.arrive(leader));
    game.step(2);
    assert!(game.arrive(leader) && game.arrive(member));
    assert_eq!((game.copy(leader), game.region(member), game.open_copies()), (0, 25000, 0));
}

fn news(peer: &DetachedPeer) -> Vec<BattlefieldNews> {
    sent::<BattlefieldNotice>(peer).into_iter().map(|notice| notice.news).collect()
}

fn entries_read(game: &mut Game, copy: u32, left: &[(u32, u8)]) {
    let mut instances = game.app.world_mut().resource_mut::<Instances>();
    instances.copies.get_mut(&copy).unwrap().news.answer_for_test(left.iter().copied().collect());
    game.app.update();
}

#[test]
fn everybody_inside_hears_of_each_wave_and_of_the_victory_once() {
    let mut game = Game::new();
    let [(leader, pl), (member, pm), (late, pt), (_other, po)] = [1, 2, 3, 4].map(|id| game.join(id, 75));
    game.party(&[leader, member, late]);
    let copy = game.enter(leader, PARTY);
    game.app.update();
    entries_read(&mut game, copy, &[(1, 1)]);
    assert_eq!(news(&pl), [BattlefieldNews::EntriesLeft { entries: 1 }]);
    game.enter(member, PARTY);
    game.app.update();
    entries_read(&mut game, copy, &[(2, 0)]);
    assert_eq!(news(&pm), [BattlefieldNews::EntriesLeft { entries: 0 }]);
    game.send(leader, BattlefieldRequest::Begin);
    let first = game.monsters();
    let start = [BattlefieldNews::Began, BattlefieldNews::Wave { number: 1 }];
    assert_eq!((news(&pl), news(&pm)), (start.to_vec(), start.to_vec()));
    // Whoever arrives in the middle hears of the wave that runs, not of the start.
    game.enter(late, PARTY);
    game.app.update();
    assert_eq!(news(&pt), [BattlefieldNews::Wave { number: 1 }]);
    game.step(10);
    assert!(news(&pl).is_empty());
    game.app.world_mut().despawn(first[0]);
    game.step(1);
    let second = game.monsters();
    // One of them is on a loading screen when the battle is won.
    game.change(member, |player| player.get_mut::<Player>().unwrap().character.state = SpawningState::Loading);
    game.step(10);
    game.app.world_mut().despawn(second[0]);
    game.step(1);
    let won = BattlefieldNews::Ended(BattlefieldEnd::Won);
    assert_eq!(news(&pl), [BattlefieldNews::Wave { number: 2 }, won]);
    assert_eq!(news(&pm), [BattlefieldNews::Wave { number: 2 }]);
    game.change(member, |player| player.get_mut::<Player>().unwrap().character.state = SpawningState::Finished);
    game.step(1);
    assert_eq!((news(&pm), news(&pl), news(&po)), (vec![won], vec![], vec![]));
    let warned = sent::<GameNotification>(&pl).into_iter().any(|notice| matches!(notice, GameNotification::DungeonCloses { .. }));
    assert!(!warned, "the victory names the time");
}

#[test]
fn the_battle_is_lost_when_the_guardian_stone_falls() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    let (b, _other) = game.join(2, 75);
    let copy = game.enter(a, SOLO);
    let elsewhere = game.enter(b, SOLO);
    let mut stones = game.app.world_mut().query_filtered::<(Entity, &GameEntity, &Health, &Position), With<stone::GuardianStone>>();
    let stones: Vec<_> = stones.iter(game.app.world()).map(|(id, object, health, place)| (id, object.ref_id, health.current_health, place.copy_number())).collect();
    let find = |copy| stones.iter().find(|stone| stone.3 == copy).unwrap();
    assert_eq!(stones.len(), 2);
    let &(stone, reference, health, _) = find(copy);
    assert_eq!((reference, health), (39_628, 500));
    game.send(a, BattlefieldRequest::Begin);
    let mob = game.monsters()[0];
    let stroll = RandomStroll::new(town().location(), 300., 1..2);
    game.app.world_mut().entity_mut(mob).insert((stroll, DamageReceiver::default()));
    game.step(5);
    let world = game.app.world();
    assert_eq!(world.get::<stone::Besieger>(mob).unwrap().stone, stone);
    let place = *world.get::<Position>(stone).unwrap();
    assert!(world.get::<RandomStroll>(mob).unwrap().in_pursuit_area(place.location()));
    let hated = world.get::<GameEntity>(stone).unwrap().unique_id;
    assert_eq!(world.get::<DamageReceiver>(mob).unwrap().highest_threat_attacker(None), Some(hated));
    // The stone of another copy changes nothing here.
    let other = find(elsewhere).0;
    game.app.world_mut().get_mut::<Health>(other).unwrap().reduce(500);
    game.step(1);
    assert!(!news(&peer).iter().any(|news| matches!(news, BattlefieldNews::Ended(_))));
    game.app.world_mut().get_mut::<Health>(stone).unwrap().reduce(500);
    game.step(1);
    assert_eq!(news(&peer), [BattlefieldNews::Ended(BattlefieldEnd::StoneFell)]);
    game.step(9);
    assert!(!game.arrive(a) && game.copy(a) == copy && game.monsters().is_empty());
    game.step(1);
    assert!(game.arrive(a) && game.copy(a) == 0);
    assert!(game.app.world().get_entity(stone).is_err());
}

#[test]
fn a_victory_gives_everybody_inside_one_coin() {
    let mut game = Game::new();
    let [(leader, pl), (member, pm), (_outside, po)] = [1, 2, 3].map(|id| game.join(id, 75));
    game.party(&[leader, member]);
    game.enter(leader, PARTY);
    game.enter(member, PARTY);
    game.send(leader, BattlefieldRequest::Begin);
    for wave in 0..2 {
        let mob = game.monsters()[0];
        game.step(10);
        assert!([&pl, &pm].iter().all(|peer| sent::<ItemChestNotify>(peer).is_empty()), "{wave}");
        game.app.world_mut().despawn(mob);
        game.step(1);
    }
    game.step(5);
    assert_eq!([&pl, &pm, &po].map(|peer| sent::<ItemChestNotify>(peer).len()), [1, 1, 0]);
}

#[test]
fn a_battle_that_nobody_begins_ends_after_five_minutes() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    let copy = game.enter(a, SOLO);
    game.step(299);
    // No database answers here, and then there is no text about the entries.
    assert!(news(&peer).is_empty() && !game.arrive(a));
    game.step(1);
    assert_eq!(news(&peer), [BattlefieldNews::Ended(BattlefieldEnd::NeverBegan)]);
    game.send(a, BattlefieldRequest::Begin);
    assert_eq!(sent::<BattlefieldReply>(&peer), [BattlefieldReply::failure(1, codes::battlefield::ALREADY_STARTED)]);
    assert!(game.monsters().is_empty());
    game.step(9);
    assert!(!game.arrive(a) && game.copy(a) == copy);
    game.step(1);
    assert!(game.arrive(a) && game.copy(a) == 0 && news(&peer).is_empty());
}

#[test]
fn anyone_inside_begins_when_the_leader_is_gone() {
    let mut game = Game::new();
    let [(leader, _pl), (member, pm)] = [1, 2].map(|id| game.join(id, 75));
    game.party(&[leader, member]);
    let copy = game.enter(leader, PARTY);
    game.enter(member, PARTY);
    let refused = [BattlefieldReply::failure(1, codes::battlefield::NOT_LEADER)];
    // A leader who walked off the map comes back in a moment.
    game.change(leader, |player| {
        let place = *player.get::<Position>().unwrap();
        player.insert(place.beside(town().position(), Heading(0.)));
    });
    game.app.update();
    game.send(member, BattlefieldRequest::Begin);
    assert_eq!(sent::<BattlefieldReply>(&pm), refused);
    assert!(game.arrive(leader) && game.copy(leader) == copy);
    let (npc, _) = game.manager(copy);
    game.send(leader, LeaveDungeonRequest { npc });
    assert!(game.arrive(leader));
    game.send(member, BattlefieldRequest::Begin);
    assert_eq!(sent::<BattlefieldReply>(&pm), [BattlefieldReply::success(1)]);
    assert_eq!(game.monsters().len(), 1);
}

#[test]
fn leaving_ends_a_return_scroll() {
    use crate::comp::player::PendingReturnScroll;
    // The exit, and the end of the time.
    for closes in [false, true] {
        let mut game = Game::new();
        let (a, _peer) = game.join(1, 75);
        let copy = game.enter(a, SOLO);
        let (npc, _) = game.manager(copy);
        game.change(a, |player| {
            player.insert(PendingReturnScroll {
                destination: town(), expires_at: Duration::MAX, kind: crate::comp::player::ReturnKind::Town, settling: false,
            });
        });
        if closes { game.step(601) } else { game.send(a, LeaveDungeonRequest { npc }) }
        assert!(!game.app.world().entity(a).contains::<PendingReturnScroll>());
        assert!(game.arrive(a) && game.copy(a) == 0);
    }
}

#[test]
fn late_things_vanish_after_the_last_copy_closed() {
    let mut game = Game::new();
    let (a, _peer) = game.join(1, 75);
    game.enter(a, SOLO);
    let inside = *game.app.world().get::<Position>(a).unwrap();
    game.step(601);
    assert!(game.arrive(a));
    game.step(1);
    assert_eq!(game.open_copies(), 0);
    let late = game.app.world_mut().spawn(inside).id();
    game.step(1);
    assert!(game.app.world().get_entity(late).is_err());
}

#[test]
fn a_contestant_of_an_arena_cannot_enter() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    game.change(a, |player| { player.insert(crate::game::arena::Contestant::for_test(town())); });
    assert!(!game.ask(a, SOLO));
    assert_eq!(refused(&peer), Some(codes::enter::BUSY));
}

#[test]
fn a_wave_that_is_not_beaten_in_time_brings_the_next_one() {
    let mut game = Game::new();
    let (a, _peer) = game.join(1, 75);
    game.enter(a, SOLO);
    game.send(a, BattlefieldRequest::Begin);
    let first = game.monsters();
    game.step(61);
    assert_eq!(game.monsters().len(), 1);
    assert!(game.app.world().get_entity(first[0]).is_ok());
}

#[test]
fn time_out_warns_once_and_clears_the_copy() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    game.enter(a, SOLO);
    game.send(a, BattlefieldRequest::Begin);
    let monster = game.monsters()[0];
    sent::<GameNotification>(&peer);
    for _ in 0..3 {
        game.step(101);
    }
    game.step(1);
    let warnings: Vec<_> = sent::<GameNotification>(&peer).into_iter()
        .filter_map(|notice| if let GameNotification::DungeonCloses { minutes } = notice { Some(minutes) } else { None })
        .collect();
    assert_eq!(warnings, [5]);
    game.step(400);
    assert!(game.arrive(a));
    assert_eq!((game.copy(a), game.region(a)), (0, 25000));
    assert!(game.app.world().get_entity(monster).is_err(), "nothing is left behind");
}

#[test]
fn a_dead_player_goes_home_dead_and_a_party_change_counts() {
    let mut game = Game::new();
    let [(leader, _pl), (member, _pm), (third, pt)] = [1, 2, 3].map(|id| game.join(id, 75));
    game.party(&[leader, member, third]);
    let copy = game.enter(leader, PARTY);
    game.enter(member, PARTY);
    game.enter(third, PARTY);
    // The third player leaves the party and is sent home, the others stay.
    let (npc, _) = game.manager(copy);
    game.party(&[leader, member]);
    game.app.update();
    assert!(game.arrive(third) && game.copy(third) == 0);
    assert_eq!(sent::<WorldReset>(&pt).last().map(|reset| reset.region), Some(25000));
    assert!(!game.arrive(leader) && !game.arrive(member));
    // The dead cannot use the exit. The end of the copy takes them out.
    game.change(member, |player| player.get_mut::<Health>().unwrap().current_health = 0);
    game.send(member, LeaveDungeonRequest { npc });
    assert!(!game.arrive(member));
    // The party is gone, for example because one of two lost the connection.
    game.app.insert_resource(Parties::default());
    game.app.update();
    assert!(!game.arrive(leader) && !game.arrive(member));
    game.step(601);
    assert!(game.arrive(member) && game.copy(member) == 0);
    assert!(game.app.world().get::<Health>(member).unwrap().is_dead());
}

#[test]
fn a_number_from_an_earlier_run_leads_home() {
    // Nobody is saved inside, but nothing may depend on that.
    let mut game = Game::new();
    let (a, _peer) = game.join(1, 75);
    let old = crate::comp::pos::Copied::new(std::num::NonZeroU32::new(77).unwrap(), town().position());
    game.change(a, |player| { player.insert(data::entrance().inside(old)); });
    game.app.update();
    assert!(game.arrive(a));
    assert_eq!((game.copy(a), game.region(a)), (0, 25000));
}

#[test]
fn without_the_switches_or_a_fight_nothing_happens() {
    let mut game = Game::new();
    let (a, peer) = game.join(1, 75);
    {
        let mut settings = game.app.world_mut().resource_mut::<GameConfig>();
        settings.systems.dungeon_calls = false;
        settings.systems.battlefield_of_infinity = false;
    }
    let request = GateTravel { unique_id: TOWN_NPC, target: GateTravelTarget::City(228) };
    assert!(!claims_travel(game.app.world().resource::<GameConfig>(), &request), "the travel list refuses it instead");
    assert!(!game.ask(a, SOLO));
    game.send(a, BattlefieldRequest::Begin);
    game.send(a, CallListRequest { npc: TOWN_NPC });
    game.send(a, CallRequest { member: 1 });
    game.send(a, LeaveDungeonRequest { npc: TOWN_NPC });
    assert!(peer.sent().is_none());
    // Neither battlefield nor Vicious Shadows is a place in the open world.
    assert!(ARENAS.iter().all(|arena| separate_copy(arena.gate)) && separate_copy(341) && !separate_copy(5));
}

#[test]
fn an_incomplete_fight_stays_closed() {
    let read = |text: &str| {
        let source = config::File::from_str(text, config::FileFormat::Toml);
        config::Config::builder().add_source(source).build().unwrap().try_deserialize::<DungeonConfig>()
    };
    let navmesh = Navmesh::from(silkroad_navmesh::GlobalNavmesh::default());
    assert!(fights(&read("").unwrap(), &navmesh).is_empty());
    let config = read("[battlefields.solo-75]\nwaves = []\n[battlefields.nowhere]\nwaves = []").unwrap();
    assert_eq!((config.battlefields.len(), config.battlefields["solo-75"].minutes), (2, 60));
    assert!(fights(&config, &navmesh).is_empty());
    assert!(read("[battlefields.solo-75]\nwave = []").is_err(), "a misspelled key must not be ignored");
    let wave = "[battlefields.solo-75]\nwaves = [{ seconds = 60, monsters = [] }]";
    assert!(fights(&read(wave).unwrap(), &navmesh).is_empty());
}

/// The gates, managers, levels and the map of the real game data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn the_client_data_agrees_and_a_fight_can_be_filled_in() {
    use crate::world::WorldData;
    let open = |name| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(name).unwrap(), "169841").unwrap();
    let media = open("SILKROAD_MEDIA_PK2");
    WorldData::load_data_from(&media).unwrap();
    let place = data::entrance().position().to_local();
    let navmesh = silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&open("SILKROAD_DATA_PK2"), |region| {
        region.id() == place.0.id()
    });
    let navmesh = Navmesh::from(navmesh.unwrap());
    let npcs = silkroad_data::npc_pos::NpcPosition::from(&media).unwrap();
    for arena in &ARENAS {
        let gate = &WorldData::teleports()[&arena.gate];
        assert_eq!(gate.spawn_region.id(), place.0.id(), "{}", arena.name);
        assert_eq!((gate.spawn_x as f32, gate.spawn_y as f32, gate.spawn_z as f32), (place.1.x, place.1.y, place.1.z));
        assert!(npcs.iter().any(|npc| (npc.npc_id, npc.region) == (arena.manager, place.0.id())), "{}", arena.name);
        assert!(WorldData::gate_links().iter().any(|link| (link.source_id, link.target_id) == (227, arena.gate)));
    }
    let config = |code: &str, x| {
        let monsters = vec![data::GroupConfig { code: code.into(), count: 3, x, z: 1000. }];
        let fight = data::FightConfig { minutes: 60, waves: vec![data::WaveConfig { seconds: 60, monsters }], morph_stones: vec![] };
        DungeonConfig { battlefields: [("solo-75".to_owned(), fight)].into(), ..Default::default() }
    };
    let mut all = config("MOB_MUHAN_AM_CRAB", 800.);
    let fight = all.battlefields["solo-75"].clone();
    all.battlefields = ARENAS.iter().filter(|arena| (228..=235).contains(&arena.gate)).map(|arena| (arena.name.to_owned(), fight.clone())).collect();
    let open = fights(&all, &navmesh);
    assert_eq!(open[&228].waves[0].monsters.len(), 3);
    let mut stones: Vec<_> = open.values().map(|fight| (fight.stone.ref_id, fight.stone.health)).collect();
    stones.sort_unstable();
    assert_eq!(stones, [
        (39_628, 2_250_000), (40_780, 3_000_000), (40_781, 2_625_000), (40_782, 5_250_000),
        (40_783, 6_075_000), (40_784, 4_500_000), (40_785, 10_125_000), (40_786, 7_875_000),
    ]);
    // The fights of the server open all eight, and every monster can walk to the stone.
    #[derive(serde::Deserialize)]
    struct Ready {
        game: ReadyGame,
    }
    #[derive(serde::Deserialize)]
    struct ReadyGame {
        dungeons: DungeonConfig,
    }
    let source = ::config::File::from_str(include_str!("../../../../config-templates/battlefields.toml"), ::config::FileFormat::Toml);
    let ready: Ready = ::config::Config::builder().add_source(source).build().unwrap().try_deserialize().unwrap();
    let ready = fights(&ready.game.dungeons, &navmesh);
    assert_eq!(ready.keys().copied().collect::<Vec<_>>(), (228..=235).collect::<Vec<u16>>());
    assert!(ready.values().all(|fight| fight.waves.len() == 20));
    for (_, place) in ready.values().flat_map(|fight| &fight.waves).flat_map(|wave| &wave.monsters) {
        let start = Position::new(place.with_y(navmesh.walkable_height(*place).unwrap()), Heading(0.));
        assert!(navmesh.clear_segment(&start, ready[&228].stone.place.to_location(), |_| true), "{:?}", start.position().to_local().1);
    }
    // The victory pays what the monsters would have given, and they give nothing themselves.
    let mut game = Game::new();
    game.app.world_mut().resource_mut::<Instances>().fights = Some(ready.into_iter().map(|(gate, fight)| (gate, Arc::new(fight))).collect());
    let mut settings = game.app.world_mut().resource_mut::<GameConfig>();
    (settings.drop.experience, settings.drop.sp_experience) = (1., 1.);
    let (winner, _peer) = game.join(1, 75);
    let copy = game.enter(winner, SOLO);
    let instances = game.app.world().resource::<Instances>();
    assert!(instances.withholds(copy) && !instances.withholds(0));
    let prey = instances.copies[&copy].fight.as_ref().unwrap().prey.len();
    assert_eq!(prey, 152);
    game.app.world_mut().resource_mut::<Instances>().copies.get_mut(&copy).unwrap().news.unpaid = true;
    game.app.update();
    game.app.update();
    let paid: Vec<_> = game.app.world_mut().resource_mut::<Messages<crate::game::exp::ReceiveExperienceEvent>>().drain().collect();
    let [gain] = &paid[..] else { panic!("one payment for one player") };
    assert_eq!(gain.target.0, winner);
    assert!(gain.exp > 152 && gain.sp > 152 * 100, "{} {}", gain.exp, gain.sp);
    for bad in [config("MOB_NO_SUCH", 800.), config("NPC_CH_SMITH", 800.), config("MOB_CH_TIGERWOMAN", 800.), config("MOB_MUHAN_AM_CRAB", 5000.)] {
        assert!(fights(&bad, &navmesh).is_empty());
    }
}

/// Runs in temporary tables on one connection, so no stored data changes.
#[tokio::test]
#[ignore = "needs DATABASE_URL with a local PostgreSQL server"]
async fn entries_are_counted_per_day_and_battlefield() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let migration = include_str!("../../../../migrations/20261229000023_dungeon_entries.sql");
    let tables = format!(
        "CREATE TEMP TABLE characters (id integer PRIMARY KEY); INSERT INTO characters VALUES (1), (2); {}",
        migration.replace("CREATE TABLE", "CREATE TEMP TABLE"),
    );
    sqlx::raw_sql(&tables).execute(&pool).await.unwrap();
    use super::entries::{give_back, left, left_at, take};
    for expected in [true, true, false] {
        assert_eq!(take(&pool, 1, 228).await.unwrap(), expected);
    }
    assert!(take(&pool, 1, 230).await.unwrap() && take(&pool, 2, 228).await.unwrap());
    assert_eq!(left(&pool, vec![1, 2, 3], 228).await.unwrap(), [(1, 0), (2, 1), (3, 2)].into());
    give_back(&pool, 1, 228).await.unwrap();
    assert!(take(&pool, 1, 228).await.unwrap() && !take(&pool, 1, 228).await.unwrap());
    // The building of the tomb shows three depths at once, for each character on its own.
    assert!(take(&pool, 1, 166).await.unwrap() && take(&pool, 2, 165).await.unwrap() && take(&pool, 2, 165).await.unwrap());
    let tomb = [165, 166, 167];
    assert_eq!(left_at(&pool, 1, tomb).await.unwrap(), [2, 1, 2]);
    assert_eq!(left_at(&pool, 2, tomb).await.unwrap(), [0, 2, 2]);
    // A new day starts from zero, and an entry of yesterday is not given back.
    sqlx::query("UPDATE character_dungeon_entries SET day = day - 1").execute(&pool).await.unwrap();
    give_back(&pool, 1, 228).await.unwrap();
    assert_eq!(left(&pool, vec![1], 228).await.unwrap(), [(1, 2)].into());
    assert_eq!(left_at(&pool, 2, tomb).await.unwrap(), [2, 2, 2]);
    assert!(take(&pool, 1, 228).await.unwrap() && take(&pool, 1, 228).await.unwrap());
    assert!(!take(&pool, 1, 228).await.unwrap());
}
