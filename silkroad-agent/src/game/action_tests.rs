use super::*;
use crate::agent::component::{Agent, AgentGoalReachedEvent, MovementState};
use crate::agent::goal::apply_goal;
use crate::agent::state::{run_transitions, Idle, Moving, StateTransitionEvent};
use crate::comp::inventory::PlayerInventory;
use crate::comp::skill::SkillBook;
use crate::config::GameConfig;
use silkroad_data::skilldata::TargetOption;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::TypeId;
use silkroad_game_base::{GlobalPosition, Heading, Item, ItemTypeData, MainInventorySlot};
use skrillax_server::Connection;
use std::sync::Arc;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn world(runtime: &Arc<tokio::runtime::Runtime>) -> App {
    let _guard = runtime.enter();
    // Nothing listens there. The test must not reach a database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<GameConfig>()
        .init_resource::<crate::game::companions::Companions>()
        .init_resource::<crate::ext::EntityIdPool>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<EntityLookup>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<super::super::revival::Offers>()
        .init_resource::<super::super::exchange::Exchanges>()
        .init_resource::<super::super::party::Parties>()
        .init_resource::<super::super::pulses::Pulses>()
        .init_resource::<crate::chat::guild::Directory>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<crate::game::stealth::MarkAround>()
        .add_message::<PlayerInputEvent<PerformAction>>()
        .add_systems(Update, (handle_action, apply_goal, run_transitions).chain());
    #[cfg(feature = "riding-horses")]
    app.init_resource::<super::super::mounts::Rides>();
    app
}

fn step(app: &mut App) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(10));
    app.update();
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_debuffs_out_of_range_walk_closer_and_pay_only_on_arrival() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        "169841",
    )
    .unwrap();
    WorldData::load_data_from(&media).unwrap();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let gear = |kind: fn(TypeId) -> bool| {
        let mut rows: Vec<_> = WorldData::items().iter().filter(|item| kind(item.common.type_id)).collect();
        rows.sort_by_key(|item| (item.common.type_id.3, item.common.ref_id));
        rows.dedup_by_key(|item| item.common.type_id.3);
        rows
    };
    let weapons = gear(|id| matches!(id, TypeId(3, 1, 6, _)));
    let shields = gear(|id| matches!(id, TypeId(3, 1, 4, _)));
    let hands = |skill: &RefSkillData| {
        weapons.iter().flat_map(|weapon| shields.iter().map(move |shield| [*weapon, *shield])).find_map(|items| {
            let mut bag = PlayerInventory::for_test(20);
            for (slot, reference) in [6, 7].into_iter().zip(items) {
                bag.set_item(MainInventorySlot::from_raw(slot).unwrap(), Item {
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3],
                    reference,
                    variance: None,
                    type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
                }).unwrap();
            }
            super::super::attack::check_hands(skill, &bag).is_ok().then_some(bag)
        })
    };
    let (mut tested, mut instant) = (0, 0);
    for skill in WorldData::skills().iter().filter(|skill| {
        skill.mastery.is_some()
            && skill.requires_target
            && is_buff_or_imbue_skill(skill)
            && skill.target.intersects(TargetOption::ENEMY_MONSTER)
            && !crate::agent::chain::is_follow_up(skill.ref_id)
            && !matches!(skill.type_, silkroad_data::skilldata::SkillType::Passive)
    }) {
        let Some(bag) = hands(skill) else { continue };
        let mut app = world(&runtime);
        app.add_systems(PostUpdate, crate::sync::synchronize_updates);
        let (connection, peer) = Connection::detached();
        let id = |unique_id| GameEntity { unique_id, ref_id: 1907 };
        let caster = app.world_mut().spawn((
            (Client(connection), Player::for_test("caster"), id(1), at(0.), GoalTracker::default()),
            (AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default(), MovementState::default_player(),
                Visibility::with_radius(500.)),
            (Health::new(1_000_000), Mana::with_max(1_000_000), SkillBook::new(&[(skill.group, skill.level)]), bag, Idle),
        )).id();
        let mob = app.world_mut().spawn((
            id(2), at(3_000.), Health::new(100), ActiveStatusEffects::default(),
            Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) },
        )).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(2, mob);
        let paid = |app: &App| {
            let actor = app.world().entity(caster);
            let timers = &actor.get::<Player>().unwrap().timers;
            (1_000_000 - actor.get::<Mana>().unwrap().current_mana, timers.blocked(skill.group, app.world().resource::<Time>().elapsed()))
        };
        app.world_mut().write_message(PlayerInputEvent::new(caster, PerformAction::Do(DoActionType::UseSkill {
            ref_id: skill.ref_id,
            target: ActionTarget::Entity(2),
        })));
        step(&mut app);
        assert!(app.world().entity(caster).contains::<Moving>(), "{} does not approach", skill.id);
        assert_eq!(paid(&app), (0, false), "{} paid too early", skill.id);
        assert!(app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().next().is_none());

        app.world_mut().entity_mut(caster).insert(at(2_995.));
        step(&mut app);
        step(&mut app);
        assert_eq!(paid(&app).0, skill.consumed_mp, "{} was not cast on arrival", skill.id);
        let threats = |app: &mut App| app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count();
        let delay = skill.timings.preparation_time + skill.timings.cast_time;
        if delay > 0 {
            assert_eq!((threats(&mut app), talk(&peer)), (0, vec!["B070"]), "{} before the release", skill.id);
            wait(&mut app, delay);
            assert_eq!(talk(&peer), ["B071 1", "B074"], "{}", skill.id);
        } else {
            instant += 1;
            assert_eq!(talk(&peer), ["B070", "B074"], "{}", skill.id);
        }
        assert_eq!(threats(&mut app), 1, "{}", skill.id);
        assert!(!app.world().get::<GoalTracker>(caster).unwrap().has_goal());
        step(&mut app);
        assert_eq!(paid(&app).0, skill.consumed_mp, "{} was cast twice", skill.id);
        tested += 1;
    }
    assert!(tested > 100, "only {tested} debuffs were cast");
    println!("{tested} debuffs, {instant} without a wind-up");
}

