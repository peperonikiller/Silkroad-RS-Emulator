use super::*;
use crate::agent::component::{Agent, AgentGoalReachedEvent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker, apply_goal};
use crate::agent::state::*;
use crate::agent::system::action;
use crate::comp::damage::DamageReceiver;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, Mana};
use crate::event::{DamageHitInstance, DamageReceiveEvent, EntityDeath, SkillDefinition};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::contest::Side;
use crate::game::pulses::{self, Pulses};
use crate::game::status::{tests::dummy_skill, tick_status_and_buffs};
use crate::sync::SynchronizationStage;
use crate::world::EntityLookup;
use silkroad_data::skilldata::{RefSkillData, SkillParam, SkillType, TargetOption};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{BadStatusType, GlobalPosition, Heading, LocalPosition};
use bevy::ecs::system::RunSystemOnce;
use silkroad_protocol::combat::PerformAction;
use skrillax_server::{Connection, DetachedPeer};

#[path = "links_tests.rs"]
mod link_effects;
#[path = "toggles_tests.rs"]
mod toggle_effects;
#[path = "skill_effects_tests.rs"]
mod skill_effects;

fn field(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn jangan() -> Position {
    let town = LocalPosition(silkroad_definitions::Region::new(25000), cgmath::Vector3::new(500., 0., 500.));
    Position::new(town.to_global(), Heading(0.))
}

fn arena() -> App {
    let mut app = App::new();
    let mut config = GameConfig::default();
    config.systems.free_pvp = true;
    app.insert_resource(config)
        .init_resource::<Time>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<EntityLookup>()
        .init_resource::<Parties>()
        .init_resource::<Pulses>()
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<PlayerInputEvent<PerformAction>>()
        .add_message::<PlayerInputEvent<FreePvpRequest>>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<EntityDeath>()
        .configure_sets(PostUpdate, SynchronizationStage::Distribution)
        .add_systems(Update, (request, advance).chain().run_if(enabled))
        .add_systems(PostUpdate, crate::sync::synchronize_updates);
    app
}

fn step(app: &mut App, ms: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
    app.update();
}

fn body(app: &mut App, uid: u32, position: Position) -> EntityReference {
    let id = GameEntity { unique_id: uid, ref_id: uid };
    let entity = app
        .world_mut()
        .spawn((
            (id, position, Health::new(100), Mana::with_max(100), GoalTracker::default(), AgentStateQueue::default()),
            (ActiveStatusEffects::default(), Agent::default(), MovementState::default_player(), Idle),
            (DamageReceiver::default(), Visibility::with_radius(500.)),
        ))
        .id();
    app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
    EntityReference(entity, id)
}

fn player(app: &mut App, uid: u32, team: u8, position: Position) -> (EntityReference, DetachedPeer) {
    let reference = body(app, uid, position);
    let (connection, peer) = Connection::detached();
    app.world_mut().entity_mut(reference.0).insert((
        Player::for_test("player"),
        FreePvp::in_team(team),
        Client(connection),
    ));
    (reference, peer)
}

fn mob(app: &mut App, uid: u32, position: Position) -> EntityReference {
    let reference = body(app, uid, position);
    let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
    app.world_mut().entity_mut(reference.0).insert(monster);
    reference
}

fn see(app: &mut App, viewer: EntityReference, others: &[EntityReference]) {
    let mut view = app.world_mut().get_mut::<Visibility>(viewer.0).unwrap();
    view.entities_in_radius.extend(others.iter().copied());
}

fn hp(app: &App, target: EntityReference) -> u32 {
    app.world().get::<Health>(target.0).unwrap().current_health
}

fn put(app: &mut App, target: EntityReference, component: impl Bundle) {
    app.world_mut().entity_mut(target.0).insert(component);
}

fn strike(params: Vec<SkillParam>) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, params);
    skill.requires_target = true;
    skill.target = TargetOption::ENEMY_MONSTER | TargetOption::ENEMY_PLAYER;
    skill.range = 200;
    skill.timings.duration = 0;
    skill.consumed_mp = 0;
    Box::leak(Box::new(skill))
}

fn hit(app: &mut App, source: EntityReference, target: EntityReference, amount: u32, skill: &'static RefSkillData) {
    app.world_mut().write_message(DamageReceiveEvent {
        primary: target,
        source,
        target,
        attack: SkillDefinition { origin: crate::event::DamageOrigin::Direct, skill, instance: source.1.unique_id, prepared: false },
        hits: vec![DamageHitInstance {
            amount,
            is_crit: false,
            is_blocked: false,
            is_knockdown: false,
            is_knockback: false,
        }],
        threat_pct: 100,
    });
}

fn ask(app: &mut App, player: EntityReference, team: u8) {
    app.world_mut().write_message(PlayerInputEvent::new(player.0, FreePvpRequest { team }));
}

fn team(app: &App, player: EntityReference) -> u8 {
    app.world().get::<FreePvp>(player.0).unwrap().team()
}

#[derive(Debug, PartialEq)]
enum Seen {
    Reply(FreePvpReply),
    Start(CountdownStart),
    Cancel(CountdownCancel),
}

fn seen(peer: &DetachedPeer) -> Vec<Seen> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| {
            packet
                .as_packet::<FreePvpReply>()
                .map(|reply| Seen::Reply(*reply))
                .or_else(|| packet.as_packet::<CountdownStart>().map(|start| Seen::Start(*start)))
                .or_else(|| packet.as_packet::<CountdownCancel>().map(|cancel| Seen::Cancel(*cancel)))
        })
        .collect()
}

#[test]
fn a_team_starts_after_the_countdown_and_everyone_nearby_sees_it() {
    let mut app = arena();
    let (a, own) = player(&mut app, 1, 0, field(0.));
    let (b, near) = player(&mut app, 2, 0, field(10.));
    see(&mut app, a, &[b]);
    see(&mut app, b, &[a]);
    ask(&mut app, a, 3);
    step(&mut app, 10);
    assert_eq!(team(&app, a), 0);
    for peer in [&own, &near] {
        assert_eq!(seen(peer), [Seen::Start(CountdownStart::free_pvp(1, COUNTDOWN_SECS))]);
    }
    step(&mut app, 9_990);
    assert_eq!(team(&app, a), 0);
    step(&mut app, 10);
    assert_eq!(team(&app, a), 3);
    for peer in [&own, &near] {
        assert_eq!(
            seen(peer),
            [
                Seen::Start(CountdownStart::free_pvp(1, 0)),
                Seen::Reply(FreePvpReply::Success { entity: 1, team: 3 })
            ]
        );
    }
    // Leaving takes as long, and the player stays a target until then.
    ask(&mut app, a, 0);
    step(&mut app, 9_000);
    assert_eq!(team(&app, a), 3);
    step(&mut app, 10_000);
    assert_eq!(team(&app, a), 0);
}

