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
        .add_message::<crate::game::hostility::Strike>()
        .add_message::<crate::game::ground::Plant>()
        .add_message::<crate::game::trace::Put>()
        .add_message::<crate::game::disguise::Finished>()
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
            // These want a corpse, and nobody walks up to one.
            && !crate::game::disguise::harvests(skill)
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
            // A link shows on its caster too, and ties both.
            let link = crate::game::links::of(skill).is_some();
            assert_eq!(talk(&peer), if link { vec!["B070", "B0BD", "B074"] } else { vec!["B070", "B074"] }, "{}", skill.id);
            for (bearer, partner) in [(caster, mob), (mob, caster)] {
                let tied = app.world().get::<ActiveStatusEffects>(bearer).unwrap().buffs.iter()
                    .any(|buff| buff.origin.link.is_some_and(|link| link.partner == partner));
                assert_eq!(tied, link, "{}", skill.id);
            }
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
    use silkroad_protocol::world::BuffAdded;
    let registry = crate::net::agent_packet_registry();
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
        let line = if packet.as_packet::<PerformActionUpdate>().is_some() {
            Some("B070")
        } else if let Some(release) = packet.as_packet::<SkillRelease>() {
            Some(if matches!(release, SkillRelease::Success { .. }) { "B071 1" } else { "B071 2" })
        } else if let Some(PerformActionResponse::Stop(_)) = packet.as_packet::<PerformActionResponse>() {
            Some("B074")
        } else {
            packet.as_packet::<BuffAdded>().map(|_| "B0BD")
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

/// The heart of Jangan (84) lies in 17991 at 849,1065. Its square ends 62 units east of that.
#[test]
fn a_teleport_skill_never_ends_on_the_place_of_a_heart() {
    use silkroad_game_base::LocalPosition;
    let nav = Navmesh::flat_for_test(17991u16.into());
    let at = |x| Position::new(LocalPosition(17991u16.into(), cgmath::Vector3::new(x, 0., 1065.)).to_global(), Heading(0.));
    let blink = |from: f32, to: i32| {
        let point = SkillPoint { region: 17991, x: to, y: 0, z: 1065 };
        blink_destination(&at(from), &ActionTarget::Area(point), 250, &nav).map(|end| end.to_local().1.x.round())
    };
    assert_eq!([blink(1000., 850), blink(1000., 905)], [None, None]);
    assert_eq!([blink(1000., 920), blink(860., 1000)], [Some(920.), Some(1000.)]);
}

#[test]
#[ignore = "requires local Data.pk2"]
fn hotan_dash_lands_on_stairs_and_can_walk_up_to_the_plaza() {
    use silkroad_game_base::LocalLocation;
    use silkroad_navmesh::stride::Stride;
    let data = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_DATA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
    ).unwrap();
    let nav = Navmesh::from(silkroad_navmesh::builder::NavmeshBuilder::build_filtered(
        &data, |r| r.id() == 0x5c88,
    ).unwrap());
    let point = |x, z| LocalLocation(0x5c88u16.into(), cgmath::Vector2::new(x, z)).to_global();
    let start = point(1100., 480.);
    let pos = Position::new(start.with_y(nav.walkable_height(start).unwrap()), Heading(0.));
    let mut here = dash(&pos, point(761., 535.), &nav).unwrap();
    assert!((here.0.y - 103.78).abs() < 1.);
    for x in (300..761).rev() {
        let next = point(x as f32, 480. + 55. * (x - 300) as f32 / 461.);
        let Stride::Object(y) = nav.player_stride(here, next) else {
            panic!("lost the stair surface at {x}");
        };
        here = next.with_y(y);
    }
    assert!((here.0.y - 244.).abs() < 1.);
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
        let end = blink_destination(&start, &ActionTarget::Area(point), 250, &nav)?;
        // The same place, counted from the region to the west.
        let beside = SkillPoint { region: region.id() - 1, x: point.x + 1920, ..point };
        assert_eq!(blink_destination(&start, &ActionTarget::Area(beside), 250, &nav).unwrap().0, end.0);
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

/// Items with which a player can use this skill.
fn hands_for(skill: &RefSkillData) -> Option<PlayerInventory> {
    let gear = |wanted: fn(TypeId) -> bool| {
        let mut rows: Vec<_> = WorldData::items().iter().filter(|item| wanted(item.common.type_id)).collect();
        rows.sort_by_key(|item| (item.common.type_id.3, item.common.ref_id));
        rows.dedup_by_key(|item| item.common.type_id.3);
        rows
    };
    std::iter::once(PlayerInventory::for_test(20)).chain(gear(|id| matches!(id, TypeId(3, 1, 6, _))).into_iter().map(|reference| {
        let mut bag = PlayerInventory::for_test(20);
        bag.set_item(MainInventorySlot::from_raw(6).unwrap(), Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        }).unwrap();
        bag
    })).find(|bag| super::super::attack::check_hands(skill, bag).is_ok())
}

