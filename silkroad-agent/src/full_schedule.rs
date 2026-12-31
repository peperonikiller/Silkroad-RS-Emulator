//! Builds the same app as `main`, without the network plugins and the database.
//! Bevy reports conflicting queries and missing resources only when a schedule runs.
use super::*;
use crate::event::{ClientConnectedEvent, ClientDisconnectedEvent};
use std::path::Path;

/// Run this test on its own. It changes the working directory, because the
/// loot and starter gear settings are relative to the repository root.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it, and run this test alone"]
fn full_schedule_initialises_and_runs() {
    run(true, false);
}

/// The same with every system turned off. Run it on its own too.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 with Data.pk2 beside it, and run this test alone"]
fn full_schedule_runs_without_the_new_systems() {
    run(false, false);
}

#[test]
#[ignore = "requires staged winter Media.pk2 and neighboring Data.pk2. Run alone"]
fn full_schedule_winter_bosses_and_so_ok() {
    run(true, true);
}

fn run(systems: bool, winter: bool) {
    schedule(systems,winter,None);
}

#[test]
#[ignore="Requires local packs and a fresh migrated portal_training_test database on loopback"]
fn portal_training_round_trip(){
    schedule(true,false,Some(std::env::var("PORTAL_TEST_URL").unwrap()));
}

fn schedule(systems: bool, winter: bool, fixture: Option<String>) {
    let media = std::path::absolute(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap()).unwrap();
    std::env::set_current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()).unwrap();
    // Only the tracked defaults. A developer's own settings stay out of the test.
    let mut game = ::config::Config::builder()
        .add_source(::config::File::from_str(
            include_str!("../conf/default.toml"),
            ::config::FileFormat::Toml,
        ))
        .set_override("game.data-location", media.parent().unwrap().to_str().unwrap())
        .unwrap()
        .build()
        .unwrap()
        .try_deserialize::<crate::config::GameServerConfig>()
        .unwrap()
        .game;
    // Zero leaves out the schedule runner. The test drives each tick.
    game.desired_ticks = 0;
    if !systems {
        game.systems = crate::config::SystemsConfig::NONE;
    }
    assert_eq!(
        (game.systems.companions, game.systems.target_support),
        (systems, systems)
    );
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    // Nothing listens there, so every query fails without a database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let portal=fixture.is_some();
    let pool=if let Some(url)=fixture {
        let opts=url.parse::<sqlx::postgres::PgConnectOptions>().unwrap();
        assert_eq!(opts.get_host(),"127.0.0.1");
        assert_eq!(opts.get_database(),Some("portal_training_test"));
        let pool=runtime.block_on(sqlx::PgPool::connect_with(opts)).unwrap();
        assert_eq!(runtime.block_on(sqlx::query_scalar::<_,i64>("SELECT count(*) FROM users").fetch_one(&pool)).unwrap(),0);
        pool
    }else{pool};
    let mut app = App::new();
    app.add_plugins((DiagnosticsPlugin, TimePlugin, TaskPoolPlugin::default()))
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource(management::ShutdownRequest::default())
        .insert_resource(cluster_router::AgentClusterBridge::default())
        .insert_resource::<CharacterPersistenceResource>(CharacterPersistence::new(pool.clone()).into())
        .insert_resource::<UserPersistenceResource>(UserPersistence::new(pool.clone()).into())
        .insert_resource::<DbPool>(pool.clone().into())
        .add_plugins(ServerPlugin::new(game, 1))
        // NetworkPlugin would open a port.
        .add_message::<ClientDisconnectedEvent>()
        .add_message::<ClientConnectedEvent>()
        .add_systems(Last, net::despawn_disconnected)
        .add_plugins((
            ReceivePlugin,
            SynchronizationPlugin,
            AgentPlugin,
            PersistencePlugin,
            WorldPlugin,
        ))
        .add_plugins(LoginPlugin::new(LoginQueue::new(CapacityController::new(10), 30)))
        .add_plugins((GamePlugin, MallPlugin, CommandPlugin))
        .add_systems(Update, cluster_router::sync_cluster_metrics_and_notices)
        .add_systems(Last, management::stop_when_idle.after(net::despawn_disconnected));
    app.finish();
    app.cleanup();
    if portal {
        crate::management::admin::training::test::exercise(&mut app,&runtime,pool);
        return;
    }
    if winter {
        crate::game::events::seasonal::simulate_final_wave(app.world_mut());
    }
    for _ in 0..20 {
        app.update();
        std::thread::sleep(Duration::from_millis(20));
    }
    let monsters = app
        .world_mut()
        .query::<&crate::comp::monster::Monster>()
        .iter(app.world())
        .count();
    let entities = app
        .world_mut()
        .query::<&crate::comp::GameEntity>()
        .iter(app.world())
        .count();
    assert!(entities > monsters, "NPCs should be in the world");
    assert!(app.should_exit().is_none());
    if systems {
        the_ghosts_of_the_ritual_leave_their_fragment(&mut app);
        the_client_sees_the_companions_keep_up(&mut app);
    }
    if winter {
        use crate::comp::{monster::SpawnedBy, GameEntity};
        let world = app.world_mut();
        let mut bosses = world
            .query::<(&GameEntity, &SpawnedBy)>()
            .iter(world)
            .filter_map(|(id, by)| match by {
                SpawnedBy::Winter(_, Some(slot)) => Some((*slot, id.ref_id)),
                _ => None,
            })
            .collect::<Vec<_>>();
        bosses.sort_unstable();
        assert_eq!(bosses, [(0, 44434), (1, 44434), (2, 44434), (3, 44435)]);
        use silkroad_data::DataEntry;
        let hosts = world
            .query::<(&GameEntity, &crate::game::events::HoldsEvent)>()
            .iter(world)
            .filter(|(id, _)| {
                crate::world::WorldData::characters()
                    .find_id(id.ref_id)
                    .is_some_and(|data| data.code() == "NPC_CH_EVENT_KISAENG1")
            })
            .count();
        assert!(hosts > 0, "expected an active So-Ok");
        let genies = world
            .query::<(&GameEntity, &crate::game::events::HoldsEvent)>()
            .iter(world)
            .filter(|(id, _)| id.ref_id == 41370)
            .count();
        assert!(genies >= 5, "expected five Homeless Genies, found {genies}");
        for manager in 40771..=40775 {
            assert!(world.query::<&GameEntity>().iter(world).any(|id| id.ref_id == manager), "missing daily manager {manager}");
        }
    }
}