#[test]
fn bad_early_and_repeated_requests_change_nothing() {
    let mut app = arena();
    let (a, own) = player(&mut app, 1, 0, field(0.));
    let refused = |error| vec![Seen::Reply(FreePvpReply::Failure { error })];
    for (wanted, error) in [
        (6, FreePvpReply::CANNOT_ENTER),
        (255, FreePvpReply::CANNOT_ENTER),
        (0, FreePvpReply::CANNOT_EXIT),
    ] {
        ask(&mut app, a, wanted);
        step(&mut app, 10);
        assert_eq!(seen(&own), refused(error));
    }
    // A second request takes the countdown back. A new one has to wait a moment.
    ask(&mut app, a, 1);
    ask(&mut app, a, 1);
    ask(&mut app, a, 1);
    step(&mut app, 10);
    assert_eq!(
        seen(&own),
        [
            // Replies to one player leave at once, the others at the end of the tick.
            Seen::Reply(FreePvpReply::Failure { error: FreePvpReply::CANNOT_ENTER }),
            Seen::Start(CountdownStart::free_pvp(1, COUNTDOWN_SECS)),
            Seen::Cancel(CountdownCancel::free_pvp(1)),
        ]
    );
    step(&mut app, 20_000);
    assert_eq!(team(&app, a), 0);
    put(&mut app, a, FreePvp::in_team(2));
    ask(&mut app, a, 2);
    step(&mut app, 10);
    assert_eq!(seen(&own), refused(FreePvpReply::CANNOT_CHANGE_TEAM));
}

#[test]
fn death_and_loading_take_the_countdown_back() {
    for loading in [false, true] {
        let mut app = arena();
        let (a, own) = player(&mut app, 1, 4, field(0.));
        ask(&mut app, a, 0);
        step(&mut app, 10);
        seen(&own);
        if loading {
            app.world_mut().get_mut::<Player>(a.0).unwrap().character.state = SpawningState::Loading;
        } else {
            app.world_mut().get_mut::<Health>(a.0).unwrap().current_health = 0;
        }
        step(&mut app, 20_000);
        // The team survives. Only the change is lost.
        assert_eq!(team(&app, a), 4);
        let cancelled = vec![Seen::Cancel(CountdownCancel::free_pvp(1))];
        assert_eq!(seen(&own), if loading { vec![] } else { cancelled });
        ask(&mut app, a, 0);
        step(&mut app, 10);
        assert!(app.world().get::<FreePvp>(a.0).unwrap().change.is_none());
    }
}

#[test]
fn the_switch_off_ignores_requests() {
    let mut app = arena();
    app.world_mut().resource_mut::<GameConfig>().systems.free_pvp = false;
    let (a, own) = player(&mut app, 1, 0, field(0.));
    ask(&mut app, a, 1);
    step(&mut app, 20_000);
    assert_eq!((team(&app, a), seen(&own)), (0, vec![]));
}

/// Teams and places of source and target, and whether they may fight.
fn matchups() -> [(u8, Position, u8, Position, bool); 8] {
    let (out, town) = (field(0.), jangan());
    [
        (1, out, 2, out, true),
        (5, out, 5, out, true),
        (1, out, 1, out, false),
        (1, out, 0, out, false),
        (0, out, 1, out, false),
        (0, out, 0, out, false),
        (1, town, 2, town, false),
        (5, town, 5, town, false),
    ]
}

#[test]
fn hits_land_only_between_opponents_and_cost_the_loser_nothing() {
    for (ours, here, theirs, there, allowed) in matchups() {
        let mut app = arena();
        app.add_systems(Update, crate::game::damage::handle_damage);
        let (a, _pa) = player(&mut app, 1, ours, here);
        let (b, _pb) = player(&mut app, 2, theirs, there);
        for target in [a, b] {
            put(&mut app, target, crate::comp::inventory::PlayerInventory::for_test(20));
        }
        let skill = strike(vec![SkillParam::Burn { min: 10, max: 10, chance: 100 }]);
        hit(&mut app, a, b, 40, skill);
        step(&mut app, 10);
        assert_eq!(hp(&app, b), if allowed { 60 } else { 100 }, "{ours} {theirs}");
        let burning = |app: &App| {
            let status = app.world().get::<ActiveStatusEffects>(b.0).unwrap();
            (status.bad_status.has(BadStatusType::Burn), status.player_sources.clone())
        };
        assert_eq!(burning(&app), (allowed, if allowed { vec![1] } else { vec![] }));
        hit(&mut app, a, b, 500, skill);
        step(&mut app, 10);
        assert_eq!(hp(&app, b) == 0, allowed);
        let deaths: Vec<_> = app.world_mut().resource_mut::<Messages<EntityDeath>>().drain().collect();
        assert_eq!(deaths.len(), usize::from(allowed));
        for target in [a, b] {
            let bag = app.world().get::<crate::comp::inventory::PlayerInventory>(target.0).unwrap();
            assert_eq!((bag.wear.attacks, bag.wear.hits), (0, 0), "item condition changed");
        }
        assert_eq!(team(&app, b), theirs);
    }
}

#[test]
fn nobody_can_attack_themself_in_any_team() {
    for team in 0..=LAST_TEAM {
        let mut app = arena();
        app.add_systems(Update, (action, crate::game::damage::handle_damage).chain());
        let (a, _pa) = player(&mut app, 1, team, field(0.));
        app.world_mut()
            .run_system_once(move |fighters: Fighters| {
                assert!(!fighters.allowed(a.0, a.0) && !fighters.duel_allowed(a.0, a.0), "{team}");
            })
            .unwrap();
        app.world_mut()
            .run_system_once(move |kinds: Kinds, positions: Query<&mut Position>| {
                assert!(!may_attack(a.0, a.0, &kinds, &positions), "{team}");
            })
            .unwrap();
        let skill = strike(vec![SkillParam::FixedDamage(10), SkillParam::Burn { min: 10, max: 10, chance: 100 }]);
        hit(&mut app, a, a, 40, skill);
        app.world_mut().entity_mut(a.0).remove::<Client>();
        put(&mut app, a, PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(a.0), skill)));
        step(&mut app, 10);
        assert_eq!(hp(&app, a), 100, "{team}");
        assert!(app.world().get::<ActiveStatusEffects>(a.0).unwrap().bad_status.is_empty());
    }
}