/// The requests of the 1.696 client, from the first song to the last cancel.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_bard_switches_songs_and_dances_on_and_off() {
    use silkroad_protocol::world::BuffAdded;
    WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap()).unwrap();
    let skill = |code: &str| WorldData::skills().iter().find(|skill| skill.id == code).unwrap();
    let song = skill("SKILL_EU_BARD_BATTLAA_GUARD_A_01");
    let world_skill = skill("SKILL_EU_BARD_DANCEA_WITH_MUSIC_A_01");
    let dance = skill("SKILL_EU_BARD_DANCEA_WARRIOR_A_01");
    let halved = skill("SKILL_EU_BARD_DANCEA_WARRIOR_A_DD_01");
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    app.add_systems(Update, super::super::toggles::run.after(handle_action));
    let (connection, peer) = Connection::detached();
    let book = SkillBook::new(&[song, world_skill, dance].map(|skill| (skill.group, skill.level)));
    let bard = app.world_mut().spawn((
        (Client(connection), Player::for_test("bard"), GameEntity { unique_id: 1, ref_id: 14875 }, at(0.), GoalTracker::default()),
        (AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default(), MovementState::default_player()),
        (Health::new(100), Mana::with_max(1_000), book, hands_for(song).unwrap(), Idle),
        Visibility::with_radius(500.),
    )).id();
    #[derive(Debug, PartialEq)]
    enum Told { Cast(u32), Buff(u32, bool), Gone, Refused(String) }
    let ask = |app: &mut App, action| {
        app.world_mut().write_message(PlayerInputEvent::new(bard, PerformAction::Do(action)));
        // Dances wind up for 1.5 seconds. No upkeep is due before five.
        for _ in 0..20 {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
            app.update();
        }
        let mut sent = vec![];
        app.world_mut().run_system_cached(crate::sync::synchronize_updates).unwrap();
        while let Some(packet) = peer.sent() {
            if let Some(PerformActionUpdate::Success { skill_id, .. }) = packet.as_packet() {
                sent.push(Told::Cast(*skill_id));
            } else if let Some(PerformActionUpdate::Failure(error, _)) = packet.as_packet() {
                sent.push(Told::Refused(format!("{error:?}")));
            } else if let Some(buff) = packet.as_packet::<BuffAdded>() {
                sent.push(Told::Buff(buff.skill_id, buff.own));
            } else if packet.as_packet::<SingleBuffRemoved>().is_some() {
                sent.push(Told::Gone);
            }
        }
        sent
    };
    let cast = |skill: &RefSkillData| DoActionType::UseSkill { ref_id: skill.ref_id, target: ActionTarget::None };
    let cancel = |skill: &RefSkillData| DoActionType::CancelBuff { ref_id: skill.ref_id, target: ActionTarget::None };
    assert_eq!(ask(&mut app, cast(dance)), [Told::Refused("NoMusic".into())]);
    assert_eq!(ask(&mut app, cast(song)), [Told::Cast(song.ref_id), Told::Buff(song.ref_id, true)]);
    let left = app.world().get::<Mana>(bard).unwrap().current_mana;
    assert_eq!(left, 1_000 - song.consumed_mp, "a refused skill costs nothing");
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
    assert_eq!(ask(&mut app, cast(dance)), [Told::Refused("BuffsIntersect".into())], "own music");
    assert_eq!(ask(&mut app, cast(world_skill)), [Told::Cast(world_skill.ref_id), Told::Buff(world_skill.ref_id, true)]);
    assert_eq!(ask(&mut app, cast(dance)), [Told::Cast(dance.ref_id), Told::Buff(halved.ref_id, true)]);
    assert_eq!(ask(&mut app, cancel(halved)), [Told::Gone]);
    let spent = song.consumed_mp + world_skill.consumed_mp + dance.consumed_mp;
    let now = app.world().get::<Mana>(bard).unwrap().current_mana;
    assert!(now < 1_000 - spent, "upkeep of the song and of Awesome World");
    // The song takes Awesome World along.
    assert_eq!(ask(&mut app, cancel(song)), [Told::Gone, Told::Gone]);
    assert!(app.world().get::<ActiveStatusEffects>(bard).unwrap().buffs.is_empty());
}

