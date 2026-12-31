//! Each client has to get each buff once. The official client keeps one object
//! for each token (010535D0). A second message for the same token leaves an
//! icon that nothing can remove any more.
use super::*;
use bevy::ecs::system::RunSystemOnce;
use crate::agent::component::Agent;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::{Buffed, FlowerBuff, SpeedDrugBuff, StatPoints};
use crate::comp::{exp::Leveled, Health};
use crate::comp::status::ActiveSkillBuff;
use crate::ext::DbPool;
use crate::game::action::apply_buff;
use crate::game::companions::tests::place;
use crate::game::player_activity::update_player_activity;
use crate::game::status::{build_skill_buff, tests::dummy_skill};
use crate::input::PlayerInputEvent;
use crate::sync::{synchronize_updates, SynchronizationCollector, Update as Sync};
use crate::tasks::TaskCreator;
use silkroad_data::skilldata::{SkillParam, SkillType};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::SpawningState;
use silkroad_protocol::character::FinishLoading;
use silkroad_protocol::world::{BuffAdded, SingleBuffRemoved, TimedItemBuffAdded};
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::Duration;

const BEARER: u32 = 5001;
/// The buff that the bearer has from the start.
const OLD: u32 = 7001;
const NEW: u32 = 7002;

fn field() -> App {
    let mut app = App::new();
    app.init_resource::<PlayerActivity>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<crate::chat::guild_extras::Plates>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<crate::game::party::Parties>()
        .add_systems(Update, (update_player_activity, visibility_update).chain())
        .add_systems(PostUpdate, (player_visibility_update, synchronize_updates).chain())
        .add_systems(Last, clear_visibility);
    app
}

fn body(app: &mut App, uid: u32, x: f32) -> Entity {
    app.world_mut().spawn((
        (GameEntity { ref_id: 1907, unique_id: uid }, place(x), Agent::default()),
        (Visibility::with_radius(500.0), ActiveStatusEffects::default()),
    )).id()
}

fn join(app: &mut App, uid: u32, x: f32) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let entity = body(app, uid, x);
    let mut player = Player::for_test("Somebody");
    player.character.state = SpawningState::Finished;
    app.world_mut().entity_mut(entity).insert((Client(connection), player, Buffed::default()));
    (entity, peer)
}

#[test]
fn a_despawn_between_cast_and_distribution_suppresses_the_old_release() {
    use silkroad_protocol::combat::{ActionType, SkillRelease};
    let mut app = field();
    let (viewer, peer) = join(&mut app, 5002, 1020.);
    let caster = body(&mut app, BEARER, 1000.);
    let target = body(&mut app, 5003, 1030.);
    let reference = |e| crate::comp::EntityReference(e, *app.world().get::<GameEntity>(e).unwrap());
    let (actor, observer, victim) = (reference(caster), reference(viewer), reference(target));
    app.world_mut().get_mut::<Visibility>(caster).unwrap().entities_in_radius.insert(observer);
    let mut view = app.world_mut().get_mut::<Visibility>(viewer).unwrap();
    view.entities_in_radius.insert(actor);
    view.removed_entities.push(victim);
    let queue = |app: &App| {
        let release = SkillRelease::Success { instance: 3, target: 5003, kind: ActionType::None };
        app.world().resource::<SynchronizationCollector>().send_update(Sync::others_update(caster, release));
    };
    queue(&app);
    app.world_mut().run_system_once(player_visibility_update).unwrap();
    assert!(peer.sent().is_some());
    while peer.sent().is_some() {}
    app.world_mut().run_system_once(synchronize_updates).unwrap();
    assert!(peer.sent().is_none());

    // Later reuse of the ID is valid after a fresh spawn.
    app.world_mut().run_system_once(clear_visibility).unwrap();
    app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(victim);
    queue(&app);
    app.world_mut().run_system_once(synchronize_updates).unwrap();
    assert!(peer.sent().unwrap().as_packet::<SkillRelease>().is_some());
}