#[test]
fn a_hit_already_under_way_is_lost_when_the_target_reaches_town_or_leaves() {
    for safe in [true, false] {
        let mut app = arena();
        app.add_systems(Update, crate::game::damage::handle_damage);
        let (a, _pa) = player(&mut app, 1, 1, field(0.));
        let (b, _pb) = player(&mut app, 2, 2, field(0.));
        hit(&mut app, a, b, 40, strike(vec![]));
        if safe {
            put(&mut app, b, jangan());
        } else {
            put(&mut app, b, FreePvp::default());
        }
        step(&mut app, 10);
        assert_eq!(hp(&app, b), 100);
    }
}

#[test]
fn damage_over_time_ends_with_the_fight_but_not_that_of_monsters() {
    for (change, expected) in [("none", 80), ("town", 90), ("off", 90), ("source gone", 90)] {
        let mut app = arena();
        app.add_systems(Update, tick_status_and_buffs);
        let (a, _pa) = player(&mut app, 1, 1, field(0.));
        let (b, _pb) = player(&mut app, 2, 2, field(0.));
        let mut status = ActiveStatusEffects::default();
        status.bad_status.apply(BadStatusType::Burn, 60_000, 10, 1, 1);
        status.note_player_source(1);
        put(&mut app, b, status);
        step(&mut app, 2_000);
        assert_eq!(hp(&app, b), 90);
        match change {
            "town" => put(&mut app, b, jangan()),
            "off" => put(&mut app, a, FreePvp::default()),
            "source gone" => {
                app.world_mut().despawn(a.0);
                app.insert_resource(EntityLookup::default());
            },
            _ => {},
        }
        step(&mut app, 2_000);
        assert_eq!(hp(&app, b), expected, "{change}");
        // It does not come back, and a monster's poison still works.
        put(&mut app, b, field(0.));
        let mut status = app.world_mut().get_mut::<ActiveStatusEffects>(b.0).unwrap();
        status.bad_status.apply(BadStatusType::Poison, 60_000, 5, 1, 99);
        step(&mut app, 2_000);
        assert_eq!(hp(&app, b), expected - if change == "none" { 15 } else { 5 }, "{change}");
    }
}

/// Quests, loot and titles compare the whole reference of the killer.
#[test]
fn a_monster_that_dies_of_damage_over_time_names_its_killer_in_full() {
    let mut app = arena();
    app.add_systems(Update, tick_status_and_buffs);
    let (hunter, _peer) = player(&mut app, 1, 0, field(0.));
    let prey = mob(&mut app, 2, field(0.));
    let mut status = ActiveStatusEffects::default();
    status.bad_status.apply(BadStatusType::Burn, 60_000, 100, 1, 1);
    put(&mut app, prey, status);
    step(&mut app, 2_000);
    let deaths = app.world_mut().resource_mut::<Messages<EntityDeath>>().drain().collect::<Vec<_>>();
    let [death] = deaths.as_slice() else { panic!("expected one death, got {}", deaths.len()) };
    assert!(death.died == prey && death.killer == Some(hunter));
}

#[test]
fn burn_details_precede_first_owner_mask_and_are_private() {
    use silkroad_protocol::world::{EntityBarUpdates, EntityBarsUpdate, PersonalStatus};
    let mut app = arena();
    app.add_systems(Update, tick_status_and_buffs);
    let (victim, own) = player(&mut app, 2, 2, field(0.));
    let (viewer, near) = player(&mut app, 3, 0, field(0.));
    see(&mut app, victim, &[viewer]);
    see(&mut app, viewer, &[victim]);
    let mut status = ActiveStatusEffects::default();
    status.bad_status.apply(BadStatusType::Burn, 6000, 100, 3, 99);
    put(&mut app, victim, status);
    let packets = |peer: &DetachedPeer| std::iter::from_fn(|| peer.sent()).filter_map(|p| {
        if let Some(info) = p.as_packet::<PersonalStatus>() {
            assert_eq!(info.effects, 8);
            assert_eq!(info.entries.len(), 1);
            assert_eq!(info.entries[0].duration_ticks, 60);
            assert_eq!(info.entries[0].elapsed_ticks, 1);
            return Some(0x30d2);
        }
        match p.as_packet::<EntityBarsUpdate>()?.updates {
            EntityBarUpdates::Status { effects: 8, .. } => Some(0x3057),
            _ => None,
        }
    }).collect::<Vec<_>>();
    step(&mut app, 100);
    assert_eq!(packets(&own), [0x30d2, 0x3057]);
    assert_eq!(packets(&near), [0x3057]);
    step(&mut app, 100);
    assert!(packets(&own).is_empty() && packets(&near).is_empty());

    // Same bit, new countdown. The owner's status table must be rebuilt.
    app.world_mut().get_mut::<ActiveStatusEffects>(victim.0).unwrap()
        .bad_status.apply(BadStatusType::Burn, 6000, 100, 3, 99);
    step(&mut app, 100);
    assert_eq!(packets(&own), [0x30d2, 0x3057]);
    assert_eq!(packets(&near), [0x3057]);
}

#[test]
fn overlapping_player_timers_keep_their_own_elapsed_time() {
    use silkroad_protocol::world::PersonalStatus;
    let mut app = arena();
    app.add_systems(Update, tick_status_and_buffs);
    let (victim, own) = player(&mut app, 2, 2, field(0.));
    let mut status = ActiveStatusEffects::default();
    status.bad_status.apply(BadStatusType::Frostbite, 8000, 0, 1, 99);
    put(&mut app, victim, status);
    let times = || std::iter::from_fn(|| own.sent()).filter_map(|packet| {
        let table = packet.as_packet::<PersonalStatus>()?;
        Some(table.entries.iter().map(|entry| (entry.duration_ticks, entry.elapsed_ticks)).collect::<Vec<_>>())
    }).collect::<Vec<_>>();
    step(&mut app, 1200);
    assert_eq!(times(), [vec![(80, 12)]]);
    app.world_mut().get_mut::<ActiveStatusEffects>(victim.0).unwrap()
        .bad_status.apply(BadStatusType::Freezing, 2000, 0, 1, 99);
    step(&mut app, 100);
    assert_eq!(times(), [vec![(20, 1), (80, 13)]]);
    step(&mut app, 1900);
    assert_eq!(times(), [vec![(80, 32)]]);
    step(&mut app, 4800);
    assert!(times().is_empty());
    assert!(app.world().get::<ActiveStatusEffects>(victim.0).unwrap().bad_status.is_empty());
}