fn wait(app: &mut App, ms: u32) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms.into()));
    app.update();
}

/// Cast, release and end as this client gets them. Each packet has to pass the
/// registry of the server. 1 is a release and 2 an interruption.
fn talk(peer: &skrillax_server::DetachedPeer) -> Vec<&'static str> {
    use silkroad_protocol::world::TimedItemBuffAdded;
    let registry = crate::net::agent_packet_registry();
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
        let line = if packet.as_packet::<PerformActionUpdate>().is_some() {
            Some("B070")
        } else if let Some(release) = packet.as_packet::<SkillRelease>() {
            Some(if matches!(release, SkillRelease::Success { .. }) { "B071 1" } else { "B071 2" })
        } else if let Some(PerformActionResponse::Stop(_)) = packet.as_packet::<PerformActionResponse>() {
            Some("B074")
        } else {
            packet.as_packet::<TimedItemBuffAdded>().map(|_| "B0BD")
        };
        registry.encode(packet, &Default::default()).unwrap();
        line
    }).collect()
}

/// 8997, the fear of the wizard, kept its caster in the pose of the wind-up.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_curses_on_a_player_land_at_the_release_or_not_at_all() {
    use crate::agent::state::MovementTarget;
    use crate::game::free_pvp::FreePvp;
    use silkroad_game_base::BadStatusType;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let fear = WorldData::skills().find_id(8997).unwrap();
    // It lowers the parry rate, needs no luck and has no wind-up.
    let instant = WorldData::skills().find_id(157).unwrap();
    assert!(is_timed_curse(instant) && instant.timings.preparation_time + instant.timings.cast_time == 0);
    let cases = ["none", "stun", "caster dead", "walking", "stop", "caster travels", "target dead", "target gone",
        "target far", "target peaceful", "target travels", "target hides", "both in town"];
    let mut landings = 0;
    // The fear has a chance of its own, so it is tried more than once.
    for (skill, case) in cases.map(|case| (fear, case)).into_iter().chain([(fear, "none"); 30]).chain([(instant, "none")]) {
        let mut app = world(&runtime);
        app.world_mut().resource_mut::<GameConfig>().systems.free_pvp = true;
        app.add_systems(PostUpdate, crate::sync::synchronize_updates);
        let bag = WorldData::items().iter().filter(|item| matches!(item.common.type_id, TypeId(3, 1, 6, _))).find_map(|weapon| {
            let mut bag = PlayerInventory::for_test(20);
            bag.set_item(MainInventorySlot::from_raw(6).unwrap(), Item {
                magic: [0; 11], advanced: 0, sockets: [-1; 3], reference: weapon, variance: None,
                type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
            }).unwrap();
            super::super::attack::check_hands(skill, &bag).is_ok().then_some(bag)
        }).unwrap();
        let mut bag = Some(bag);
        let [(caster, own), (victim, theirs)] = [1u32, 2].map(|uid| {
            let (connection, peer) = Connection::detached();
            let mut player = Player::for_test("player");
            player.character.state = silkroad_game_base::SpawningState::Finished;
            let entity = app.world_mut().spawn((
                (Client(connection), player, GameEntity { unique_id: uid, ref_id: 1907 }, at(uid as f32), GoalTracker::default()),
                (AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default(), MovementState::default_player()),
                (Health::new(1_000), Mana::with_max(100_000), SkillBook::new(&[(skill.group, skill.level)]), Idle),
                (FreePvp::in_team(uid as u8), Visibility::with_radius(500.)),
                bag.take().unwrap_or_else(|| PlayerInventory::for_test(20)),
            )).id();
            app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
            (entity, peer)
        });
        for (viewer, other, uid) in [(caster, victim, 2), (victim, caster, 1)] {
            app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius
                .insert(EntityReference(other, GameEntity { unique_id: uid, ref_id: 1907 }));
        }
        let act = |app: &mut App, action| app.world_mut().write_message(PlayerInputEvent::new(caster, action));
        act(&mut app, PerformAction::Do(DoActionType::UseSkill { ref_id: skill.ref_id, target: ActionTarget::Entity(2) }));
        step(&mut app);
        let landed = |app: &mut App| {
            let threats = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count();
            let cursed = app.world().get::<ActiveStatusEffects>(victim).is_some_and(|status| !status.buffs.is_empty()
                || status.bad_status.has(BadStatusType::Fear));
            (threats, cursed)
        };
        if skill.ref_id == instant.ref_id {
            assert_eq!((talk(&own), talk(&theirs), landed(&mut app)),
                (vec!["B070", "B0BD", "B074"], vec!["B070", "B0BD"], (1, true)));
            wait(&mut app, 1_000);
            assert_eq!((talk(&own), landed(&mut app).0), (vec![], 0));
            continue;
        }
        assert_eq!((talk(&own), talk(&theirs), landed(&mut app)), (vec!["B070"], vec!["B070"], (0, false)), "{}", skill.id);
        let delay = skill.timings.preparation_time + skill.timings.cast_time;
        wait(&mut app, delay - 20);
        assert_eq!((talk(&own), landed(&mut app)), (vec![], (0, false)), "{} too early", skill.id);
        let world = app.world_mut();
        match case {
            "stun" => { world.get_mut::<ActiveStatusEffects>(caster).unwrap().bad_status.apply(BadStatusType::Stun, 5_000, 0, 1, 9); },
            "caster dead" => world.get_mut::<Health>(caster).unwrap().reduce(1_000),
            "walking" => { world.entity_mut(caster).insert(Moving::new(MovementTarget::Direction(Heading(90.)))); },
            "stop" => { act(&mut app, PerformAction::Stop); step(&mut app); },
            "caster travels" => { world.entity_mut(caster).insert(crate::game::recovery::Recovery::for_test()); },
            "target dead" => world.get_mut::<Health>(victim).unwrap().reduce(1_000),
            "target gone" => { world.despawn(victim); },
            "target far" => { world.entity_mut(victim).insert(at(900.)); },
            // Jangan, from data/town-regions-1696.tsv.
            "both in town" => for one in [caster, victim] {
                let place = silkroad_game_base::LocalPosition(silkroad_definitions::Region::new(25000), cgmath::Vector3::new(500., 0., 500.));
                world.entity_mut(one).insert(Position::new(place.to_global(), Heading(0.)));
            },
            "target peaceful" => { world.entity_mut(victim).insert(FreePvp::default()); },
            "target hides" => {
                world.entity_mut(victim).insert(crate::comp::visibility::Invisible::default());
                world.get_mut::<Visibility>(caster).unwrap().entities_in_radius.clear();
            },
            "target travels" => { world.entity_mut(victim).insert(crate::game::recovery::Recovery::for_test()); },
            _ => {},
        }
        wait(&mut app, 20);
        let (threats, cursed) = landed(&mut app);
        // Somebody who travels hears nothing until the new place is loaded.
        let lines = talk(&own);
        if case == "none" {
            landings += u32::from(cursed);
            assert_eq!((threats, lines, talk(&theirs)), (1, vec!["B071 1", "B074"], vec!["B071 1"]));
        } else {
            assert_eq!((threats, cursed), (0, false), "{} {case}", skill.id);
            assert_eq!(lines, if case == "caster travels" { vec![] } else { vec!["B071 2", "B074"] }, "{} {case}", skill.id);
        }
        // Nothing is left over: the caster may act again.
        wait(&mut app, 5_000);
        assert_eq!((talk(&own), landed(&mut app).0), (vec![], 0), "{} {case}", skill.id);
    }
    assert!(landings > 0);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn ghost_walk_dash_reaches_caster_and_observer_without_a_position_snap() {
    use crate::agent::state::MovementTarget;
    use silkroad_game_base::{LocalLocation, SpawningState};
    use silkroad_protocol::movement::{EntityMovementInterrupt, PlayerMovementResponse};

    let open = |key| pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os(key).unwrap(), "169841").unwrap();
    WorldData::load_data_from(&open("SILKROAD_MEDIA_PK2")).unwrap();
    let region = silkroad_definitions::Region::from(25004u16);
    let data = open("SILKROAD_DATA_PK2");
    let nav = Navmesh::from(silkroad_navmesh::builder::NavmeshBuilder::build_filtered(&data, |r| r == region).unwrap());
    let (start, point) = (1..8).flat_map(|x| (1..9).map(move |z| (x * 200, z * 200))).find_map(|(x, z)| {
        let from = LocalLocation(region, cgmath::Vector2::new(x as f32, z as f32)).to_global();
        let start = Position::new(from.with_y(nav.walkable_height(from)?), Heading(90.));
        let point = SkillPoint { region: region.id(), x: x + 300, y: 0, z };
        blink_destination(&start, &ActionTarget::Area(point), 250, &nav)?;
        Some((start, point))
    }).unwrap();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    app.insert_resource(nav);
    crate::sync::install_movement_sync(&mut app);
    let mut count = 0;
    for skill in WorldData::skills().iter().filter(|s| matches!(s.group, 261 | 768)) {
        let distance = skill.params.iter().find_map(|p| match p {
            SkillParam::Teleport { duration: 500, distance } => Some(*distance),
            _ => None,
        }).unwrap();
        let (owner, caster_peer) = Connection::detached();
        let (other, observer_peer) = Connection::detached();
        let mut player = Player::for_test("observer");
        player.character.state = SpawningState::Finished;
        let witness = app.world_mut().spawn((Client(other), player)).id();
        let mut view = Visibility::with_radius(500.);
        view.entities_in_radius.insert(EntityReference(witness, GameEntity { unique_id: 2, ref_id: 1907 }));
        let caster = app.world_mut().spawn((
            (Client(owner), Player::for_test("caster"), GameEntity { unique_id: 1, ref_id: 1907 }, start, view),
            (GoalTracker::default(), AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default()),
            (Health::new(100_000), Mana::with_max(100_000), SkillBook::new(&[(skill.group, skill.level)]),
                PlayerInventory::for_test(20), MovementState::default_player()),
        )).id();
        let mut known = Visibility::with_radius(500.);
        known.entities_in_radius.insert(EntityReference(caster, GameEntity { unique_id: 1, ref_id: 1907 }));
        app.world_mut().entity_mut(witness).insert(known);
        if count % 2 == 0 {
            app.world_mut().entity_mut(caster).insert(Moving::new(MovementTarget::Direction(Heading(90.))));
        } else {
            app.world_mut().entity_mut(caster).insert(Idle);
        }
        let cast = || PlayerInputEvent::new(caster, PerformAction::Do(DoActionType::UseSkill {
            ref_id: skill.ref_id, target: ActionTarget::Area(point),
        }));
        app.world_mut().write_message(cast());
        step(&mut app);
        let end = app.world().get::<Position>(caster).unwrap().position();
        assert!((end.0.x - start.position().0.x - f32::from(distance)).abs() < 0.1, "{}", skill.id);
        app.world_mut().write_message(cast()); // still cooling down
        step(&mut app);
        assert_eq!(app.world().get::<Mana>(caster).unwrap().current_mana, 100_000 - skill.consumed_mp);
        for peer in [&caster_peer, &observer_peer] {
            let mut casts = 0;
            while let Some(packet) = peer.sent() {
                assert!(packet.as_packet::<EntityMovementInterrupt>().is_none(), "B023 on {}", skill.id);
                assert!(packet.as_packet::<PlayerMovementResponse>().is_none(), "B021 on {}", skill.id);
                if let Some(PerformActionUpdate::Success { skill_id, kind: ActionType::Teleport { destination }, .. })
                    = packet.as_packet::<PerformActionUpdate>()
                {
                    assert_eq!(*skill_id, skill.ref_id);
                    assert_eq!(destination.x, point.x - 300 + i32::from(distance));
                    casts += 1;
                }
            }
            assert_eq!(casts, 1, "{}", skill.id);
        }
        // A later real correction must still reach both clients.
        app.world_mut().get_mut::<Position>(caster).unwrap().move_to(start.position());
        step(&mut app);
        for peer in [&caster_peer, &observer_peer] {
            assert!(std::iter::from_fn(|| peer.sent()).any(|p| p.as_packet::<EntityMovementInterrupt>().is_some()));
        }
        app.world_mut().despawn(caster);
        app.world_mut().despawn(witness);
        count += 1;
    }
    assert_eq!(count, 20);
}