/// Quests 352 and 358 from the way in to the drop, with the client data and all systems at work.
fn the_ghosts_of_the_ritual_leave_their_fragment(app: &mut App) {
    use crate::agent::component::{Agent, MovementState};
    use crate::agent::{goal::GoalTracker, state::{AgentStateQueue, Idle}};
    use crate::comp::{damage::DamageReceiver, drop::Drop, exp::Leveled, inventory::PlayerInventory, net::Client};
    use crate::comp::{monster::Monster, player::Player, pos::Position, status::ActiveStatusEffects, visibility::Visibility};
    use crate::comp::{EntityReference, GameEntity, Health, Mana};
    use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
    use crate::game::quest::{QuestJournal, QuestSession};
    use crate::game::recovery::Recovery;
    use bevy::prelude::Entity;
    use silkroad_agent_persistence::{QuestState, StoredQuest};
    use silkroad_data::DataEntry;
    use silkroad_game_base::{Heading, LocalPosition, Race, SpawningState};
    // The films have tests of their own.
    let films = std::mem::take(&mut app.world_mut().resource_mut::<crate::config::GameConfig>().systems.scenes);
    for (quest, ghost_ref, fragment) in [(352, 23476, 23336), (358, 23481, 23345)] {
        let (connection, peer) = skrillax_server::Connection::detached();
        let mut player = Player::for_test("ghosthunter");
        player.character.race = Race::Chinese;
        player.character.state = SpawningState::Finished;
        (player.user.id, player.character.id) = (900_000 + quest as i32, 900_000 + quest);
        let town = LocalPosition(25000.into(), cgmath::Vector3::new(1000., 0., 1000.)).to_global();
        let me = GameEntity { unique_id: 900_000 + quest, ref_id: 1907 };
        let hunter = app.world_mut().spawn((
            (Client(connection), player, me, Position::new(town, Heading(0.)), Health::new(1_000_000), Mana::with_max(100)),
            (Leveled::new(100, 100), PlayerInventory::for_test(45), Visibility::with_radius(500.)),
            (GoalTracker::default(), AgentStateQueue::default(), Agent::default(), MovementState::default_player(), Idle),
            (ActiveStatusEffects::default(), DamageReceiver::default()),
            (QuestSession::default(), QuestJournal::for_test(StoredQuest::new(quest, QuestState::Hunting))),
        )).id();
        app.world_mut().write_message(crate::game::instance::EnterTrial { player: hunter, quest });
        app.update();
        let mut entity = app.world_mut().entity_mut(hunter);
        let place = entity.get::<Recovery>().and_then(Recovery::destination).expect("the way in is open");
        entity.insert(place).remove::<Recovery>();
        entity.get_mut::<Player>().unwrap().character.state = SpawningState::Finished;
        entity.get_mut::<ActiveStatusEffects>().unwrap().frenzy_until = Some(Duration::from_secs(90_000));
        for _ in 0..20 {
            app.update();
            std::thread::sleep(Duration::from_millis(10));
        }
        let world = app.world_mut();
        let ghost = world.query_filtered::<(Entity, &GameEntity, &Position), With<Monster>>().iter(world)
            .find(|(_, body, at)| body.ref_id == ghost_ref && at.copy_number() == place.copy_number())
            .map(|(entity, body, at)| (EntityReference(entity, *body), *at));
        let (ghost, grave) = ghost.expect("the ghost has come");
        // Who arrives cannot fight for the first five seconds, see game/arrival.rs.
        world.entity_mut(hunter).remove::<crate::game::arrival::Untouchable>();
        while peer.sent().is_some() {}
        let skill = crate::world::WorldData::skills().find_id(7128).unwrap();
        world.write_message(DamageReceiveEvent {
            primary: ghost, source: EntityReference(hunter, me), target: ghost,
            attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance: 77, prepared: false },
            hits: vec![DamageHitInstance {
                amount: u32::MAX, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
            }],
            threat_pct: 100,
        });
        for _ in 0..3 {
            app.update();
        }
        let world = app.world_mut();
        let drops: Vec<_> = world.query::<(Entity, &Drop, &Position)>().iter(world)
            .filter(|(_, _, at)| at.copy_number() == place.copy_number())
            .map(|(entity, drop, at)| (entity, drop.quest_id, drop.item.reference.ref_id(), drop.owner.map(|owner| owner.0), *at))
            .collect();
        let [(item, of, reference, owner, at)] = drops[..] else { panic!("{quest}: {} drops", drops.len()) };
        assert_eq!((of, reference, owner), (Some(quest), fragment, Some(hunter)));
        assert!(at.distance_to(&grave) <= 9. && (at.position().0.y - grave.position().0.y).abs() < 1., "it lies where the ghost fell");
        assert!(world.get::<Visibility>(hunter).unwrap().entities_in_radius.iter().any(|seen| seen.0 == item));
        let sent: Vec<_> = std::iter::from_fn(|| peer.sent()).map(|packet| packet.opcode()).collect();
        assert!(sent.contains(&0x3019), "{sent:x?}");
        world.despawn(hunter);
    }
    app.world_mut().resource_mut::<crate::config::GameConfig>().systems.scenes = films;
}