/// Stun, bind, sleep and slow are effects of the same list as damage over time.
#[test]
fn control_effects_of_a_player_end_with_the_fight_and_the_clients_hear_it() {
    use crate::game::recovery::Recovery;
    use silkroad_protocol::world::{EntityBarUpdates, EntityBarsUpdate};
    let masks = |peer: &DetachedPeer| -> Vec<(u32, u32)> {
        std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| packet.as_packet::<EntityBarsUpdate>().cloned())
            .filter_map(|bars| match bars.updates {
                EntityBarUpdates::Status { effects, .. } => Some((bars.unique_id, effects)),
                _ => None,
            })
            .collect()
    };
    let ours = [BadStatusType::Stun, BadStatusType::Bind, BadStatusType::Sleep, BadStatusType::Dull];
    let changes = [
        "none", "victim in town", "source in town", "victim off", "source off", "same team", "victim teleports",
        "source teleports",
    ];
    for change in changes {
        let mut app = arena();
        app.add_systems(Update, tick_status_and_buffs);
        let (a, _pa) = player(&mut app, 1, 1, field(0.));
        let (b, own) = player(&mut app, 2, 2, field(0.));
        let (bystander, near) = player(&mut app, 3, 0, field(0.));
        see(&mut app, b, &[a, bystander]);
        see(&mut app, bystander, &[b]);
        let mut status = ActiveStatusEffects::default();
        for kind in ours {
            status.bad_status.apply(kind, 60_000, 0, 1, 1);
        }
        status.bad_status.apply(BadStatusType::Frostbite, 60_000, 0, 1, 99);
        status.note_player_source(1);
        put(&mut app, b, status);
        step(&mut app, 10);
        let all = ours.iter().fold(BadStatusType::Frostbite.bit(), |mask, kind| mask | kind.bit());
        assert_eq!((masks(&own), masks(&near)), (vec![(2, all)], vec![(2, all)]));
        match change {
            "victim in town" => put(&mut app, b, jangan()),
            "source in town" => put(&mut app, a, jangan()),
            "victim off" => put(&mut app, b, FreePvp::default()),
            "source off" => put(&mut app, a, FreePvp::default()),
            "same team" => put(&mut app, b, FreePvp::in_team(1)),
            "victim teleports" => put(&mut app, b, Recovery::for_test()),
            "source teleports" => put(&mut app, a, Recovery::for_test()),
            _ => {},
        }
        step(&mut app, 10);
        let goes_on = change == "none";
        let status = app.world().get::<ActiveStatusEffects>(b.0).unwrap();
        assert_eq!(status.is_action_blocked(), goes_on, "{change}");
        assert_eq!(status.player_sources.is_empty(), !goes_on, "{change}");
        assert!(status.bad_status.has(BadStatusType::Frostbite), "a monster's effect stays: {change}");
        // A travelling player gets no updates. Their client reloads, and the
        // others remove them, so nobody shows the old effects.
        let silent = goes_on || change == "victim teleports";
        let told = if silent { vec![] } else { vec![(2, BadStatusType::Frostbite.bit())] };
        assert_eq!((masks(&own), masks(&near)), (told.clone(), told), "{change}");
    }
}

#[test]
fn repeated_pulses_stop_when_the_fight_ends() {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::Duration(20_000), SkillParam::Interval(2_000)]);
    skill.id = "SKILL_EU_WARLOCK_TEST".into();
    let skill: &'static _ = Box::leak(Box::new(skill));
    for leaves in [false, true] {
        let mut app = arena();
        app.add_systems(Update, (pulses::tick, crate::game::damage::handle_damage).chain());
        let (a, _pa) = player(&mut app, 1, 1, field(0.));
        let (b, _pb) = player(&mut app, 2, 2, field(0.));
        hit(&mut app, a, b, 10, skill);
        step(&mut app, 10);
        step(&mut app, 2_000);
        assert_eq!(hp(&app, b), 80);
        if leaves {
            put(&mut app, b, FreePvp::default());
        }
        step(&mut app, 2_000);
        assert_eq!(hp(&app, b), if leaves { 80 } else { 70 });
    }
}

#[test]
fn swings_and_goals_follow_the_rule() {
    for (ours, here, theirs, there, allowed) in matchups() {
        let mut app = arena();
        app.add_systems(Update, action);
        let (a, _pa) = player(&mut app, 1, ours, here);
        let (b, _pb) = player(&mut app, 2, theirs, there);
        // Without a client the swing needs no weapon.
        for target in [a, b] {
            app.world_mut().entity_mut(target.0).remove::<Client>();
        }
        let skill = strike(vec![SkillParam::FixedDamage(10)]);
        put(&mut app, a, PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(b.0), skill)));
        step(&mut app, 10);
        let hits = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count();
        assert_eq!(hits, usize::from(allowed), "{ours} {theirs}");

        let mut app = arena();
        app.add_systems(Update, (apply_goal, run_transitions).chain());
        let (a, _pa) = player(&mut app, 1, ours, here);
        let (b, _pb) = player(&mut app, 2, theirs, there);
        for goal in [AgentGoal::attacking_with(b.0, skill), AgentGoal::casting(b.0, skill)] {
            let debuff = matches!(goal, AgentGoal::Casting(_));
            app.world_mut().get_mut::<GoalTracker>(a.0).unwrap().switch_goal(goal);
            put(&mut app, a, Idle);
            step(&mut app, 10);
            let sent = app.world_mut().resource_mut::<Messages<PlayerInputEvent<PerformAction>>>().drain().count();
            assert_eq!(sent, usize::from(allowed && debuff), "{ours} {theirs}");
            if !debuff {
                assert_eq!(app.world().entity(a.0).contains::<PerformingSkill>(), allowed);
                app.world_mut().entity_mut(a.0).remove::<PerformingSkill>();
            }
        }
    }
}