#[test]
fn skipped_spawn_blocks_updates_until_the_viewer_gets_the_actor() {
    use silkroad_protocol::movement::EntityMovementInterrupt;
    let mut app = field();
    let (viewer, peer) = join(&mut app, 5002, 1020.);
    let mob = body(&mut app, BEARER, 1000.);
    let reference = |e| crate::comp::EntityReference(e, *app.world().get::<GameEntity>(e).unwrap());
    let (actor, observer) = (reference(mob), reference(viewer));
    app.world_mut().get_mut::<Visibility>(mob).unwrap().entities_in_radius.insert(observer);
    let mut view = app.world_mut().get_mut::<Visibility>(viewer).unwrap();
    view.entities_in_radius.insert(actor);
    view.unannounced.insert(actor);
    for known in [false, true] {
        if known {
            app.world_mut().get_mut::<Visibility>(viewer).unwrap().unannounced.remove(&actor);
        }
        let stop = EntityMovementInterrupt { entity_id: BEARER, position: place(1010.).as_protocol() };
        app.world().resource::<SynchronizationCollector>().send_update(Sync::others_update(mob, stop));
        app.world_mut().run_system_once(synchronize_updates).unwrap();
        assert_eq!(peer.sent().is_some(), known);
        assert!(peer.sent().is_none());
    }
}

#[test]
fn a_loading_viewer_gets_one_current_monster_route_and_no_stale_motion() {
    use crate::agent::component::MovementState;
    use crate::agent::state::{MovementTarget, Moving};
    use silkroad_protocol::movement::{EntityMovementInterrupt, MovementDestination, PlayerMovementResponse};
    for (walking, left_view) in [(true, false), (false, false), (true, true)] {
        let mut app = field();
        let mob = body(&mut app, BEARER, 1000.);
        app.world_mut().entity_mut(mob).insert((
            Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) },
            MovementState::default_monster(),
        ));
        let (viewer, peer) = join(&mut app, 5002, 1020.);
        app.world_mut().get_mut::<Player>(viewer).unwrap().character.state = SpawningState::Loading;
        app.update();
        while peer.sent().is_some() {}
        for x in [1010., 1040.] {
            let packet = EntityMovementInterrupt { entity_id: BEARER, position: place(x).as_protocol() };
            app.world().resource::<SynchronizationCollector>().send_update(Sync::others_update(mob, packet));
            app.update();
            assert!(peer.sent().is_none());
        }
        app.world_mut().entity_mut(mob).insert(place(if left_view { 1900. } else { 1085.5 }));
        if walking {
            app.world_mut().entity_mut(mob).insert(Moving::new(MovementTarget::Location(place(1210.).position())));
        }
        app.world_mut().get_mut::<Player>(viewer).unwrap().character.state = SpawningState::Finished;
        app.update();
        let mut updates = 0;
        while let Some(p) = peer.sent() {
            if let Some(step) = p.as_packet::<PlayerMovementResponse>() {
                assert!(walking && matches!(step.destination, MovementDestination::Location { x: 1210, .. }));
                assert_eq!(step.player_id, BEARER);
                updates += 1;
            }
            if let Some(stop) = p.as_packet::<EntityMovementInterrupt>() {
                assert!(!walking);
                assert_eq!(stop.position.pos_x, 1085.5);
                updates += 1;
            }
        }
        assert_eq!(updates, if left_view { 0 } else { 1 });
        app.update();
        assert!(peer.sent().is_none());
    }
}