/// A warrior links to a member. The member ends it with the bytes of the client.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_fence_links_two_members_until_one_cancels_with_its_token() {
    use crate::game::{links, party::Parties};
    use skrillax_packet::{SerdeContext, TryFromPacket};
    WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap()).unwrap();
    let fence = WorldData::skills().iter().find(|skill| skill.id == "SKILL_EU_WARRIOR_GUARDA_PHYSICAL_A_01").unwrap();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    app.insert_resource(Navmesh::flat_for_test(at(0.).position().region()));
    app.add_systems(Update, links::run.after(handle_action));
    let mut peers = vec![];
    let [warrior, member] = [1, 2].map(|uid| {
        let (connection, peer) = Connection::detached();
        peers.push(peer);
        let entity = app.world_mut().spawn((
            (Client(connection), Player::for_test("member"), GameEntity { unique_id: uid, ref_id: 14875 }, at(10. * uid as f32)),
            (GoalTracker::default(), AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default()),
            (Health::new(100), Mana::with_max(1_000), SkillBook::new(&[(fence.group, fence.level)]), hands_for(fence).unwrap()),
            (MovementState::default_player(), Idle, Visibility::with_radius(500.)),
        )).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        entity
    });
    let cast = |target| PerformAction::Do(DoActionType::UseSkill { ref_id: fence.ref_id, target: ActionTarget::Entity(target) });
    let buffs = |app: &App| [warrior, member].map(|who| app.world().get::<ActiveStatusEffects>(who).unwrap().buffs.len());
    let mut send = |app: &mut App, who, action: PerformAction| {
        app.world_mut().write_message(PlayerInputEvent::new(who, action));
        for _ in 0..40 {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
            app.update();
        }
    };
    let mp = |app: &App| app.world().get::<Mana>(warrior).unwrap().current_mana;
    send(&mut app, warrior, cast(2));
    assert_eq!((buffs(&app), mp(&app)), ([0, 0], 1_000), "strangers");
    app.insert_resource(Parties::for_test(&[warrior, member], 0));
    send(&mut app, warrior, cast(1));
    assert_eq!((buffs(&app), mp(&app)), ([0, 0], 1_000), "oneself");
    send(&mut app, warrior, cast(2));
    assert_eq!((buffs(&app), mp(&app)), ([1, 1], 1_000 - fence.consumed_mp));
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(60));
    send(&mut app, warrior, cast(2));
    assert_eq!((buffs(&app), mp(&app)), ([1, 1], 1_000 - fence.consumed_mp), "a second use");
    let token = app.world().get::<ActiveStatusEffects>(member).unwrap().buffs[0].token;
    // A token whose first byte is 1 looks like a target.
    for named in [token, 0x0301] {
        if named != token {
            send(&mut app, warrior, cast(2));
            app.world_mut().get_mut::<ActiveStatusEffects>(member).unwrap().buffs[0].token = named;
            app.world_mut().get_mut::<ActiveStatusEffects>(warrior).unwrap().buffs[0].origin.link.as_mut().unwrap().token = named;
        }
        assert_eq!(buffs(&app), [1, 1]);
        let bytes = [&[1, 5][..], &fence.ref_id.to_le_bytes(), &named.to_le_bytes(), &[0]].concat();
        let (_, cancel) = PerformAction::try_deserialize(&bytes, &SerdeContext::default()).unwrap();
        send(&mut app, member, cancel);
        assert_eq!(buffs(&app), [0, 0], "{named:x}");
    }
}

fn load_packed() {
    WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap()).unwrap();
}