#[test]
fn area_hits_add_opponents_and_spare_the_party_and_everyone_else() {
    let mut app = arena();
    app.add_systems(Update, action);
    let mut peers = Vec::new();
    let mut join = |app: &mut App, uid, team| {
        let (reference, peer) = player(app, uid, team, field(uid as f32));
        peers.push(peer);
        reference
    };
    let [a, foe, friend, neutral, ally] =
        [(1, 1), (2, 2), (3, 2), (4, 0), (5, 1)].map(|(uid, team)| join(&mut app, uid, team));
    let monster = mob(&mut app, 6, field(6.));
    let pet = body(&mut app, 7, field(7.));
    app.insert_resource(Parties::for_test(&[a.0, friend.0], 0));
    see(&mut app, a, &[foe, friend, neutral, ally, monster, pet]);
    let skill = strike(vec![
        SkillParam::FixedDamage(10),
        SkillParam::AOE { origin: 1, area_type: 2, area_size: 100, unknown_type: 10, val1: 0, val2: 0 },
    ]);
    let mut bag = crate::comp::inventory::PlayerInventory::for_test(20);
    bag.exchange_held = false;
    put(&mut app, a, bag);
    let mut swing = |target: EntityReference| {
        put(&mut app, a, PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(target.0), skill)));
        step(&mut app, 5_000);
        let mut victims: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<DamageReceiveEvent>>()
            .drain()
            .map(|event| event.target.1.unique_id)
            .collect();
        victims.sort();
        victims
    };
    // The test world has no walkable ground, so an area reaches only its main target.
    assert_eq!(swing(monster), [6]);
    assert_eq!(swing(foe), [2]);
    app.world_mut()
        .run_system_once(move |fighters: Fighters| {
            let spared = [friend, neutral, ally, pet];
            assert!(fighters.splash_allowed(a.0, foe.0));
            assert!(spared.iter().all(|other| !fighters.splash_allowed(a.0, other.0)));
        })
        .unwrap();
}

/// Two groups at the same spot of a map, each in its own copy.
#[test]
fn nobody_reaches_into_another_copy_of_the_map() {
    use crate::comp::pos::Copied;
    let copy = |number| {
        let number = std::num::NonZeroU32::new(number).unwrap();
        field(0.).inside(Copied::new(number, jangan().position()))
    };
    let skill = strike(vec![]);
    for (theirs, reached) in [(copy(1), true), (copy(2), false), (field(0.), false)] {
        let mut app = arena();
        app.add_systems(Update, (apply_goal, run_transitions).chain());
        let (a, _pa) = player(&mut app, 1, 0, copy(1));
        let monster = mob(&mut app, 2, theirs);
        for goal in [AgentGoal::attacking_with(monster.0, skill), AgentGoal::casting(monster.0, skill)] {
            let debuff = matches!(goal, AgentGoal::Casting(_));
            app.world_mut().get_mut::<GoalTracker>(a.0).unwrap().switch_goal(goal);
            put(&mut app, a, Idle);
            step(&mut app, 10);
            let sent = app.world_mut().resource_mut::<Messages<PlayerInputEvent<PerformAction>>>().drain().count();
            assert_eq!(sent, usize::from(reached && debuff));
            if !debuff {
                assert_eq!(app.world().entity(a.0).contains::<PerformingSkill>(), reached);
                app.world_mut().entity_mut(a.0).remove::<PerformingSkill>();
            }
            if !reached {
                assert!(!app.world().get::<GoalTracker>(a.0).unwrap().has_goal(), "nobody walks towards it");
            }
        }
        // Players never fight in a copy, whatever their capes and contests are.
        let (b, _pb) = player(&mut app, 3, 1, copy(1));
        let (foe, _pf) = player(&mut app, 4, 2, theirs);
        app.world_mut()
            .run_system_once(move |fighters: Fighters| {
                assert!(!fighters.allowed(b.0, foe.0) && !fighters.splash_allowed(b.0, foe.0));
            })
            .unwrap();
        app.world_mut()
            .run_system_once(move |kinds: Kinds, positions: Query<&mut Position>| {
                assert!(!may_attack(b.0, foe.0, &kinds, &positions));
                assert_eq!(may_attack(b.0, monster.0, &kinds, &positions), reached);
            })
            .unwrap();
    }
}

fn in_copy(number: u32, x: f32) -> Position {
    let number = std::num::NonZeroU32::new(number).unwrap();
    field(x).inside(crate::comp::pos::Copied::new(number, jangan().position()))
}

/// A guild war, a robbery and every other contest stop at the dungeon.
#[test]
fn no_contest_allows_a_fight_in_a_copy() {
    use crate::game::contest::Side;
    use ContestKind::*;
    // The open world first, to show that the contest itself allows the fight.
    for (a_at, b_at, allowed) in [
        (field(0.), field(0.), true),
        (in_copy(1, 0.), in_copy(1, 0.), false),
        (in_copy(1, 0.), in_copy(2, 0.), false),
        (in_copy(1, 0.), field(0.), false),
        (field(0.), in_copy(1, 0.), false),
    ] {
        for kind in [GuildWar, Job, Arena, Flag, Fortress] {
            let mut app = arena();
            let [(a, _pa), (b, _pb)] = [(1, a_at), (2, b_at)].map(|(uid, at)| player(&mut app, uid, 0, at));
            for (one, side) in [(a, 1), (b, 2)] {
                let mut contests = Contests::default();
                contests.join(Side { kind, id: 1, side });
                put(&mut app, one, contests);
            }
            let cart = body(&mut app, 3, b_at);
            put(&mut app, cart, Cart { owner: b.0, in_town: crate::game::companions::raid::in_town(&b_at, Some(&b_at)) });
            app.world_mut()
                .run_system_once(move |fighters: Fighters| {
                    assert_eq!(fighters.allowed(a.0, b.0), allowed, "{kind:?}");
                    assert_eq!(fighters.splash_allowed(a.0, b.0), allowed, "{kind:?}");
                    assert_eq!(fighters.allowed(a.0, cart.0), allowed && kind == Job, "{kind:?}");
                })
                .unwrap();
            app.world_mut()
                .run_system_once(move |kinds: Kinds, positions: Query<&mut Position>| {
                    assert_eq!(may_attack(a.0, b.0, &kinds, &positions), allowed, "{kind:?}");
                    assert_eq!(may_attack(a.0, cart.0, &kinds, &positions), allowed && kind == Job, "{kind:?}");
                })
                .unwrap();
        }
    }
}