#[test]
fn entering_view_during_a_directional_run_shows_the_active_leg_across_the_region_edge() {
    use silkroad_game_base::Heading;
    use silkroad_protocol::movement::{MovementDestination, PlayerMovementResponse};

    let mut app = field();
    let (runner, own) = join(&mut app, BEARER, 1830.);
    let (viewer, peer) = join(&mut app, 5002, 2350.);
    let mut run = Moving::new(MovementTarget::Direction(Heading(0.)));
    // The runner has already covered 70 units of a 400-unit leg.
    run.direction_waypoint = Some(place(2160.).position());
    app.world_mut().entity_mut(runner).insert(run);
    app.update();
    assert!(peer.sent().is_none());

    app.world_mut().entity_mut(viewer).insert(place(2290.));
    app.update();
    let mut seen = Vec::new();
    let mut ended = false;
    let mut routes = Vec::new();
    while let Some(packet) = peer.sent() {
        if packet.as_packet::<GroupEntitySpawnEnd>().is_some() {
            ended = true;
        }
        if let Some(route) = packet.as_packet::<PlayerMovementResponse>() {
            assert!(ended, "route arrived before the runner was announced");
            routes.push(*route);
        }
        if let Some(group) = packet.as_packet::<GroupEntitySpawnData>() {
            for entry in &group.content {
                if let GroupSpawnDataContent::Spawn {
                    data: EntityTypeSpawnData::Character { unique_id: BEARER, movement, .. },
                } = entry {
                    seen.push(*movement);
                }
            }
        }
    }
    assert!(matches!(seen.as_slice(), [EntityMovementState::Moving {
        movement_type: MovementType::Running, region: 1, x: 240, y: 0, z: 1000,
    }]), "new observer saw {seen:?}");
    assert_eq!(routes.len(), 1);
    let route = &routes[0];
    assert_eq!(route.player_id, BEARER);
    let start = route.source_position.unwrap();
    assert_eq!((start.region, start.x, start.z), (0, 18300, 10000));
    assert!(matches!(route.destination, MovementDestination::Location { region: 1, x: 240, z: 1000, .. }));
    app.update();
    assert!(peer.sent().is_none(), "route repeated on the next tick");
    assert!(!std::iter::from_fn(|| own.sent()).any(|p| p.as_packet::<PlayerMovementResponse>().is_some()));
}

#[test]
fn a_new_observer_gets_no_extra_route_while_loading_or_during_a_refresh() {
    use silkroad_game_base::Heading;
    use silkroad_protocol::movement::PlayerMovementResponse;

    for case in ["loading", "refresh", "dead", "no waypoint"] {
        let mut app = field();
        let (runner, _own) = join(&mut app, BEARER, 1830.);
        let (viewer, peer) = join(&mut app, 5002, 2350.);
        let mut run = Moving::new(MovementTarget::Direction(Heading(0.)));
        if case != "no waypoint" {
            run.direction_waypoint = Some(place(2160.).position());
        }
        app.world_mut().entity_mut(runner).insert(run);
        app.update();
        match case {
            "loading" => app.world_mut().get_mut::<Player>(viewer).unwrap().character.state = SpawningState::Loading,
            "refresh" => app.world_mut().get_mut::<Moving>(runner).unwrap().set_changed(),
            "dead" => { app.world_mut().entity_mut(runner).insert(Dead); }
            _ => {}
        }
        app.world_mut().entity_mut(viewer).insert(place(2290.));
        app.update();
        let mut announced = false;
        while let Some(packet) = peer.sent() {
            announced |= packet.as_packet::<GroupEntitySpawnEnd>().is_some();
            assert!(packet.as_packet::<PlayerMovementResponse>().is_none(), "{case}");
        }
        assert!(announced, "{case}");
    }
}

#[test]
fn observers_see_normal_attack_timing_on_a_speed_buffed_player() {
    check_observer_speed(None, 88.5);
    check_observer_speed(Some(Duration::from_secs(30)), 177.0);
}

fn check_observer_speed(frenzy_until: Option<Duration>, expected_run: f32) {
    let mut app = field();
    app.add_systems(PostUpdate, crate::game::status::sync_run_speed.before(player_visibility_update));
    let (player, _own) = join(&mut app, BEARER, 1000.0);
    app.world_mut().entity_mut(player).insert((Health::new(100), Agent::new(16.0, 88.5, 177.0)));
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().frenzy_until = frenzy_until;
    let (_, peer) = join(&mut app, 5002, 1010.0);
    app.update();
    let mut speeds = Vec::new();
    while let Some(packet) = peer.sent() {
        if let Some(group) = packet.as_packet::<GroupEntitySpawnData>() {
            for entry in &group.content {
                if let GroupSpawnDataContent::Spawn {
                    data: EntityTypeSpawnData::Character { entity_state: state, .. },
                } = entry {
                    speeds.push((state.walk_speed, state.run_speed, state.berserk_speed));
                }
            }
        }
    }
    assert_eq!(speeds, [(16.0, expected_run, 100.0)]);
}