/// ShinMoo in 308 and WalYoung in 310 on the map of the client, from their first appearance on.
/// Follows the messages like the client: the spawn says where somebody stands, B021 where they go.
fn the_client_sees_the_companions_keep_up(app: &mut App) {
    use crate::agent::component::{Agent, MovementState};
    use crate::agent::{goal::GoalTracker, state::{AgentStateQueue, Idle}};
    use crate::comp::{damage::DamageReceiver, exp::Leveled, inventory::PlayerInventory, net::Client, player::Player};
    use crate::comp::{pos::Position, status::ActiveStatusEffects, visibility::Visibility, GameEntity, Health, Mana};
    use crate::game::{instance::{EnterTrial, Escort}, quest::{QuestJournal, QuestSession}, recovery::Recovery};
    use crate::input::PlayerInputEvent;
    use silkroad_agent_persistence::{QuestState, StoredQuest};
    use silkroad_game_base::{Heading, LocalPosition, SpawningState};
    use silkroad_protocol::movement::{MovementTarget, PlayerMovementRequest};
    let films = std::mem::take(&mut app.world_mut().resource_mut::<crate::config::GameConfig>().systems.scenes);
    // The way in, the quest of the way, the companion and where the player goes.
    for (door, quest, model, goal) in [(307, 308, 22657, (-1335., 642.)), (310, 310, 22658, (-1215., -950.))] {
        let (connection, peer) = skrillax_server::Connection::detached();
        let mut player = Player::for_test("companion");
        player.character.state = SpawningState::Finished;
        (player.user.id, player.character.id) = (910_000 + quest as i32, 910_000 + quest);
        let town = LocalPosition(25000.into(), cgmath::Vector3::new(1000., 0., 1000.)).to_global();
        let me = GameEntity { unique_id: 910_000 + quest, ref_id: 1907 };
        let mut journal = QuestJournal::for_test(StoredQuest::new(door, QuestState::Completed));
        journal.note_for_test(StoredQuest::new(quest, QuestState::Hunting));
        let leader = app.world_mut().spawn((
            (Client(connection), player, me, Position::new(town, Heading(0.)), Health::new(1_000_000), Mana::with_max(100)),
            (Leveled::new(100, 100), PlayerInventory::for_test(45), Visibility::with_radius(500.)),
            (GoalTracker::default(), AgentStateQueue::default(), Agent::new(16., 50., 100.), MovementState::default_player(), Idle),
            (ActiveStatusEffects::default(), DamageReceiver::default(), QuestSession::default(), journal),
        )).id();
        app.world_mut().write_message(EnterTrial { player: leader, quest: door });
        app.update();
        let mut entity = app.world_mut().entity_mut(leader);
        let place = entity.get::<Recovery>().and_then(Recovery::destination).expect("the way in is open");
        entity.insert(place).remove::<Recovery>();
        entity.get_mut::<Player>().unwrap().character.state = SpawningState::Finished;
        for _ in 0..10 {
            app.update();
            std::thread::sleep(Duration::from_millis(10));
        }
        let world = app.world_mut();
        let (body, companion, first) = world.query::<(Entity, &GameEntity, &Escort, &Position)>().iter(world)
            .find(|(_, body, escort, _)| body.ref_id == model && escort.owner.0 == leader)
            .map(|(entity, body, _, at)| (entity, body.unique_id, *at)).expect("the companion has come");
        while peer.sent().is_some() {}
        let mut shown = crate::sync::Shown::new(&first);
        let goal = LocalPosition(32771.into(), cgmath::Vector3::new(goal.0, 0., goal.1)).to_global().to_location();
        for _ in 0..80 {
            let here = *app.world().get::<Position>(leader).unwrap();
            let next = app.world().resource::<crate::ext::Navmesh>().next_waypoint(&here, goal.with_y(here.position().0.y), |_| true);
            let next = next.expect("the way is open").with_y(here.position().0.y).to_local();
            let kind = MovementTarget::targetlocation(next.0.id(), next.1.x as i32, next.1.y as i32, next.1.z as i32);
            app.world_mut().write_message(PlayerInputEvent::new(leader, PlayerMovementRequest { kind }));
            for _ in 0..5 {
                app.update();
                shown.hear(&peer, companion, app.world().get(body).expect("still the same body"));
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let world = app.world_mut();
        let [here, there] = [leader, body].map(|who| *world.get::<Position>(who).unwrap());
        println!("{quest}: the player walked {} units, the companion ends {} behind after {} messages, at most {} beside the shown way",
            first.distance_to(&here).sqrt(), there.distance_to(&here).sqrt(), shown.messages, shown.gap);
        assert!(first.distance_to(&here) > 200. * 200., "{quest}: the player walks");
        assert!(there.distance_to(&here) < 60. * 60., "{quest}: the companion keeps up");
        assert!((1..100).contains(&shown.messages), "{quest}: {} messages in eight seconds", shown.messages);
        assert!(shown.gap < 10., "{quest}: {} units beside the shown way", shown.gap);
        world.despawn(leader);
    }
    app.world_mut().resource_mut::<crate::config::GameConfig>().systems.scenes = films;
}