#[test]
fn area_damage_stays_in_its_copy() {
    let mut app = arena();
    app.insert_resource(Navmesh::flat_for_test(field(0.).position().region())).add_systems(Update, action);
    let (a, _pa) = player(&mut app, 1, 0, in_copy(1, 0.));
    let places = [in_copy(1, 2.), in_copy(1, 3.), in_copy(2, 3.), field(3.)];
    let [main, near, other, outside] = std::array::from_fn(|index| mob(&mut app, 2 + index as u32, places[index]));
    // Even if sight were wrong, the area itself keeps to the copy.
    see(&mut app, a, &[main, near, other, outside]);
    let mut bag = crate::comp::inventory::PlayerInventory::for_test(20);
    bag.exchange_held = false;
    put(&mut app, a, bag);
    let skill = strike(vec![
        SkillParam::FixedDamage(10),
        SkillParam::AOE { origin: 1, area_type: 2, area_size: 100, unknown_type: 10, val1: 0, val2: 0 },
    ]);
    put(&mut app, a, PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(main.0), skill)));
    step(&mut app, 5_000);
    let mut hits = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>();
    let mut victims: Vec<_> = hits.drain().map(|event| event.target.1.unique_id).collect();
    victims.sort();
    assert_eq!(victims, [2, 3]);
}

#[test]
fn damage_over_time_ends_at_the_border_of_a_copy() {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::Duration(20_000), SkillParam::Interval(2_000)]);
    skill.id = "SKILL_EU_WARLOCK_TEST".into();
    let skill: &'static _ = Box::leak(Box::new(skill));
    for leaves in [false, true] {
        let mut app = arena();
        app.add_systems(Update, (pulses::tick, crate::game::damage::handle_damage).chain());
        let (a, _pa) = player(&mut app, 1, 0, in_copy(1, 0.));
        let monster = mob(&mut app, 2, in_copy(1, 0.));
        hit(&mut app, a, monster, 10, skill);
        step(&mut app, 10);
        if leaves {
            put(&mut app, a, field(0.));
        }
        step(&mut app, 2_000);
        assert_eq!(hp(&app, monster), if leaves { 90 } else { 80 });
    }
}

fn in_arena(app: &mut App, uid: u32, team: u8, side: u64) -> (EntityReference, DetachedPeer) {
    let (player, peer) = player(app, uid, team, field(uid as f32));
    let mut contests = Contests::default();
    contests.join(Side { kind: ContestKind::Arena, id: 1, side });
    // A war of two guilds reaches into the arena.
    contests.join(Side { kind: ContestKind::GuildWar, id: 1, side: uid.into() });
    put(app, player, (Contestant::for_test(jangan()), contests));
    (player, peer)
}

#[test]
fn in_an_arena_only_the_match_decides_and_no_cape_counts() {
    let mut app = arena();
    let ((a, _pa), (b, _pb), (c, _pc)) = (in_arena(&mut app, 1, 1, 0), in_arena(&mut app, 2, 2, 0), in_arena(&mut app, 3, 0, 1));
    let (outsider, _po) = player(&mut app, 4, 3, field(4.));
    let check = move |fighters: Fighters| {
        for (one, other, expected) in [(a, b, false), (a, c, true), (b, c, true), (a, outsider, false), (outsider, a, false)] {
            // Attacks, damage over time and area skills ask one of these.
            let answers = [
                fighters.allowed(one.0, other.0),
                fighters.duel_allowed(one.0, other.0),
                fighters.splash_allowed(one.0, other.0),
            ];
            assert_eq!(answers, [expected; 3], "{} {}", one.1.unique_id, other.1.unique_id);
        }
    };
    app.world_mut().run_system_once(check).unwrap();
    app.world_mut()
        .run_system_once(move |kinds: Kinds, positions: Query<&mut Position>| {
            assert!(!may_attack(a.0, b.0, &kinds, &positions) && may_attack(a.0, c.0, &kinds, &positions));
        })
        .unwrap();
    // Before the start and between two rounds nobody is an opponent.
    for player in [a, c] {
        app.world_mut().get_mut::<Contests>(player.0).unwrap().leave_all(ContestKind::Arena);
    }
    put(&mut app, c, FreePvp::in_team(2));
    app.world_mut().run_system_once(move |fighters: Fighters| assert!(!fighters.allowed(a.0, c.0))).unwrap();
}

#[test]
fn damage_in_an_arena_ends_with_the_match_whatever_the_capes_say() {
    let mut app = arena();
    app.add_systems(Update, (crate::game::damage::handle_damage, tick_status_and_buffs).chain());
    let ((a, _pa), (b, _pb), (c, _pc)) = (in_arena(&mut app, 1, 1, 0), in_arena(&mut app, 2, 2, 0), in_arena(&mut app, 3, 2, 1));
    for target in [b, c] {
        let mut status = ActiveStatusEffects::default();
        status.bad_status.apply(BadStatusType::Burn, 60_000, 10, 1, 1);
        status.note_player_source(1);
        put(&mut app, target, status);
        hit(&mut app, a, target, 30, strike(vec![SkillParam::FixedDamage(10)]));
    }
    step(&mut app, 2_000);
    assert_eq!((hp(&app, b), hp(&app, c)), (100, 60), "a team mate and an opponent");
    app.world_mut().get_mut::<Contests>(c.0).unwrap().leave_all(ContestKind::Arena);
    hit(&mut app, a, c, 30, strike(vec![SkillParam::FixedDamage(10)]));
    step(&mut app, 2_000);
    assert_eq!(hp(&app, c), 60);
}

#[test]
fn nobody_puts_on_a_cape_in_an_arena() {
    let mut app = arena();
    let (a, peer) = in_arena(&mut app, 1, 0, 0);
    while peer.sent().is_some() {}
    ask(&mut app, a, 2);
    step(&mut app, 10);
    let answer = peer.sent().unwrap();
    let refused = FreePvpReply::Failure { error: FreePvpReply::CANNOT_ENTER };
    assert_eq!(answer.as_packet::<FreePvpReply>(), Some(&refused));
    step(&mut app, 60_000);
    assert_eq!(team(&app, a), 0);
}

#[test]
fn party_members_can_still_choose_to_fight_each_other() {
    let mut app = arena();
    let (a, _pa) = player(&mut app, 1, 1, field(0.));
    let (b, _pb) = player(&mut app, 2, 2, field(0.));
    app.insert_resource(Parties::for_test(&[a.0, b.0], 0));
    app.world_mut()
        .run_system_once(move |fighters: Fighters| {
            assert!(fighters.allowed(a.0, b.0) && !fighters.splash_allowed(a.0, b.0));
            assert!(!fighters.duel_allowed(a.0, a.0));
        })
        .unwrap();
}