/// `group` decides which older buff this one replaces.
fn skill_buff(token: u32, group: u32) -> ActiveSkillBuff {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::Duration(60_000)]);
    skill.group = group;
    skill.ref_id = token;
    build_skill_buff(&skill, token, 100, 100)
}

/// As a finished cast does it.
fn cast(app: &mut App, bearer: Entity, token: u32, group: u32) {
    app.world_mut().resource_scope(|world, collector: Mut<SynchronizationCollector>| {
        let mut status = world.get_mut::<ActiveStatusEffects>(bearer).unwrap();
        apply_buff(bearer, BEARER, &mut status, skill_buff(token, group), &collector);
    });
}

fn tell_start(app: &mut App, bearer: Entity, token: u32) {
    let packet = TimedItemBuffAdded { entity: BEARER, skill_id: 9, token, timer_mode: 0, remaining_ms: 9_000 };
    app.world().resource::<SynchronizationCollector>().send_update(Sync::update_all(bearer, packet));
}

fn end(app: &mut App, bearer: Entity, token: u32) {
    app.world_mut().get_mut::<ActiveStatusEffects>(bearer).unwrap().buffs.retain(|buff| buff.token != token);
    app.world().resource::<SynchronizationCollector>()
        .send_update(Sync::update_all(bearer, SingleBuffRemoved { count: 1, token }));
}

/// The tokens of a spawn message, a start and an end of a buff, in their order.
#[derive(Debug, PartialEq)]
enum Seen {
    Spawn(Vec<u32>),
    Start(u32),
    End(u32),
}

fn seen(peer: &DetachedPeer) -> Vec<Seen> {
    let mut all = Vec::new();
    while let Some(packet) = peer.sent() {
        if let Some(group) = packet.as_packet::<GroupEntitySpawnData>() {
            for entry in &group.content {
                if let GroupSpawnDataContent::Spawn {
                    data: EntityTypeSpawnData::Character { entity_state, .. } | EntityTypeSpawnData::Monster { entity_state, .. },
                } = entry {
                    all.push(Seen::Spawn(entity_state.active_buffs.iter().map(|buff| buff.token).collect()));
                }
            }
        } else if let Some(start) = packet.as_packet::<BuffAdded>() {
            all.push(Seen::Start(start.token));
        } else if let Some(end) = packet.as_packet::<SingleBuffRemoved>() {
            all.push(Seen::End(end.token));
        }
    }
    all
}

/// The icons that the client shows after these messages.
fn icons(messages: &[Seen]) -> Vec<u32> {
    let mut known = Vec::new();
    for message in messages {
        let tokens = match message {
            Seen::Spawn(tokens) => tokens.clone(),
            Seen::Start(token) => vec![*token],
            Seen::End(token) => {
                known.retain(|old| old != token);
                continue;
            },
        };
        for token in tokens {
            assert!(!known.contains(&token), "the buff {token} comes twice: {messages:?}");
            known.push(token);
        }
    }
    known
}

/// A viewer walks into sight in the very frame of the change, and out of it in
/// the frame of another one.
fn walk_into(monster: bool, change: fn(&mut App, Entity), expected: &[u32]) {
    let mut app = field();
    // Monsters are only watched where players are.
    let (bearer, _own) = if monster {
        let bearer = body(&mut app, BEARER, 1000.0);
        let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        app.world_mut().entity_mut(bearer).insert(monster);
        (bearer, None)
    } else {
        let (bearer, own) = join(&mut app, BEARER, 1000.0);
        (bearer, Some(own))
    };
    app.world_mut().get_mut::<ActiveStatusEffects>(bearer).unwrap().buffs.push(skill_buff(OLD, 1));
    let (viewer, peer) = join(&mut app, 5002, 1900.0);
    app.update();
    assert_eq!(seen(&peer), []);
    *app.world_mut().get_mut::<Position>(viewer).unwrap() = place(1010.0);
    change(&mut app, bearer);
    app.update();
    let messages = seen(&peer);
    assert!(matches!(messages[0], Seen::Spawn(_)), "{messages:?}");
    assert_eq!(icons(&messages), expected);
    // Later changes arrive as before.
    cast(&mut app, bearer, 7008, 8);
    app.update();
    assert_eq!(seen(&peer), [Seen::Start(7008)]);
    *app.world_mut().get_mut::<Position>(viewer).unwrap() = place(1900.0);
    cast(&mut app, bearer, 7009, 9);
    app.update();
    assert_eq!(seen(&peer), []);
}