fn rogues(app: &mut App, skills: &[&RefSkillData]) -> ([Entity; 3], Vec<skrillax_server::DetachedPeer>) {
    app.insert_resource(Navmesh::flat_for_test(at(0.).position().region()));
    let mut peers = vec![];
    let people = [1, 2, 3].map(|uid| {
        let (connection, peer) = Connection::detached();
        peers.push(peer);
        let book: Vec<_> = skills.iter().map(|skill| (skill.group, skill.level)).collect();
        let level = crate::comp::exp::Leveled::new(50, 0);
        let entity = app.world_mut().spawn((
            (Client(connection), Player::for_test("rogue"), GameEntity { unique_id: uid, ref_id: 14875 }, at(5. * uid as f32), level),
            (GoalTracker::default(), AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default()),
            (Health::new(100), Mana::with_max(5_000), SkillBook::new(&book), hands_for(skills[0]).unwrap()),
            (MovementState::default_player(), Idle, Visibility::with_radius(500.)),
        )).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        entity
    });
    (people, peers)
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_party_buff_walks_only_for_a_nearby_member_and_pays_once() {
    use crate::game::party::Parties;
    load_packed();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    // Cleric Strength and Warrior Physical Fence both reach 15 metres.
    for id in [10380, 7217] {
        let skill = WorldData::skills().find_id(id).unwrap();
        let mut app = world(&runtime);
        let ([caster, ally, stranger], _peers) = rogues(&mut app, &[skill]);
        let party = || Parties::for_test(&[caster, ally], 0);
        app.insert_resource(party());
        let set = |app: &mut App, who: Entity, x| { app.world_mut().entity_mut(who).insert(at(x)); };
        let moving = |app: &App| app.world().get::<Moving>(caster).is_some();
        let paid = |app: &App| 5_000 - app.world().get::<Mana>(caster).unwrap().current_mana;
        set(&mut app, caster, 0.);
        set(&mut app, stranger, 300.);
        ask_for(&mut app, caster, skill, ActionTarget::Entity(3));
        assert!(!moving(&app));
        set(&mut app, ally, 751.);
        ask_for(&mut app, caster, skill, ActionTarget::Entity(2));
        assert!(!moving(&app));

        set(&mut app, ally, 750.);
        ask_for(&mut app, caster, skill, ActionTarget::Entity(2));
        assert!(moving(&app), "{}", skill.id);
        app.insert_resource(Parties::default());
        step(&mut app);
        assert!(!moving(&app));
        assert!(!app.world().get::<GoalTracker>(caster).unwrap().has_goal());

        app.insert_resource(party());
        set(&mut app, ally, 300.);
        ask_for(&mut app, caster, skill, ActionTarget::Entity(2));
        set(&mut app, ally, 340.);
        set(&mut app, caster, 189.);
        step(&mut app);
        step(&mut app);
        assert!(moving(&app));
        assert_eq!(paid(&app), 0);
        assert!(!app.world().get::<Player>(caster).unwrap().timers.blocked(skill.group, app.world().resource::<Time>().elapsed()));
        set(&mut app, caster, 190.);
        step(&mut app);
        step(&mut app);
        wait(&mut app, skill.timings.preparation_time + skill.timings.cast_time + 100);
        assert!(!moving(&app));
        assert_eq!(paid(&app), skill.consumed_mp);
        assert_eq!(app.world().get::<ActiveStatusEffects>(ally).unwrap().buffs.len(), 1);
        assert!(app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().next().is_none());
    }
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_instant_party_buff_keeps_the_walk_of_the_player() {
    use crate::agent::state::MovementTarget;
    load_packed();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let skill = WorldData::skills().find_id(10380).unwrap();
    assert!(mobile_buff(skill));
    let mut app = world(&runtime);
    let ([caster, ally, _], _peers) = rogues(&mut app, &[skill]);
    app.insert_resource(crate::game::party::Parties::for_test(&[caster, ally], 0));
    app.world_mut().entity_mut(caster).insert(at(0.));
    app.world_mut().entity_mut(ally).insert(at(50.));
    let goal = at(400.).position();
    app.world_mut().get_mut::<GoalTracker>(caster).unwrap().switch_goal(AgentGoal::moving_to(goal));
    step(&mut app);
    step(&mut app);
    let heading = |app: &App| app.world().get::<Moving>(caster).map(|walk| walk.parameter);
    assert!(matches!(heading(&app), Some(MovementTarget::Location(_))));
    ask_for(&mut app, caster, skill, ActionTarget::Entity(2));
    assert!(heading(&app).is_some());
    assert_eq!(5_000 - app.world().get::<Mana>(caster).unwrap().current_mana, skill.consumed_mp);
}

fn ask_for(app: &mut App, who: Entity, skill: &RefSkillData, target: ActionTarget) {
    let request = PerformAction::Do(DoActionType::UseSkill { ref_id: skill.ref_id, target });
    app.world_mut().write_message(PlayerInputEvent::new(who, request));
    for _ in 0..15 {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
        app.update();
    }
}

fn refusals(peer: &skrillax_server::DetachedPeer) -> Vec<String> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| match packet.as_packet() {
        Some(PerformActionUpdate::Failure(error, _)) => Some(format!("{error:?}")),
        _ => None,
    }).collect()
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_trace_marks_a_player_for_its_caster() {
    use silkroad_protocol::world::{TracePosition, TraceStarted};
    load_packed();
    let marks: Vec<_> = WorldData::skills().iter().filter(|skill| crate::game::trace::marks(skill)).map(|skill| skill.ref_id).collect();
    assert!((7949..=7956).all(|id| marks.contains(&id)), "{marks:?}");
    let trace = WorldData::skills().find_id(7949).unwrap();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    app.add_message::<crate::event::EntityDeath>();
    app.init_resource::<crate::game::trace::Traces>().add_systems(Update, crate::game::trace::run.after(handle_action));
    let ([rogue, target, _], peers) = rogues(&mut app, &[trace]);
    let mana = |app: &App| app.world().get::<Mana>(rogue).unwrap().current_mana;
    // Too far for the skill: nothing is paid.
    *app.world_mut().get_mut::<Position>(target).unwrap() = at(900.);
    ask_for(&mut app, rogue, trace, ActionTarget::Entity(2));
    assert_eq!((refusals(&peers[0]), mana(&app)), (vec!["InvalidDistance".to_string()], 5_000));
    *app.world_mut().get_mut::<Position>(target).unwrap() = at(50.);
    ask_for(&mut app, rogue, trace, ActionTarget::None);
    assert_eq!((refusals(&peers[0]).len(), mana(&app)), (1, 5_000), "not on oneself");
    ask_for(&mut app, rogue, trace, ActionTarget::Entity(2));
    let (mut started, mut places) = (0, 0);
    while let Some(packet) = peers[0].sent() {
        started += usize::from(packet.as_packet::<TraceStarted>().is_some_and(|start| (start.skill_id, start.target) == (7949, 2)));
        places += usize::from(packet.as_packet::<TracePosition>().is_some_and(|place| place.entity == 2));
    }
    assert_eq!((started, places, mana(&app)), (1, 1, 5_000 - trace.consumed_mp));
    assert!(std::iter::from_fn(|| peers[1].sent()).all(|packet| packet.as_packet::<TraceStarted>().is_none()));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_disguises_come_from_their_skills() {
    use crate::agent::state::Dead;
    use crate::comp::monster::Monster;
    use crate::game::disguise;
    use silkroad_protocol::inventory::InventoryOperationResult;
    use silkroad_protocol::world::LookChanged;
    load_packed();
    // Written once for all tests. Another one registers the same items.
    silkroad_protocol::spawn::register_ref_id(WorldData::items().iter().filter_map(|item| {
        Some((item.common.ref_id, silkroad_definitions::type_id::ObjectType::from_type_id(&item.common.type_id)?))
    }).collect());
    let skill = |id| WorldData::skills().find_id(id).unwrap();
    let (mask, copy, illusion) = (skill(7995), skill(8006), skill(9452));
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    for skill in [mask, copy, illusion] {
        assert!(is_buff_or_imbue_skill(skill), "{}", skill.id);
        let mut app = world(&runtime);
        disguise::install(&mut app);
        app.add_systems(PostUpdate, crate::sync::synchronize_updates);
        let ([rogue, target, _], peers) = rogues(&mut app, &[skill]);
        let status = |app: &App| app.world().get::<ActiveStatusEffects>(rogue).unwrap().buffs.len();
        let mana = |app: &App| app.world().get::<Mana>(rogue).unwrap().current_mana;
        let looks = || std::iter::from_fn(|| peers[0].sent()).filter_map(|packet| packet.as_packet::<LookChanged>().cloned()).collect::<Vec<_>>();
        if skill.ref_id == mask.ref_id {
            let normal = EntityRarity::new(false, EntityRarityType::Normal);
            let mob = |app: &mut App, uid, level: std::ops::Range<u8>, rarity| {
                let data = WorldData::characters().iter().find(|data| data.common.id.starts_with("MOB_") && level.contains(&data.level)).unwrap();
                let entity = app.world_mut().spawn((
                    GameEntity { unique_id: uid, ref_id: data.common.ref_id }, at(5.), Health::new(0),
                    ActiveStatusEffects::default(), Monster { target: None, rarity }, Dead,
                )).id();
                app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
                (entity, data.common.ref_id)
            };
            let (corpse, monster) = mob(&mut app, 10, 5..20, normal);
            mob(&mut app, 11, 30..50, normal);
            mob(&mut app, 12, 5..20, EntityRarity::new(false, EntityRarityType::Giant));
            app.world_mut().entity_mut(corpse).remove::<Dead>();
            for (uid, error) in [(10, "InvalidTarget"), (11, "TargetLevel"), (12, "OnlyGeneralMonsters"), (2, "InvalidTarget")] {
                ask_for(&mut app, rogue, mask, ActionTarget::Entity(uid));
                assert_eq!((refusals(&peers[0]), mana(&app)), (vec![error.to_string()], 5_000), "{uid}");
            }
            app.world_mut().entity_mut(corpse).insert(Dead);
            let gains = || std::iter::from_fn(|| peers[0].sent())
                .filter(|packet| matches!(packet.as_packet(), Some(InventoryOperationResult::Success(_)))).count();
            // A trade window holds the bag. Nothing is paid.
            let hold = |app: &mut App, held| app.world_mut().get_mut::<PlayerInventory>(rogue).unwrap().exchange_held = held;
            hold(&mut app, true);
            ask_for(&mut app, rogue, mask, ActionTarget::Entity(10));
            assert_eq!((refusals(&peers[0]), mana(&app)), (vec!["NotNow".to_string()], 5_000));
            hold(&mut app, false);
            // Somebody opens one during the wind-up, and then a last slot fills.
            // The essence has been paid for, so it waits for its place.
            let request = PerformAction::Do(DoActionType::UseSkill { ref_id: mask.ref_id, target: ActionTarget::Entity(10) });
            app.world_mut().write_message(PlayerInputEvent::new(rogue, request));
            step(&mut app);
            assert_eq!((gains(), mana(&app)), (0, 5_000 - mask.consumed_mp), "the cast has begun");
            hold(&mut app, true);
            let pass = |app: &mut App| for _ in 0..100 {
                app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
                app.update();
            };
            pass(&mut app);
            assert_eq!(gains(), 0);
            let free: Vec<_> = {
                let mut bag = app.world_mut().get_mut::<PlayerInventory>(rogue).unwrap();
                let other = WorldData::items().iter().find(|item| matches!(item.common.type_id, TypeId(3, 1, 6, _))).unwrap();
                std::iter::from_fn(|| {
                    let slot = bag.empty_slot()?;
                    bag.set_item(slot, Item { magic: [0; 11], advanced: 0, sockets: [-1; 3], reference: other, variance: None,
                        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None } }).unwrap();
                    Some(slot)
                }).collect()
            };
            hold(&mut app, false);
            pass(&mut app);
            assert_eq!(gains(), 0);
            for slot in free {
                app.world_mut().get_mut::<PlayerInventory>(rogue).unwrap().take_from_slot(slot, 1).unwrap();
            }
            app.world_mut().entity_mut(rogue).insert(crate::game::recovery::Recovery::for_test());
            pass(&mut app);
            app.world_mut().entity_mut(rogue).remove::<crate::game::recovery::Recovery>();
            assert_eq!(gains(), 0, "not during a loading screen");
            pass(&mut app);
            assert_eq!(gains(), 1);
            let bag = app.world().get::<PlayerInventory>(rogue).unwrap();
            let item = bag.items().map(|(_, item)| item).find(|item| item.reference.common.ref_id == 10364).unwrap();
            assert_eq!(item.variance, Some(u64::from(monster)));
            assert_eq!(disguise::essence(item).map(|(skill, model)| (skill.ref_id, model)), Some((7126, monster)));
            assert_eq!(crate::game::chest::build_item_content_data(item).essence_of, Some(monster));
            // The same corpse gives nothing more, to nobody.
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(3_600));
            ask_for(&mut app, rogue, mask, ActionTarget::Entity(10));
            assert_eq!(refusals(&peers[0]), ["InvalidTarget"]);
        } else if skill.ref_id == copy.ref_id {
            // 8006 copies up to level 60, and nobody of a higher one.
            app.world_mut().entity_mut(target).insert(crate::comp::exp::Leveled::new(61, 0));
            ask_for(&mut app, rogue, copy, ActionTarget::Entity(2));
            assert_eq!((refusals(&peers[0]), mana(&app)), (vec!["TargetLevel".to_string()], 5_000));
            app.world_mut().entity_mut(target).insert(crate::comp::exp::Leveled::new(60, 0));
            ask_for(&mut app, rogue, copy, ActionTarget::None);
            assert_eq!((refusals(&peers[0]).len(), mana(&app)), (1, 5_000), "not oneself");
            ask_for(&mut app, rogue, copy, ActionTarget::Entity(2));
            assert_eq!((status(&app), mana(&app)), (1, 5_000 - copy.consumed_mp));
            let looks = looks();
            assert_eq!((looks.len(), looks[0].entity, looks[0].look.model), (1, 1, 14875));
        } else {
            ask_for(&mut app, rogue, illusion, ActionTarget::None);
            assert_eq!((status(&app), mana(&app), looks().len()), (1, 5_000 - illusion.consumed_mp, 0));
        }
        // Whoever turns into a monster during the wind-up does not finish it.
        if skill.ref_id == copy.ref_id {
            app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(600));
            app.update();
            let before = mana(&app);
            let request = PerformAction::Do(DoActionType::UseSkill { ref_id: copy.ref_id, target: ActionTarget::Entity(2) });
            app.world_mut().write_message(PlayerInputEvent::new(rogue, request));
            step(&mut app);
            assert!(mana(&app) < before, "the cast has begun");
            let essence = WorldData::skills().find_id(7126).unwrap();
            let mut buff = crate::game::status::build_skill_buff(essence, 99, 0, 0);
            buff.origin.skill = Some(essence);
            app.world_mut().get_mut::<ActiveStatusEffects>(rogue).unwrap().buffs = vec![buff];
            looks();
            for _ in 0..15 {
                app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
                app.update();
            }
            assert!(looks().is_empty());
            assert_eq!(app.world().get::<ActiveStatusEffects>(rogue).unwrap().buffs[0].token, 99);
        }
    }
}