#[test]
fn players_cannot_hurt_a_pet_but_monsters_still_hurt_players() {
    let mut app = arena();
    app.add_systems(Update, crate::game::damage::handle_damage);
    let (a, _pa) = player(&mut app, 1, 1, field(0.));
    let monster = mob(&mut app, 2, field(0.));
    let pet = body(&mut app, 3, field(0.));
    let skill = strike(vec![]);
    hit(&mut app, a, pet, 30, skill);
    hit(&mut app, a, monster, 30, skill);
    step(&mut app, 10);
    assert_eq!((hp(&app, pet), hp(&app, monster), hp(&app, a)), (100, 70, 100));
    hit(&mut app, monster, a, 30, skill);
    step(&mut app, 10);
    assert_eq!(hp(&app, a), 70);
}

/// A trade or a stall gives no protection by itself. A stall is safe because it stands in a town.
#[test]
fn a_held_bag_does_not_stop_a_fight() {
    let mut app = arena();
    app.add_systems(Update, crate::game::damage::handle_damage);
    let (a, _pa) = player(&mut app, 1, 1, field(0.));
    let (trader, _pb) = player(&mut app, 2, 2, field(0.));
    let (seller, _pc) = player(&mut app, 3, 2, jangan());
    for (target, market) in [(trader, false), (seller, true)] {
        let mut bag = crate::comp::inventory::PlayerInventory::for_test(20);
        (bag.exchange_held, bag.market_held) = (!market, market);
        put(&mut app, target, bag);
        hit(&mut app, a, target, 200, strike(vec![]));
    }
    step(&mut app, 10);
    assert_eq!((hp(&app, trader), hp(&app, seller)), (0, 100));
}

#[test]
fn capes_match_the_teams_of_the_request() {
    let capes = [PvpCape::None, PvpCape::Red, PvpCape::Gray, PvpCape::Blue, PvpCape::White, PvpCape::Yellow];
    for (team, cape) in (0..).zip(capes) {
        assert_eq!(FreePvp::in_team(team).cape(), cape);
    }
}

#[test]
fn an_attack_request_follows_the_same_rule() {
    let mut app = arena();
    let (a, _pa) = player(&mut app, 1, 1, field(0.));
    let (foe, _pb) = player(&mut app, 2, 2, field(0.));
    let (neutral, _pc) = player(&mut app, 3, 0, field(0.));
    let (sheltered, _pd) = player(&mut app, 4, 2, jangan());
    let monster = mob(&mut app, 5, field(0.));
    let pet = body(&mut app, 6, field(0.));
    app.world_mut()
        .run_system_once(move |kinds: Kinds, positions: Query<&mut Position>| {
            let may = |target: EntityReference| may_attack(a.0, target.0, &kinds, &positions);
            assert!(may(foe) && may(monster));
            assert!(!may(neutral) && !may(sheltered) && !may(pet));
            assert!(!may_attack(neutral.0, foe.0, &kinds, &positions));
            assert!(!may_attack(a.0, Entity::PLACEHOLDER, &kinds, &positions));
        })
        .unwrap();
}

/// Both pet systems send their hits with this origin and the owner as source.
#[test]
fn a_pet_never_hurts_a_player_even_between_teams() {
    let mut app = arena();
    app.add_systems(Update, crate::game::damage::handle_damage);
    let (a, _) = player(&mut app, 1, 1, field(0.));
    let (foe, _) = player(&mut app, 2, 2, field(10.));
    let monster = mob(&mut app, 3, field(10.));
    let skill = strike(vec![]);
    let mut bite = |target: EntityReference, origin| {
        app.world_mut().write_message(DamageReceiveEvent {
            primary: target,
            source: a,
            target,
            attack: SkillDefinition { origin, skill, instance: 1, prepared: false },
            hits: vec![DamageHitInstance {
                amount: 30,
                is_crit: false,
                is_blocked: false,
                is_knockdown: false,
                is_knockback: false,
            }],
            threat_pct: 100,
        });
        step(&mut app, 10);
        hp(&app, target)
    };
    use crate::event::DamageOrigin::{Companion, Direct};
    assert_eq!(bite(foe, Companion(77)), 100);
    assert_eq!(bite(monster, Companion(77)), 70);
    assert_eq!(bite(foe, Direct), 70, "the owner may");
}

#[test]
fn a_blow_reaches_the_wing_of_a_gate() {
    use crate::game::contest::ContestKind;
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
    (skill.ref_id, skill.requires_target, skill.target, skill.range) = (1, true, TargetOption::ENEMY_MONSTER, 20);
    (skill.timings.duration, skill.consumed_mp) = (0, 0);
    let skill: &'static RefSkillData = Box::leak(Box::new(skill));
    let at_the_gate = |ahead: f32| {
        let mut app = arena();
        app.add_systems(Update, (apply_goal, run_transitions).chain());
        let gate = crate::game::fortress::structures::raise_for_test(app.world_mut(), 6, 141, 50);
        let centre = *app.world().get::<Position>(gate).unwrap();
        // The wings of this gate lie along z.
        let place = GlobalPosition(centre.position().0 + cgmath::Vector3::new(ahead, 0., 65.));
        let (attacker, _peer) = player(&mut app, 1, 0, Position::new(place, Heading(0.)));
        let mut contests = Contests::default();
        contests.join(Side { kind: ContestKind::Fortress, id: 6, side: 9 });
        put(&mut app, attacker, contests);
        app.world_mut().get_mut::<GoalTracker>(attacker.0).unwrap().switch_goal(AgentGoal::attacking_with(gate, skill));
        step(&mut app, 10);
        (app, attacker.0, gate, place)
    };
    let (mut app, attacker, gate, _) = at_the_gate(40.);
    assert!(app.world().entity(attacker).contains::<PerformingSkill>());
    // Without a client the swing needs no weapon.
    app.world_mut().entity_mut(attacker).remove::<Client>();
    let mut swing = Schedule::default();
    swing.add_systems(action);
    swing.run(app.world_mut());
    let hits: Vec<_> = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().collect();
    assert_eq!(hits.iter().map(|hit| hit.target.0).collect::<Vec<_>>(), [gate]);

    // From farther away the attacker walks straight to the wing, not to the centre.
    let (app, attacker, _, place) = at_the_gate(150.);
    let Some(Moving { parameter: MovementTarget::Location(goal), .. }) = app.world().get::<Moving>(attacker) else {
        panic!("not on the way")
    };
    assert!((goal.0.z - place.0.z).abs() < 1. && goal.0.x < place.0.x - 50., "{:?} from {:?}", goal.0, place.0);
}