fn starts(app: &mut App, bearer: Entity) {
    cast(app, bearer, NEW, 5);
}

#[test]
fn a_buff_that_starts_on_a_player_reaches_an_arriving_viewer_once() {
    walk_into(false, starts, &[OLD, NEW]);
}

#[test]
fn a_buff_that_starts_on_a_monster_reaches_an_arriving_viewer_once() {
    walk_into(true, starts, &[OLD, NEW]);
}

#[test]
fn a_buff_that_replaces_another_reaches_an_arriving_viewer_once() {
    for monster in [false, true] {
        walk_into(monster, |app, bearer| cast(app, bearer, NEW, 1), &[NEW]);
    }
}

/// These two were right before. An end for an unknown token does nothing (00DCEB80).
#[test]
fn a_buff_that_ends_leaves_no_icon_for_an_arriving_viewer() {
    for monster in [false, true] {
        walk_into(monster, |app, bearer| end(app, bearer, OLD), &[]);
        walk_into(monster, |app, bearer| { cast(app, bearer, NEW, 5); end(app, bearer, NEW); }, &[OLD]);
    }
}

#[test]
fn a_flower_reaches_an_arriving_viewer_once() {
    walk_into(false, |app, bearer| {
        app.world_mut().get_mut::<Buffed>(bearer).unwrap().flower_buff =
            Some(FlowerBuff { token: NEW, skill_id: 9, expires_at: Duration::from_secs(99) });
        tell_start(app, bearer, NEW);
    }, &[OLD, NEW]);
}

#[test]
fn a_speed_scroll_reaches_an_arriving_viewer_once() {
    walk_into(false, |app, bearer| {
        app.world_mut().get_mut::<Buffed>(bearer).unwrap().speed_drug = Some(SpeedDrugBuff {
            skill_id: 9, token: NEW, bonus_percent: 10, duration_ms: 9_000, expires_at: Duration::from_secs(99),
            expires_at_unix_ms: i64::MAX, base_run_speed: 50.0,
        });
        tell_start(app, bearer, NEW);
    }, &[OLD, NEW]);
}

/// The song Mana Cycle has the role byte, both in the spawn list and in B0BD.
fn song() -> &'static silkroad_data::skilldata::RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::ConsumeMana { duration: 5_000, amount: 0 },
        SkillParam::AOE { origin: 2, area_type: 1, area_size: 700, unknown_type: 8, val1: 0, val2: 5 },
    ]);
    (skill.ref_id, skill.group, skill.buff_interference) = (9746, 9746, 0x4200_001d);
    Box::leak(Box::new(skill))
}

fn play(app: &mut App, bearer: Entity, token: u32) {
    app.world_mut().resource_scope(|world, collector: Mut<SynchronizationCollector>| {
        let mut status = world.get_mut::<ActiveStatusEffects>(bearer).unwrap();
        crate::game::toggles::start(bearer, BEARER, song(), &mut status, token, (100, 100), &collector);
    });
}

#[test]
fn an_endless_buff_reaches_an_arriving_viewer_once() {
    walk_into(false, |app, bearer| play(app, bearer, NEW), &[OLD, NEW]);
}

/// The member gets the song in the frame in which a stranger comes into sight.
#[test]
fn a_song_of_somebody_else_reaches_an_arriving_viewer_once() {
    walk_into(false, |app, member| {
        let (bard, _peer) = join(app, 5003, 1005.0);
        play(app, bard, 7100);
        app.insert_resource(crate::game::party::Parties::for_test(&[bard, member], 0))
            .init_resource::<Time>()
            .insert_resource(crate::ext::ActionIdCounter::default())
            .insert_resource(crate::ext::Navmesh::flat_for_test(place(1000.0).position().region()));
        app.world_mut().entity_mut(bard).insert(Health::new(100));
        app.world_mut().entity_mut(member).insert(Health::new(100));
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(2));
        app.world_mut().run_system_once(crate::game::toggles::run).unwrap();
        // The bard is not part of what the viewer counts.
        app.world_mut().despawn(bard);
        // A fresh counter gives this token.
        let status = app.world().get::<ActiveStatusEffects>(member).unwrap();
        let shared = status.buffs.last().unwrap();
        assert_eq!((shared.origin.source, shared.token), (Some(7100), 1));
    }, &[OLD, 1]);
}