/// The skills of the rogue in a fortress war: nothing for a wall, and nothing
/// else than in a guild war for an enemy.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_rogue_skills_do_nothing_to_a_structure() {
    use crate::agent::state::Dead;
    use crate::game::contest::{ContestKind, Contests, Side};
    use crate::game::{disguise, fortress::structures};
    load_packed();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let side = |side| {
        let mut contests = Contests::default();
        contests.join(Side { kind: ContestKind::Fortress, id: 6, side });
        contests
    };
    let families: [fn(&RefSkillData) -> bool; 3] = [crate::game::trace::marks, disguise::copies, disguise::harvests];
    let skills: Vec<_> = WorldData::skills().iter()
        .filter(|skill| families.iter().any(|family| family(skill)) && hands_for(skill).is_some()).collect();
    assert!(families.iter().all(|family| skills.iter().any(|skill| family(skill))));
    for skill in skills {
        let mut app = world(&runtime);
        let ([rogue, enemy, _], peers) = rogues(&mut app, &[skill]);
        app.world_mut().entity_mut(rogue).insert(side(9));
        app.world_mut().entity_mut(enemy).insert(side(8));
        let gate = structures::raise_for_test(app.world_mut(), 6, 141, 50);
        app.world_mut().entity_mut(gate).insert(at(10.));
        app.world_mut().resource_mut::<EntityLookup>().add_entity(50, gate);
        let mana = |app: &App| app.world().get::<Mana>(rogue).unwrap().current_mana;
        for destroyed in [false, true] {
            ask_for(&mut app, rogue, skill, ActionTarget::Entity(50));
            assert_eq!((refusals(&peers[0]), mana(&app)), (vec!["InvalidTarget".to_string()], 5_000), "{} {destroyed}", skill.id);
            app.world_mut().entity_mut(gate).insert((Dead, Health::new(0)));
        }
        if !disguise::harvests(skill) {
            let request = PerformAction::Do(DoActionType::UseSkill { ref_id: skill.ref_id, target: ActionTarget::Entity(2) });
            app.world_mut().write_message(PlayerInputEvent::new(rogue, request));
            let mut landed = 0;
            for _ in 0..50 {
                app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
                app.update();
                landed += app.world_mut().resource_mut::<Messages<crate::game::trace::Put>>().drain().count();
                landed += app.world_mut().resource_mut::<Messages<disguise::Finished>>().drain().count();
            }
            assert_eq!((refusals(&peers[0]), mana(&app)), (vec![], 5_000 - skill.consumed_mp), "{}", skill.id);
            assert_eq!(landed, 1, "{}", skill.id);
        }
    }
    // The ordinary blow of every weapon counts at a wall, also in the look of a monster.
    let mut app = App::new();
    let gate = structures::raise_for_test(app.world_mut(), 6, 141, 50);
    let gate = app.world().get::<structures::Structure>(gate).unwrap();
    let monster = disguise::monster_for_test();
    for kind in 2..=15 {
        let weapon = WorldData::items().iter().find(|item| item.common.type_id == TypeId(3, 1, 6, kind)).map(|reference| Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        });
        let blow = silkroad_game_base::AttackSkill::get_attack_skill(WorldData::skills(), weapon.as_ref()).unwrap();
        assert_eq!(gate.attack(Some(&side(9)), Some(blow)), Ok(()), "{}", blow.id);
        assert!(!disguise::forbids(&monster, blow), "{}", blow.id);
    }
    assert!(gate.attack(Some(&side(9)), WorldData::skills().find_id(7949)).is_err());
}