#[test]
fn a_player_in_the_look_of_a_monster_strikes_a_gate_for_its_side() {
    use crate::game::{contest::ContestKind, disguise, fortress::structures};
    let blow = |ref_id| {
        let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
        (skill.ref_id, skill.requires_target, skill.target, skill.range) = (ref_id, true, TargetOption::ENEMY_MONSTER, 20);
        (skill.timings.duration, skill.consumed_mp) = (0, 0);
        &*Box::leak(Box::new(skill))
    };
    // The ordinary blow of an attacker, one of a defender and a skill.
    for (side, skill, lands) in [(9, 1, true), (0, 1, false), (9, 77, false)] {
        let mut app = arena();
        app.add_systems(Update, action);
        let gate = structures::raise_for_test(app.world_mut(), 6, 141, 50);
        let place = app.world().get::<Position>(gate).unwrap().position().0 + cgmath::Vector3::new(25., 0., 0.);
        let (attacker, _peer) = player(&mut app, 1, 0, Position::new(GlobalPosition(place), Heading(0.)));
        let mut contests = Contests::default();
        contests.join(Side { kind: ContestKind::Fortress, id: 6, side });
        put(&mut app, attacker, (contests, disguise::monster_for_test()));
        // Without a client the swing needs no weapon.
        app.world_mut().entity_mut(attacker.0).remove::<Client>();
        put(&mut app, attacker, PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(gate), blow(skill))));
        step(&mut app, 10);
        let hits = app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count();
        assert_eq!(hits, usize::from(lands), "{side} {skill}");
    }
}

/// The spawn holds the seconds that are left, so the bar ends at the same time for everybody.
#[test]
fn a_late_viewer_sees_the_rest_of_the_countdown() {
    use crate::game::visibility::player_visibility_update;
    use silkroad_protocol::spawn::{EntityTypeSpawnData, GroupEntitySpawnData, GroupSpawnDataContent};
    let mut app = arena();
    app.init_resource::<crate::chat::guild_extras::Plates>().init_resource::<crate::chat::guild::Directory>();
    let (fighter, _peer) = player(&mut app, 1, 0, field(0.));
    let mut seen = |app: &mut App, uid| {
        let (viewer, peer) = player(app, uid, 0, field(10.));
        app.world_mut().get_mut::<Visibility>(viewer.0).unwrap().added_entities.push(fighter);
        app.world_mut().run_system_once(player_visibility_update).unwrap();
        std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| packet.into_packet::<GroupEntitySpawnData>().ok())
            .flat_map(|group| group.content)
            .find_map(|content| match content {
                GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Character { unknown_8a4, .. } } => Some(unknown_8a4),
                _ => None,
            })
            .expect("a spawn")
    };
    let ask = |app: &mut App, team| {
        app.world_mut().write_message(PlayerInputEvent::new(fighter.0, FreePvpRequest { team }));
        step(app, 0);
    };
    assert_eq!(seen(&mut app, 2), 0);
    ask(&mut app, 1);
    assert_eq!(seen(&mut app, 3), COUNTDOWN_SECS);
    step(&mut app, 3_500);
    assert_eq!(seen(&mut app, 4), 7);
    step(&mut app, 7_000);
    assert_eq!(seen(&mut app, 5), 0);
    ask(&mut app, 0);
    ask(&mut app, 0);
    assert_eq!(seen(&mut app, 6), 0, "taken back");
}

#[test]
fn arrival_protection_blocks_both_directions_until_five_seconds_after_loading() {
    use crate::game::arrival::{self, Untouchable};
    use silkroad_protocol::world::{BodyState, EntityUpdateState, UpdatedState};

    let mut app = arena();
    app.init_resource::<Time<Real>>()
        .add_systems(PreUpdate, arrival::expire)
        .add_systems(PostUpdate, arrival::protect.before(crate::sync::synchronize_updates))
        .add_systems(Update, crate::game::damage::handle_damage);
    let (a, peer) = player(&mut app, 1, 1, field(0.));
    let (b, _) = player(&mut app, 2, 2, field(2.));
    let monster = mob(&mut app, 3, field(5.));
    for target in [a, b] {
        put(&mut app, target, crate::comp::inventory::PlayerInventory::for_test(20));
    }
    let advance = |app: &mut App, ms: u64| {
        app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_millis(ms));
        step(app, ms);
    };
    let states = || std::iter::from_fn(|| peer.sent()).filter_map(|p| match p.as_packet::<EntityUpdateState>() {
        Some(EntityUpdateState { unique_id: 1, update: UpdatedState::Body(body) }) => Some(*body),
        _ => None,
    }).collect::<Vec<_>>();
    advance(&mut app, 1);
    assert!(!app.world().entity(a.0).contains::<Untouchable>(), "ordinary login");
    put(&mut app, a, Recovery::for_test());
    advance(&mut app, 12_000);
    app.world_mut().entity_mut(a.0).remove::<Recovery>();
    advance(&mut app, 1);
    assert_eq!(states(), [BodyState::Untouchable]);
    let skill = strike(vec![]);
    let hits = |app: &mut App| {
        for (from, to) in [(a, b), (b, a), (monster, a), (a, monster)] {
            hit(app, from, to, 10, skill);
        }
    };
    hits(&mut app);
    advance(&mut app, 4999);
    assert_eq!([a, b, monster].map(|target| hp(&app, target)), [100, 100, 100]);
    hits(&mut app);
    advance(&mut app, 1);
    assert_eq!(states(), [BodyState::None]);
    assert_eq!([a, b, monster].map(|target| hp(&app, target)), [80, 90, 90]);

    // Standing up without a load starts a new window. A second trip resets it.
    put(&mut app, a, Dead);
    advance(&mut app, 1);
    app.world_mut().entity_mut(a.0).remove::<Dead>();
    advance(&mut app, 1);
    assert_eq!(states(), [BodyState::Untouchable]);
    advance(&mut app, 4000);
    put(&mut app, a, Recovery::for_test());
    advance(&mut app, 1);
    app.world_mut().entity_mut(a.0).remove::<Recovery>();
    advance(&mut app, 1);
    advance(&mut app, 4999);
    assert!(app.world().entity(a.0).contains::<Untouchable>());
    advance(&mut app, 1);
    assert!(!app.world().entity(a.0).contains::<Untouchable>());
}