/// Somebody whose world is loading, with everything that `load_finished` asks for.
fn loading() -> (App, Entity, DetachedPeer) {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let pool = {
        let _guard = runtime.enter();
        // Nothing listens there. The test must not reach a database.
        sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1))
    };
    let mut app = field();
    app.init_resource::<crate::config::GameConfig>()
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<crate::game::item_chest::PendingItemChest>()
        .init_resource::<crate::persistence::ProgressionWrites>()
        .insert_resource(crate::game::daylight::DaylightCycle::now())
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<PlayerInputEvent<FinishLoading>>()
        .add_systems(PostUpdate, crate::game::join::load_finished.before(player_visibility_update));
    let (player, peer) = join(&mut app, BEARER, 1000.0);
    app.world_mut().entity_mut(player).insert((
        (Leveled::new(1, 1), Health::new(100), PlayerInventory::for_test(45)),
        (StatPoints::new(silkroad_game_base::Stats::default(), 0), MasteryKnowledge::new(&[])),
    ));
    app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Loading;
    (app, player, peer)
}

/// The special resurrection asks for HP and MP when it ends, so signing out must not end it.
#[test]
fn a_buff_with_a_price_at_its_end_comes_back_after_signing_out() {
    use crate::event::ClientDisconnectedEvent;
    use crate::game::revival::{keep, Kept};
    let (mut app, player, peer) = loading();
    app.init_resource::<Kept>()
        .insert_resource(crate::ext::ActionIdCounter::default())
        .add_message::<ClientDisconnectedEvent>()
        .add_systems(Last, keep);
    let mut priced = skill_buff(7006, 6);
    priced.mods.end_loss_pct = (40, 40);
    let mut status = app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap();
    status.buffs.extend([priced, skill_buff(7007, 7)]);
    app.world_mut().write_message(ClientDisconnectedEvent(player));
    app.update();
    // The same character signs in again 20 seconds later, with a new body.
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.clear();
    app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_secs(20));
    seen(&peer);
    app.world_mut().write_message(PlayerInputEvent::new(player, FinishLoading));
    app.update();
    let status = app.world().get::<ActiveStatusEffects>(player).unwrap();
    let [back] = &status.buffs[..] else { panic!("only the buff with a price returns: {:?}", status.buffs) };
    assert_eq!((back.skill_id, back.mods.end_loss_pct, back.remaining_ms), (7006, (40, 40), 40_000));
    assert_eq!(seen(&peer), [Seen::Start(back.token)]);
}

/// `load_finished` lists every own buff, also one that began while the world was
/// loading or in this very frame.
#[test]
fn a_loading_player_hears_of_each_own_buff_once() {
    let (mut app, player, peer) = loading();
    cast(&mut app, player, 7002, 5);
    app.update();
    assert_eq!(seen(&peer), []);
    cast(&mut app, player, 7003, 6);
    play(&mut app, player, 7005);
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().last_sent_bad_status_mask = 8;
    app.world_mut().write_message(PlayerInputEvent::new(player, FinishLoading));
    app.update();
    assert_eq!(seen(&peer), [Seen::Start(7002), Seen::Start(7003), Seen::Start(7005)]);
    let sent = app.world().get::<ActiveStatusEffects>(player).unwrap().last_sent_bad_status_mask;
    assert_eq!(sent, 0, "the states follow with the next tick");
    cast(&mut app, player, 7004, 7);
    app.update();
    assert_eq!(seen(&peer), [Seen::Start(7004)]);
}