/// Every weapon swings at a tower as far from its edge as from anybody else, and walks closer from
/// further away. The square of tower 138 ends 67 units from its centre.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_weapons_reach_a_tower_from_its_edge() {
    use crate::game::contest::{ContestKind, Contests, Side};
    load_packed();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut longest = 0.;
    for kind in 2..=15 {
        let reference = WorldData::items().iter().find(|item| item.common.type_id == TypeId(3, 1, 6, kind)).unwrap();
        let weapon = Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        };
        let blow = silkroad_game_base::AttackSkill::get_attack_skill(WorldData::skills(), Some(&weapon)).unwrap();
        let reach = crate::game::training::attack_reach(None, blow, Some(reference));
        longest = f32::max(longest, reach);
        for (spare, swings) in [(10., true), (30., false)] {
            let mut app = world(&runtime);
            let ([fighter, ..], peers) = rogues(&mut app, &[blow]);
            let mut bag = PlayerInventory::for_test(20);
            bag.set_item(MainInventorySlot::from_raw(6).unwrap(), weapon).unwrap();
            let mut contests = Contests::default();
            contests.join(Side { kind: ContestKind::Fortress, id: 6, side: 9 });
            let tower = crate::game::fortress::structures::raise_for_test(app.world_mut(), 6, 138, 50);
            app.world_mut().resource_mut::<EntityLookup>().add_entity(50, tower);
            let centre = *app.world().get::<Position>(tower).unwrap();
            app.insert_resource(Navmesh::flat_for_test(centre.location().region()));
            let mut spot = centre.position();
            spot.0.x += 67. + reach + spare;
            app.world_mut().entity_mut(fighter).insert((Position::new(spot, Heading(0.)), bag, contests));
            let request = PerformAction::Do(DoActionType::Attack { target: ActionTarget::Entity(50) });
            app.world_mut().write_message(PlayerInputEvent::new(fighter, request));
            step(&mut app);
            let actor = app.world().entity(fighter);
            assert_eq!((actor.contains::<crate::agent::state::PerformingSkill>(), actor.contains::<Moving>()), (swings, !swings),
                "{kind} {spare} {:?}", refusals(&peers[0]));
        }
    }
    assert!(longest > 100., "a bow is among them");
}