/// The spawn has no field for them, so they follow it.
#[test]
fn an_arriving_viewer_sees_the_states_of_players_and_monsters() {
    use silkroad_protocol::world::{EntityBarUpdates, EntityBarsUpdate};
    for (monster, afflicted) in [(false, true), (true, true), (false, false)] {
        let mut app = field();
        let (bearer, _own) = if monster {
            let bearer = body(&mut app, BEARER, 1000.0);
            let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
            app.world_mut().entity_mut(bearer).insert(monster);
            (bearer, None)
        } else {
            let (bearer, own) = join(&mut app, BEARER, 1000.0);
            (bearer, Some(own))
        };
        let slow = dummy_skill(SkillType::Action, vec![SkillParam::DullDebuff { duration: 9_000, chance: 100, level: 7 }]);
        if afflicted {
            let states = crate::game::status::extract_skill_debuffs(&slow);
            crate::game::status::roll_states(states, &slow, 0, &mut app.world_mut().get_mut::<ActiveStatusEffects>(bearer).unwrap());
        }
        let (viewer, peer) = join(&mut app, 5002, 1900.0);
        app.update();
        while peer.sent().is_some() {}
        *app.world_mut().get_mut::<Position>(viewer).unwrap() = place(1010.0);
        app.update();
        let (mut spawned, mut states) = (false, Vec::new());
        while let Some(packet) = peer.sent() {
            spawned |= packet.as_packet::<GroupEntitySpawnData>().is_some();
            if let Some(EntityBarsUpdate { unique_id, updates: EntityBarUpdates::Status { effects, .. }, .. }) = packet.as_packet() {
                assert!(spawned, "a state for a body that the client does not know yet");
                states.push((*unique_id, *effects));
            }
        }
        let expected = app.world().get::<ActiveStatusEffects>(bearer).unwrap().bad_status.bitmask_u32();
        assert_eq!(expected != 0, afflicted);
        assert_eq!(states, if afflicted { vec![(BEARER, expected)] } else { vec![] });
    }
}

/// A viewer who arrives while a player looks like a monster sees the monster,
/// and one who arrives after the end sees the player.
#[test]
fn an_arriving_viewer_sees_the_look_as_long_as_its_buff_runs() {
    let looks = |peer: &DetachedPeer| std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.as_packet::<GroupEntitySpawnData>().cloned())
        .flat_map(|group| group.content)
        .filter_map(|entry| match entry {
            GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Character { look, name, .. } } => Some((look.map(|look| look.model), name)),
            _ => None,
        }).collect::<Vec<_>>();
    let mut app = field();
    let (bearer, _own) = join(&mut app, BEARER, 1000.0);
    app.world_mut().get_mut::<ActiveStatusEffects>(bearer).unwrap().buffs.push(skill_buff(OLD, 1));
    app.world_mut().entity_mut(bearer).insert(crate::game::disguise::Disguise::for_test(OLD, 1933));
    let (_viewer, peer) = join(&mut app, 5002, 1010.0);
    app.update();
    assert_eq!(looks(&peer), [(Some(1933), "Somebody".to_string())]);
    end(&mut app, bearer, OLD);
    let (_late, peer) = join(&mut app, 5003, 1010.0);
    app.update();
    assert!(looks(&peer).contains(&(None, "Somebody".to_string())));
    assert!(looks(&peer).iter().all(|(look, _)| look.is_none()));
}