#[test]
fn arrival_rejects_attack_and_skill_input_without_queuing_or_spending() {
    use crate::game::{arrival, recovery::Recovery};
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    app.init_resource::<Time<Real>>()
        .add_systems(PostUpdate, arrival::protect);
    let [(a, own), (b, other)] = [1, 2].map(|uid| {
        let (connection, peer) = Connection::detached();
        let e = app.world_mut().spawn((
            (Client(connection), Player::for_test("player"), GameEntity { unique_id: uid, ref_id: 1907 }, at(0.)),
            (AgentStateQueue::default(), ActiveStatusEffects::default(), GoalTracker::default()),
            (Health::new(100), Mana::with_max(100), PlayerInventory::for_test(20), Idle),
        )).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, e);
        (e, peer)
    });
    app.world_mut().entity_mut(a).insert(Recovery::for_test()).remove::<Recovery>();
    step(&mut app);
    for (actor, action) in [
        (a, DoActionType::Attack { target: ActionTarget::Entity(2) }),
        (a, DoActionType::UseSkill { ref_id: 41, target: ActionTarget::Entity(2) }),
        (b, DoActionType::Attack { target: ActionTarget::Entity(1) }),
    ] {
        app.world_mut().write_message(PlayerInputEvent::new(actor, PerformAction::Do(action)));
        step(&mut app);
        assert!(!app.world().get::<GoalTracker>(actor).unwrap().has_goal());
        assert_eq!(app.world().get::<Mana>(actor).unwrap().current_mana, 100);
    }
    assert_eq!(refusals(&own), ["Untouchable", "Untouchable"]);
    assert_eq!(refusals(&other), ["Untouchable"]);
}