/// A gate keeps the buff and its points. Signing out ends it, as every buff without a price.
#[test]
fn flat_buffs_pass_a_loading_screen_and_end_with_the_session() {
    use crate::event::ClientDisconnectedEvent;
    use crate::game::combat_stats::build_character_stats_message;
    use crate::game::revival::{keep, Kept};
    let (mut app, player, peer) = loading();
    app.init_resource::<Kept>()
        .insert_resource(crate::ext::ActionIdCounter::default())
        .add_message::<ClientDisconnectedEvent>()
        .add_systems(Last, keep);
    let window = |app: &App| {
        let points = StatPoints::new(silkroad_game_base::Stats::default(), 0);
        let stats = build_character_stats_message(1, &points, None, None, app.world().get::<ActiveStatusEffects>(player));
        [stats.phys_attack_max, stats.phys_defense.into(), stats.hit_rate.into(), stats.parry_rate.into(), stats.max_hp]
    };
    let plain = window(&app);
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::Duration(60_000),
        SkillParam::IncreaseAttackPower { physical: 40, magical: 0 },
        SkillParam::IncreaseDefense { phys: 30, mag: 0, unknown: 0 },
        SkillParam::IncreaseHitRate { attack_rate: 5, hit_rate: 5 },
        SkillParam::IncreaseEvasion { evasion: 6, parry: 6 },
        SkillParam::IncreaseHP { absolute: 70, percent: 0 },
    ]);
    (skill.ref_id, skill.group) = (7008, 8);
    let buff = build_skill_buff(&skill, 7008, 100, 100);
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(buff);
    let buffed = window(&app);
    assert_eq!(std::array::from_fn(|i| buffed[i] - plain[i]), [40, 30, 5, 6, 70]);
    app.world_mut().write_message(PlayerInputEvent::new(player, FinishLoading));
    app.update();
    assert_eq!(seen(&peer), [Seen::Start(7008)]);
    assert_eq!(window(&app), buffed);
    app.world_mut().write_message(ClientDisconnectedEvent(player));
    app.update();
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.clear();
    app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Loading;
    app.world_mut().write_message(PlayerInputEvent::new(player, FinishLoading));
    app.update();
    assert_eq!((seen(&peer), window(&app)), (vec![], plain));
}

/// The client looks for the scorner at once and closes if it knows nobody with
/// that number (00DCDCA9). So the victim hears of Scorn once the rogue is in sight.
#[test]
fn scorn_waits_until_its_victim_sees_the_rogue() {
    const ROGUE: u32 = 5002;
    let scorn = |app: &mut App, bearer: Entity, token: u32| {
        let packet = BuffAdded {
            entity: BEARER, skill_id: 7921, token, own: false, longer_ms: 0, scorned_by: ROGUE, remaining_ms: Some(3_000),
        };
        app.world().resource::<SynchronizationCollector>().send_update(Sync::update_all(bearer, packet));
    };
    let mut app = field();
    let (victim, peer) = join(&mut app, BEARER, 1000.0);
    // The rogue must have a real spawn, not just a position in the server grid.
    let (rogue, _rogue_peer) = join(&mut app, ROGUE, 5000.0);
    let friend = join(&mut app, 5003, 1010.0).1;
    app.update();
    [&peer, &friend].map(seen);
    scorn(&mut app, victim, OLD);
    app.update();
    assert_eq!((seen(&peer), seen(&friend)), (vec![], vec![Seen::Start(OLD)]));
    // Over before the rogue came: the client never hears of it.
    app.world().resource::<SynchronizationCollector>()
        .send_update(Sync::update_all(victim, SingleBuffRemoved { count: 1, token: OLD }));
    app.update();
    assert_eq!(seen(&peer), []);
    scorn(&mut app, victim, NEW);
    app.update();
    assert_eq!(seen(&peer), []);
    *app.world_mut().get_mut::<crate::comp::pos::Position>(rogue).unwrap() = place(1020.0);
    app.update();
    app.update();
    let news = seen(&peer);
    assert_eq!(news.iter().filter(|news| **news == Seen::Start(NEW)).count(), 1, "{news:?}");
    assert!(!news.contains(&Seen::Start(OLD)));
    scorn(&mut app, victim, NEW + 1);
    app.update();
    assert_eq!(seen(&peer), [Seen::Start(NEW + 1)]);
}

/// The new world is empty while the list of the own buffs is written, so Scorn stays out of it.
#[test]
fn the_list_after_loading_leaves_scorn_out() {
    let (mut app, player, peer) = loading();
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::Duration(3_000)]);
    for (ref_id, group, token) in [(7921, 8, OLD), (7929, 9, NEW)] {
        (skill.ref_id, skill.group) = (ref_id, group);
        let mut buff = build_skill_buff(&skill, token, 100, 100);
        buff.origin.caster = 5002;
        buff.lengthen(2_000);
        app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(buff);
    }
    app.world_mut().write_message(PlayerInputEvent::new(player, FinishLoading));
    app.update();
    let told: Vec<_> = std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.as_packet::<BuffAdded>().map(|buff| (buff.skill_id, buff.longer_ms, buff.remaining_ms)))
        .collect();
    assert_eq!(told, [(7929, 2_000, Some(5_000))]);
}
