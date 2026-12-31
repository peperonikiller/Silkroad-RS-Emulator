//! Two and three viewers around one hidden player, over whole frames: what
//! their clients are told, whom they can aim at, and what ends hiding.
use super::*;
use crate::agent::component::{Agent, AgentGoalReachedEvent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker, apply_goal};
use crate::agent::state::*;
use crate::agent::system::{action, movement};
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::net::Client;
use crate::comp::skill::SkillBook;
use crate::comp::{Mana, damage::DamageReceiver, exp::Leveled, exp::SP, gold::GoldPouch, player::Buffed};
use crate::config::GameConfig;
use crate::event::{DamageHitInstance, EntityDeath, SkillDefinition};
use crate::ext::{DbPool, Navmesh};
use crate::game::free_pvp::FreePvp;
use crate::game::player_activity::{PlayerActivity, update_player_activity};
use crate::game::status::{sync_run_speed, tests::dummy_skill, tick_status_and_buffs};
use crate::game::target::{Target, deselect_despawned, player_update_target};
use crate::game::visibility::{player_visibility_update, visibility_update};
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationPlugin, SynchronizationStage};
use crate::tasks::TaskCreator;
use crate::world::{EntityLookup, WorldData, packed_test_items};
use silkroad_data::skilldata::{SkillType, TargetOption};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{GlobalPosition, Heading, Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::chat::{ChatMessage, ChatTarget, ChatUpdate};
use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction, PerformActionResponse};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::movement::{ChangeSpeed, EntityMovementInterrupt, PlayerMovementResponse};
use silkroad_protocol::spawn::*;
use silkroad_protocol::world::*;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::Duration;

#[path = "two_player_skill_tests.rs"]
mod two_players;

/// Easy to find in the text of a packet.
const ROGUE: u32 = 9_000_001;

struct World_ {
    app: App,
    _runtime: Arc<tokio::runtime::Runtime>,
}

struct Person {
    entity: Entity,
    peer: DetachedPeer,
}

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn world() -> World_ {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let pool = {
        let _guard = runtime.enter();
        // Nothing listens there. The test must not reach a database.
        sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1))
    };
    let mut config = GameConfig::default();
    config.systems.free_pvp = true;
    let mut app = App::new();
    app.insert_resource(config)
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<EntityLookup>()
        .init_resource::<PlayerActivity>()
        .init_resource::<crate::chat::guild_extras::Plates>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<Parties>()
        .init_resource::<Exchanges>()
        .init_resource::<crate::game::companions::Companions>()
        .init_resource::<crate::game::pulses::Pulses>()
        .init_resource::<crate::game::revival::Offers>()
        .init_resource::<crate::game::inventory::checkout::Pending>()
        .init_resource::<crate::persistence::ProgressionWrites>()
        .init_resource::<crate::persistence::VitalWrites>()
        .init_resource::<crate::ext::EntityIdPool>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<EntityDeath>()
        .add_message::<crate::game::exp::LevelUpEvent>()
        .add_message::<PlayerInputEvent<PerformAction>>()
        .add_message::<PlayerInputEvent<ChatMessage>>()
        .add_message::<PlayerInputEvent<TargetEntity>>()
        .add_message::<PlayerInputEvent<UnTargetEntity>>()
        .add_message::<PlayerInputEvent<NpcTalkRequest>>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .configure_sets(Update, (AgentSet::Transition, AgentSet::Execute).chain())
        .add_plugins(SynchronizationPlugin)
        .add_systems(PreUpdate, update_player_activity)
        .add_systems(Update, (
            (super::super::inventory::handle_item_use_input, super::super::action::handle_action, player_update_target,
                deselect_despawned, super::super::movement::movement_monster)
                .chain().before(AgentSet::Transition),
            (apply_goal, run_transitions).chain().in_set(AgentSet::Transition),
            (crate::game::toggles::run, crate::game::links::run, tick_status_and_buffs).chain().before(AgentSet::Execute),
            (movement, action).in_set(AgentSet::Execute),
            super::super::damage::handle_damage.after(AgentSet::Execute),
            super::super::damage::attack_player.after(super::super::damage::handle_damage),
            visibility_update,
        ))
        .add_systems(PostUpdate, (player_visibility_update, sync_run_speed).before(SynchronizationStage::Distribution));
    #[cfg(feature = "riding-horses")]
    app.init_resource::<super::super::mounts::Rides>();
    crate::chat::install_for_test(&mut app);
    install(&mut app);
    super::super::hostility::install(&mut app);
    super::super::ground::install(&mut app);
    super::super::trace::install(&mut app);
    super::super::disguise::install(&mut app);
    World_ { app, _runtime: runtime }
}

impl World_ {
    fn step(&mut self, ms: u64) {
        self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        self.app.update();
    }

    fn body(&mut self, uid: u32, x: f32) -> Entity {
        let entity = self.app.world_mut().spawn((
            (GameEntity { unique_id: uid, ref_id: 1907 }, at(x), Health::new(1000), Mana::with_max(1000)),
            (GoalTracker::default(), AgentStateQueue::default(), Agent::default(), MovementState::default_player(), Idle),
            (ActiveStatusEffects::default(), DamageReceiver::default(), Visibility::with_radius(500.)),
        )).id();
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        entity
    }

    fn join(&mut self, uid: u32, x: f32) -> Person {
        let entity = self.body(uid, x);
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("P{uid}"));
        player.user.id = uid as i32;
        player.character.id = uid;
        player.character.state = SpawningState::Finished;
        self.app.world_mut().entity_mut(entity).insert((
            Client(connection), player, FreePvp::in_team((uid % 5) as u8 + 1),
            Leveled::new(100, 100), PlayerInventory::for_test(45), GoldPouch::new(0), SP::new(0), Buffed::default(),
        ));
        Person { entity, peer }
    }

    fn mob(&mut self, uid: u32, x: f32) -> Entity {
        let entity = self.body(uid, x);
        let mut stroll = RandomStroll::new(at(x).location(), 500., 1..2);
        stroll.leash = 500.;
        stroll.sight = 300.;
        let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        self.app.world_mut().entity_mut(entity).insert((monster, stroll));
        entity
    }

    fn status(&mut self, who: Entity) -> Mut<'_, ActiveStatusEffects> {
        self.app.world_mut().get_mut::<ActiveStatusEffects>(who).unwrap()
    }

    /// Puts the buff of this skill on somebody, as a finished cast does.
    fn buff(&mut self, who: Entity, skill: &RefSkillData, token: u32) {
        let mut buff = build_skill_buff(skill, token, 100, 100);
        (buff.skill_id, buff.group_id) = (token, token);
        let uid = self.app.world().get::<GameEntity>(who).unwrap().unique_id;
        self.app.world_mut().resource_scope(|world, collector: Mut<SynchronizationCollector>| {
            let mut status = world.get_mut::<ActiveStatusEffects>(who).unwrap();
            super::super::action::apply_buff(who, uid, &mut status, buff, &collector);
        });
    }

    fn act(&mut self, who: &Person, action: DoActionType) {
        self.app.world_mut().write_message(PlayerInputEvent::new(who.entity, PerformAction::Do(action)));
    }

    fn sees(&self, viewer: Entity, other: Entity) -> bool {
        self.app.world().get::<Visibility>(viewer).unwrap().entities_in_radius.iter().any(|seen| seen.0 == other)
    }

    fn hidden(&self, who: Entity) -> bool {
        self.app.world().entity(who).contains::<Hidden>()
    }

    fn hit(&mut self, source: Entity, target: Entity, amount: u32) {
        self.hit_with(source, target, amount, strike());
    }

    fn hit_with(&mut self, source: Entity, target: Entity, amount: u32, skill: &'static RefSkillData) {
        self.hit_from(source, target, amount, skill, DamageOrigin::Direct);
    }

    fn hit_from(&mut self, source: Entity, target: Entity, amount: u32, skill: &'static RefSkillData, origin: DamageOrigin) {
        let reference = |app: &App, entity| EntityReference(entity, *app.world().get::<GameEntity>(entity).unwrap());
        let (source, target) = (reference(&self.app, source), reference(&self.app, target));
        self.app.world_mut().write_message(DamageReceiveEvent {
            primary: target, source, target, threat_pct: 100,
            attack: SkillDefinition { origin, skill, instance: 1, prepared: false },
            hits: vec![DamageHitInstance {
                amount, is_crit: false, is_blocked: amount == 0, is_knockdown: false, is_knockback: false,
            }],
        });
    }
}

fn hide(kind: u8, level: u8) -> RefSkillData {
    dummy_skill(SkillType::Action, vec![
        SkillParam::Duration(60_000),
        SkillParam::Invisible { kind, level, unknown: 50 },
        SkillParam::GetValue(LONGER.into()),
        SkillParam::GetValue(FASTER.into()),
    ])
}

fn detection(tag: &str, kinds: u32, level: u32, radius: u16, count: u8) -> RefSkillData {
    dummy_skill(SkillType::Action, vec![
        SkillParam::Duration(15_000),
        SkillParam::Extension { tag: tag.into(), values: vec![kinds, level] },
        SkillParam::AOE { origin: 1, area_type: 1, area_size: radius, unknown_type: count, val1: 0, val2: 26 },
    ])
}

fn shop() -> StallBanner {
    StallBanner(silkroad_protocol::stall::StallSign { title: "Shop".into(), decoration: 0 })
}

fn strike() -> &'static RefSkillData {
    swing(0)
}

fn swing(windup: u32) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(10)]);
    skill.requires_target = true;
    skill.target = TargetOption::ENEMY_MONSTER | TargetOption::ENEMY_PLAYER;
    skill.range = 300;
    skill.timings.duration = 0;
    skill.consumed_mp = 0;
    skill.timings.preparation_time = windup;
    // Only learned skills are announced before their release.
    skill.mastery = std::num::NonZeroU16::new(257).filter(|_| windup > 0);
    Box::leak(Box::new(skill))
}

/// Every packet as text. An unknown kind fails the test, so nothing slips by.
fn told(peer: &DetachedPeer) -> Vec<String> {
    macro_rules! text {
        ($packet:ident: $($kind:ty),* $(,)?) => {
            $(if let Some(known) = $packet.as_packet::<$kind>() { return format!("{known:?}"); })*
        };
    }
    std::iter::from_fn(|| peer.sent()).map(|packet| {
        text!(packet: GroupEntitySpawnStart, GroupEntitySpawnData, GroupEntitySpawnEnd, EntityUpdateState,
            EntityBarsUpdate, silkroad_protocol::world::PersonalStatus, BuffAdded, SingleBuffRemoved, ChangeSpeed, PlayerMovementResponse,
            EntityMovementInterrupt, PerformActionUpdate, SkillRelease, PerformActionResponse, ChatUpdate,
            TargetEntityResponse, UnTargetEntityResponse, ItemUseResponse, CharacterPointsUpdate,
            silkroad_protocol::chat::ChatMessageResponse, silkroad_protocol::combat::LooseDamage, AppearanceUpdate);
        panic!("unknown packet {packet:?}")
    }).collect()
}

fn naming(peer: &DetachedPeer, uid: u32) -> Vec<String> {
    told(peer).into_iter().filter(|line| line.contains(&uid.to_string())).collect()
}

/// The rogue and a stranger who already see each other.
fn pair(level: u8) -> (World_, Person, Person) {
    let mut world = world();
    let rogue = world.join(ROGUE, 0.);
    let stranger = world.join(2, 50.);
    world.step(10);
    assert!(world.sees(stranger.entity, rogue.entity));
    world.buff(rogue.entity, &hide(STEALTH, level), 7001);
    (world, rogue, stranger)
}

#[test]
fn a_stranger_loses_sight_and_hears_nothing_more_but_the_party_does() {
    let mut world = world();
    let [rogue, friend, stranger] = [(ROGUE, 0.), (2, 40.), (3, 50.)].map(|(uid, x)| world.join(uid, x));
    world.app.insert_resource(Parties::for_test(&[rogue.entity, friend.entity], 0));
    world.step(10);
    for person in [&rogue, &friend, &stranger] { told(&person.peer); }
    world.buff(rogue.entity, &hide(STEALTH, 5), 7001);
    world.step(10);
    assert!(world.sees(friend.entity, rogue.entity) && !world.sees(stranger.entity, rogue.entity));
    let gone = naming(&stranger.peer, ROGUE);
    assert!(gone.len() == 1 && gone[0].contains("Despawn"), "{gone:?}");
    for peer in [&rogue.peer, &friend.peer] {
        let lines = naming(peer, ROGUE);
        assert!(lines.iter().any(|line| line.contains("Body(Stealth)")), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("BuffAdded")), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("ChangeSpeed")), "{lines:?}");
    }
    // Walking, losing health, another buff, talking.
    world.app.world_mut().get_mut::<GoalTracker>(rogue.entity).unwrap().switch_goal(AgentGoal::moving_to(at(30.).position()));
    world.app.world_mut().get_mut::<Health>(rogue.entity).unwrap().reduce(5);
    let mut other = dummy_skill(SkillType::Action, vec![SkillParam::Duration(500)]);
    other.group = 5;
    world.buff(rogue.entity, &other, 7002);
    let say = ChatMessage { message: "psst".into(), ..chat() };
    world.app.world_mut().write_message(PlayerInputEvent::new(rogue.entity, say));
    let mut near = Vec::new();
    for _ in 0..80 {
        world.step(10);
        near.extend(naming(&friend.peer, ROGUE));
        assert_eq!(naming(&stranger.peer, ROGUE), Vec::<String>::new());
    }
    for part in ["PlayerMovementResponse", "EntityBarsUpdate", "7002", "psst"] {
        assert!(near.iter().any(|line| line.contains(part)), "{part}: {near:?}");
    }
    // Leaving the party costs the view, somebody who comes late never gets it.
    world.app.insert_resource(Parties::default());
    let late = world.join(4, 60.);
    world.step(10);
    assert!(!world.sees(friend.entity, rogue.entity) && !world.sees(late.entity, rogue.entity));
    assert_eq!(naming(&late.peer, ROGUE), Vec::<String>::new());
    // The time runs out. The spawn message already shows everybody the visible look.
    world.step(60_000);
    for person in [&friend, &stranger, &late] {
        let lines = naming(&person.peer, ROGUE);
        assert!(lines.iter().any(|line| line.contains("Spawn {") && line.contains("body_state: None")), "{lines:?}");
    }
    assert!(!world.hidden(rogue.entity));
}

fn chat() -> ChatMessage {
    ChatMessage { target: ChatTarget::All, index: 0, contains_link: false, unknown: 0, recipient: None, message: String::new() }
}

#[test]
fn detection_needs_the_kind_the_level_and_the_distance() {
    let detect = |kinds, level, radius| Detection { kinds, level, radius };
    let hidden = |stealth, invisible, marks| Hidden { levels: [stealth, invisible, 0], marks, planter: None };
    let far = 100.1f32.powi(2);
    for (hidden, detector, distance, found) in [
        (hidden(5, 0, vec![]), None, 0., false),
        (hidden(5, 0, vec![]), Some(detect(5, 5, 100)), 100. * 100., true),
        (hidden(5, 0, vec![]), Some(detect(5, 5, 100)), far, false),
        (hidden(5, 0, vec![]), Some(detect(5, 5, 0)), far, true),
        (hidden(5, 0, vec![]), Some(detect(5, 4, 100)), 0., false),
        (hidden(5, 0, vec![]), Some(detect(6, 9, 100)), 0., false),
        (hidden(0, 5, vec![]), Some(detect(6, 5, 100)), 0., true),
        (hidden(0, 5, vec![]), Some(detect(5, 9, 100)), 0., false),
        // Hidden twice, both have to be found.
        (hidden(5, 7, vec![]), Some(detect(7, 6, 100)), 0., false),
        (hidden(5, 7, vec![detect(6, 7, 100)]), Some(detect(5, 5, 100)), 0., true),
        // A mark works for everybody near it.
        (hidden(5, 0, vec![detect(5, 5, 100)]), None, 0., true),
        (hidden(5, 0, vec![detect(5, 5, 100)]), None, far, false),
        (hidden(5, 0, vec![detect(5, 4, 100)]), None, 0., false),
    ] {
        assert_eq!(hidden.found(detector.map(|d| Detector(vec![d])).as_ref(), distance), found, "{hidden:?} {detector:?}");
    }
}

#[test]
fn a_detector_sees_for_itself_only_and_only_as_long_as_it_lasts() {
    let (mut world, rogue, seeker) = pair(5);
    let bystander = world.join(3, 60.);
    world.step(10);
    assert!(!world.sees(seeker.entity, rogue.entity));
    told(&seeker.peer);
    world.buff(seeker.entity, &detection("dtt", 7, 4, 100, 0), 7100);
    world.step(10);
    assert!(!world.sees(seeker.entity, rogue.entity), "the level is too low");
    world.buff(seeker.entity, &detection("dtt", 7, 5, 100, 0), 7101);
    world.step(10);
    let lines = naming(&seeker.peer, ROGUE);
    assert!(lines.len() == 1 && lines[0].contains("body_state: Stealth") && lines[0].contains("7001"), "{lines:?}");
    // Out of reach and back.
    for (x, seen) in [(101., false), (99., true)] {
        world.app.world_mut().entity_mut(seeker.entity).insert(at(x));
        world.step(10);
        assert_eq!(world.sees(seeker.entity, rogue.entity), seen);
    }
    world.step(15_000);
    assert!(!world.sees(seeker.entity, rogue.entity) && world.hidden(rogue.entity));
    let lines = naming(&seeker.peer, ROGUE);
    assert!(lines.last().unwrap().contains("Despawn"), "{lines:?}");
    assert_eq!(naming(&bystander.peer, ROGUE), Vec::<String>::new());
}

#[test]
fn a_mark_lets_everybody_near_see_and_spares_caster_and_party() {
    let mut world = world();
    let [rogue, seeker, friend, bystander] =
        [(ROGUE, 0.), (2, 50.), (3, 55.), (4, -60.)].map(|(uid, x)| world.join(uid, x));
    world.app.insert_resource(Parties::for_test(&[seeker.entity, friend.entity], 0));
    world.buff(rogue.entity, &hide(INVISIBLE, 5), 7001);
    world.step(10);
    let marked = |world: &World_, who| {
        let status = world.app.world().get::<ActiveStatusEffects>(who).unwrap();
        status.buffs.iter().filter(|buff| matches!(buff.sight, Some(SightEffect::Mark(_)))).map(|b| b.token).collect::<Vec<_>>()
    };
    let cast = |world: &mut World_, level, count| {
        let skill = Box::leak(Box::new(detection("dttp", 6, level, 100, count)));
        world.app.world_mut().write_message(MarkAround { caster: seeker.entity, skill });
    };
    // Only one place: the nearest gets it.
    cast(&mut world, 5, 1);
    world.step(10);
    assert_eq!(marked(&world, rogue.entity).len(), 1);
    for other in [seeker.entity, friend.entity, bystander.entity] { assert!(marked(&world, other).is_empty()); }
    for viewer in [&seeker, &friend, &bystander] { assert!(world.sees(viewer.entity, rogue.entity)); }
    // A weak sign does not push out a strong one, and nobody can switch it off.
    let token = marked(&world, rogue.entity);
    cast(&mut world, 4, 0);
    world.step(10);
    assert_eq!(marked(&world, rogue.entity), token);
    assert!(world.status(rogue.entity).cancel_buff(token[0]).is_none());
    // Two in one frame leave one sign.
    cast(&mut world, 5, 0);
    cast(&mut world, 5, 0);
    world.step(10);
    assert_eq!((marked(&world, rogue.entity).len(), marked(&world, bystander.entity).len()), (1, 0));
    world.step(15_000);
    assert!(marked(&world, rogue.entity).is_empty() && world.hidden(rogue.entity));
    for viewer in [&seeker, &friend, &bystander] { assert!(!world.sees(viewer.entity, rogue.entity)); }
}

#[test]
fn nobody_aims_at_a_player_they_cannot_see() {
    let (mut world, rogue, enemy) = pair(5);
    // Chosen while still visible.
    world.app.world_mut().entity_mut(enemy.entity).insert(Target::for_test(rogue.entity));
    let mut follow = GoalTracker::default();
    follow.switch_goal(AgentGoal::follow(rogue.entity, 10.));
    world.app.world_mut().entity_mut(enemy.entity).insert(follow);
    world.step(10);
    world.step(10);
    assert!(!world.app.world().entity(enemy.entity).contains::<Target>());
    assert!(!world.app.world().get::<GoalTracker>(enemy.entity).unwrap().has_goal());
    told(&enemy.peer);
    // The answers are those for an id that nobody has.
    let mut answers = Vec::new();
    for uid in [ROGUE, 123_456] {
        world.act(&enemy, DoActionType::Attack { target: ActionTarget::Entity(uid) });
        world.act(&enemy, DoActionType::Trace { target: ActionTarget::Entity(uid) });
        world.app.world_mut().write_message(PlayerInputEvent::new(enemy.entity, TargetEntity { unique_id: uid }));
        world.step(10);
        assert!(!world.app.world().get::<GoalTracker>(enemy.entity).unwrap().has_goal());
        assert!(!world.app.world().entity(enemy.entity).contains::<Target>());
        answers.push(told(&enemy.peer));
    }
    assert!(!answers[0].is_empty());
    assert_eq!(answers[0], answers[1]);
    // A blow of somebody who does not see it does no harm and reveals nothing.
    world.hit(enemy.entity, rogue.entity, 0);
    world.step(10);
    assert!(world.hidden(rogue.entity));
    // Detection opens the way, with the same rules as before.
    world.buff(enemy.entity, &detection("dtt", 5, 5, 100, 0), 7100);
    world.step(10);
    world.act(&enemy, DoActionType::Attack { target: ActionTarget::Entity(ROGUE) });
    world.app.world_mut().entity_mut(enemy.entity).insert(FreePvp::default());
    world.step(10);
    assert!(!world.app.world().get::<GoalTracker>(enemy.entity).unwrap().has_goal(), "free PvP is off");
}

#[test]
fn a_swing_that_already_runs_misses_who_hides() {
    let (mut world, rogue, enemy) = pair(5);
    let mut goal = GoalTracker::default();
    goal.switch_goal(AgentGoal::attacking_with(rogue.entity, swing(200)));
    world.app.world_mut().entity_mut(enemy.entity).insert(goal);
    world.step(10);
    assert!(world.app.world().entity(enemy.entity).contains::<PerformingSkill>(), "the swing was in time");
    for _ in 0..60 { world.step(10); }
    assert_eq!(world.app.world().get::<Health>(rogue.entity).unwrap().current_health, 1000);
    assert!(world.hidden(rogue.entity));
    assert!(!world.app.world().entity(enemy.entity).contains::<PerformingSkill>());
}

#[test]
fn an_attack_reveals_before_its_first_message() {
    let (mut world, rogue, victim) = pair(5);
    world.step(10);
    told(&victim.peer);
    let mut goal = GoalTracker::default();
    goal.switch_goal(AgentGoal::attacking_with(victim.entity, strike()));
    world.app.world_mut().entity_mut(rogue.entity).insert(goal);
    let mut lines = Vec::new();
    for _ in 0..5 { world.step(10); lines.extend(naming(&victim.peer, ROGUE)); }
    assert!(!world.hidden(rogue.entity));
    let first = |part: &str| lines.iter().position(|line| line.contains(part)).unwrap_or_else(|| panic!("{part}: {lines:?}"));
    assert!(first("Spawn {") < first("Success {"), "{lines:?}");
}

#[test]
fn hiding_ends_with_a_blow_a_shop_a_transport_a_journey_and_death() {
    type Change = fn(&mut World_, Entity, Entity);
    let mut cases: Vec<(&str, Change, bool)> = vec![
        ("a stall", |world, rogue, _| { world.app.world_mut().entity_mut(rogue).insert(shop()); }, true),
        ("a transport", |world, rogue, _| {
            world.app.world_mut().entity_mut(rogue).insert(PetKeeper::leading_for_test());
        }, true),
        ("an invitation to trade", |world, rogue, enemy| {
            world.app.world_mut().resource_mut::<Exchanges>().invite(rogue, enemy, Duration::MAX).unwrap();
        }, false),
        ("a trade", |world, rogue, enemy| {
            let mut trades = world.app.world_mut().resource_mut::<Exchanges>();
            trades.invite(rogue, enemy, Duration::MAX).unwrap();
            assert!(trades.answer(enemy, true, Duration::ZERO).unwrap());
        }, true),
        ("nothing", |_, _, _| {}, false),
        ("a blocked blow", |world, rogue, enemy| world.hit(enemy, rogue, 0), false),
        ("a blow", |world, rogue, enemy| world.hit(enemy, rogue, 5), true),
        ("own damage", |world, rogue, enemy| world.hit(rogue, enemy, 5), true),
        ("an attack of the fellow pet", |world, rogue, enemy| {
            let mut pets = world.app.world_mut().resource_mut::<crate::game::companions::Companions>();
            let uid = pets.add_fellow_for_test(rogue, at(0.));
            world.hit_from(rogue, enemy, 5, strike(), DamageOrigin::Companion(uid));
        }, true),
        ("an attack of another pet", |world, rogue, enemy| {
            world.hit_from(rogue, enemy, 5, strike(), DamageOrigin::Companion(77));
        }, false),
        ("berserk", |world, rogue, _| world.status(rogue).frenzy_until = Some(Duration::from_secs(99)), true),
        ("travel", |world, rogue, _| { world.app.world_mut().entity_mut(rogue).insert(Recovery::for_test()); }, true),
        ("death", |world, rogue, _| { world.status(rogue).clear_all(); }, true),
        ("stealth while walking", |world, rogue, _| {
            world.app.world_mut().get_mut::<GoalTracker>(rogue).unwrap().switch_goal(AgentGoal::moving_to(at(400.).position()));
        }, false),
        ("cancelled", |world, rogue, _| { world.status(rogue).cancel_buff(7001); }, true),
    ];
    #[cfg(feature = "riding-horses")]
    cases.push(("a mount", |world, rogue, _| {
        let rider = GameEntity { unique_id: ROGUE, ref_id: 1907 };
        world.app.world_mut().resource_mut::<super::super::mounts::Rides>().mount_rider_for_test(rogue, rider);
    }, true));
    for (name, change, ends) in std::mem::take(&mut cases) {
        let (mut world, rogue, enemy) = pair(5);
        world.buff(enemy.entity, &detection("dtt", 5, 5, 0, 0), 7100);
        let bystander = world.join(3, 60.);
        world.step(10);
        assert!(world.hidden(rogue.entity) && !world.sees(bystander.entity, rogue.entity), "{name}");
        told(&bystander.peer);
        change(&mut world, rogue.entity, enemy.entity);
        world.step(10);
        world.step(10);
        assert_eq!(world.hidden(rogue.entity), !ends, "{name}");
        if name != "travel" {
            assert_eq!(world.sees(bystander.entity, rogue.entity), ends, "{name}");
        }
    }
}

#[test]
fn only_the_quiet_kind_ends_by_walking() {
    let (mut world, rogue, stranger) = pair(5);
    world.status(rogue.entity).end_hiding(false);
    let mut quiet = hide(INVISIBLE, 5);
    quiet.id = "SKILL_EU_WIZARD_COLDA_INVISIBLE_A_03".into();
    world.buff(rogue.entity, &quiet, 7003);
    world.step(10);
    world.step(10);
    assert!(world.hidden(rogue.entity) && !world.sees(stranger.entity, rogue.entity));
    world.app.world_mut().get_mut::<GoalTracker>(rogue.entity).unwrap().switch_goal(AgentGoal::moving_to(at(30.).position()));
    world.step(10);
    world.step(10);
    assert!(!world.hidden(rogue.entity) && world.sees(stranger.entity, rogue.entity));
}

#[test]
fn a_heal_on_a_hidden_friend_and_a_splash_do_not_name_them() {
    let concealed = HashMap::from([(ROGUE, Entity::from_bits(9))]);
    let part = |target| silkroad_protocol::combat::PerEntityDamage { target, damage: vec![] };
    let blow = |targets: &[u32]| OtherUpdate::PerformActionUpdate(PerformActionUpdate::success(1, 2, targets[0], 3,
        ActionType::Attack { damage: silkroad_protocol::combat::DamageContent {
            damage_instances: 1, entities: targets.iter().map(|&target| part(target)).collect(),
        }}));
    let heal = OtherUpdate::PerformActionUpdate(PerformActionUpdate::success(1, 2, ROGUE, 3, ActionType::None));
    let done = OtherUpdate::SkillRelease(SkillRelease::Success { instance: 3, target: ROGUE, kind: ActionType::None });
    for (hidden, missing, gone) in [(false, false, false), (true, false, false), (false, true, false), (false, false, true)] {
        let mut view = crate::comp::visibility::Visibility::with_radius(500.);
        if gone {
            view.retired.insert(ROGUE);
        }
        if missing {
            view.unannounced.insert(crate::comp::EntityReference(Entity::from_bits(9),
                crate::comp::GameEntity { unique_id: ROGUE, ref_id: 1907 }));
        }
        let sees = !hidden && !missing && !gone;
        let empty = HashMap::new();
        let shown = |packet: &OtherUpdate| without_unseen(packet, if hidden { &concealed } else { &empty }, &view, |_| !hidden);
        assert_eq!((shown(&heal).is_some(), shown(&done).is_some(), shown(&blow(&[ROGUE, 5])).is_some()), (sees, sees, sees));
        let splash = format!("{:?}", shown(&blow(&[5, ROGUE])).unwrap());
        assert_eq!(splash.contains(&ROGUE.to_string()), sees);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_monsters_drop_and_ignore_a_hidden_player() {
    load();
    let mut world = world();
    let rogue = world.join(ROGUE, 0.);
    let monster = world.mob(50, 100.);
    let target = |world: &World_| world.app.world().get::<GoalTracker>(monster).unwrap().attack_target();
    world.app.world_mut().get_mut::<GoalTracker>(monster).unwrap().switch_goal(AgentGoal::attacking(rogue.entity));
    world.buff(rogue.entity, &hide(STEALTH, 1), 7001);
    for _ in 0..4 { world.step(300); assert!(target(&world).is_none()); }
    assert!(!world.sees(monster, rogue.entity));
    // The same monster takes the player once they show themselves.
    world.app.insert_resource(Navmesh::flat_for_test(at(0.).position().region()));
    world.app.world_mut().get_mut::<RandomStroll>(monster).unwrap().returning = false;
    for _ in 0..4 { world.step(300); assert!(target(&world).is_none()); }
    world.status(rogue.entity).end_hiding(false);
    for _ in 0..4 { world.step(300); }
    assert_eq!(target(&world), Some(rogue.entity));
}

#[test]
fn stealth_halves_the_speed_and_the_passives_give_it_back() {
    let mut status = ActiveStatusEffects::default();
    for (faster, longer, share, lasts) in [(0, 0, 0.5, 60_000), (20, 36_000, 0.7, 96_000), (50, 0, 1., 60_000)] {
        let skill = hide(STEALTH, 5);
        let mut buff = build_skill_buff(&skill, 1, 1, 1);
        improve(&mut buff, &skill, &HashMap::from([(FASTER.into(), faster), (LONGER.into(), longer)]));
        assert_eq!(buff.remaining_ms, lasts);
        status.buffs = vec![buff];
        assert!((speed_share(&status) - share).abs() < 1e-6);
    }
    status.end_hiding(false);
    assert_eq!(speed_share(&status), 1.);
}

#[test]
fn many_players_in_one_place_stay_cheap() {
    let mut world = world();
    let people: Vec<_> = (0..200).map(|i| world.join(1000 + i, i as f32)).collect();
    let cost = |world: &mut World_, hidden: usize| {
        for person in &people[..hidden] {
            if world.status(person.entity).buffs.is_empty() { world.buff(person.entity, &hide(STEALTH, 5), 7001); }
        }
        world.step(1);
        world.step(1);
        let start = std::time::Instant::now();
        for _ in 0..20 { world.step(1); }
        let spent = start.elapsed() / 20;
        for person in &people { while person.peer.sent().is_some() {} }
        spent
    };
    let costs = [0, 100, 200].map(|hidden| cost(&mut world, hidden));
    for person in &people { world.buff(person.entity, &detection("dtt", 5, 9, 0, 0), 7100); }
    world.step(1);
    world.step(1);
    let start = std::time::Instant::now();
    for _ in 0..20 { world.step(1); }
    let all = start.elapsed() / 20;
    assert!(world.sees(people[0].entity, people[199].entity));
    println!("a frame with 200 players in one place, 0, 100 and 200 hidden: {costs:?}, all hidden and all detecting: {all:?}");
    // Generous. It only has to notice work that grows with the cube.
    assert!(costs[2].max(all) < costs[0] * 4 + Duration::from_millis(5), "{costs:?}");
}

fn load() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
}

fn skill(code: &str) -> &'static RefSkillData {
    WorldData::skills().iter().find(|skill| skill.id == code).unwrap_or_else(|| panic!("{code}"))
}

/// A weapon that this skill accepts, and the skill in the book.
fn teach(world: &mut World_, who: Entity, skill: &RefSkillData) {
    let bag = WorldData::items().iter()
        .filter(|item| matches!(item.common.type_id, silkroad_definitions::TypeId(3, 1, 6, _)))
        .find_map(|reference| {
            let mut bag = PlayerInventory::for_test(45);
            bag.set_item(MainInventorySlot::from_raw(6).unwrap(), Item {
                magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
                type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
            }).unwrap();
            super::super::attack::check_hands(skill, &bag).is_ok().then_some(bag)
        }).unwrap();
    world.app.world_mut().entity_mut(who).insert((bag, SkillBook::new(&[(skill.group, skill.level)])));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_skills_hide_and_find_through_the_real_request() {
    load();
    let cast = |world: &mut World_, who: &Person, skill: &RefSkillData| {
        world.app.world_mut().get_mut::<Player>(who.entity).unwrap().timers = Default::default();
        world.act(who, DoActionType::UseSkill { ref_id: skill.ref_id, target: ActionTarget::None });
        world.act(who, DoActionType::Attack { target: ActionTarget::Entity(2) });
        for _ in 0..200 { world.step(10); }
    };
    for (hides, finds, weak) in [
        ("SKILL_EU_ROG_STEALTHA_HIDING_A_03", "SKILL_EU_ROG_STEALTHA_DETECT_A_03", "SKILL_EU_ROG_STEALTHA_DETECT_A_02"),
        ("SKILL_EU_ROG_STEALTHA_HIDING_A_03", "SKILL_EU_WARRIOR_FRENZYA_DETECT_A_03", "SKILL_CH_FIRE_DESCRY_A_02"),
        ("SKILL_EU_WIZARD_COLDA_INVISIBLE_A_03", "SKILL_EU_WIZARD_FIREA_DETECT_A_03", "SKILL_CH_FIRE_DETECT_A_02"),
        ("SKILL_EU_WIZARD_COLDA_INVISIBLE_A_03", "SKILL_CH_FIRE_DETECT_A_03", "SKILL_EU_ROG_STEALTHA_DETECT_A_05"),
    ] {
        let (hides, finds, weak) = (skill(hides), skill(finds), skill(weak));
        let mut world = world();
        let (rogue, seeker) = (world.join(ROGUE, 0.), world.join(2, 50.));
        world.step(10);
        teach(&mut world, rogue.entity, hides);
        // A stall in front of the player: refused before anything is paid.
        world.app.world_mut().entity_mut(rogue.entity).insert(shop());
        cast(&mut world, &rogue, hides);
        assert!(!world.hidden(rogue.entity));
        assert_eq!(world.app.world().get::<Mana>(rogue.entity).unwrap().current_mana, 1000);
        world.app.world_mut().entity_mut(rogue.entity).remove::<StallBanner>();
        // Twice in one frame: one cast, one payment.
        world.act(&rogue, DoActionType::UseSkill { ref_id: hides.ref_id, target: ActionTarget::None });
        cast(&mut world, &rogue, hides);
        // An attack of the same frame does not get in either.
        assert!(!world.app.world().get::<GoalTracker>(rogue.entity).unwrap().has_goal());
        assert!(world.hidden(rogue.entity) && !world.sees(seeker.entity, rogue.entity), "{}", hides.id);
        assert_eq!(world.app.world().get::<Mana>(rogue.entity).unwrap().current_mana, 1000 - hides.consumed_mp);
        for (detection, found) in [(weak, false), (finds, true)] {
            teach(&mut world, seeker.entity, detection);
            cast(&mut world, &seeker, detection);
            assert_eq!(world.sees(seeker.entity, rogue.entity), found, "{} against {}", detection.id, hides.id);
        }
        // Another skill of the hidden player ends it.
        teach(&mut world, rogue.entity, finds);
        world.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(1));
        cast(&mut world, &rogue, finds);
        assert!(!world.hidden(rogue.entity), "{}", hides.id);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_crystal_invisibility_hides_the_party_around() {
    load();
    let crystal = skill("SKILL_EU_WIZARD_COLDA_INVISIBLE_B_01");
    let mut world = world();
    let [wizard, near, far, stranger] = [(ROGUE, 0.), (2, 199.), (3, 201.), (4, 50.)].map(|(uid, x)| world.join(uid, x));
    world.app.insert_resource(Parties::for_test(&[wizard.entity, near.entity, far.entity], 0));
    // The party check asks for a clear line, so the test needs ground.
    world.app.insert_resource(Navmesh::flat_for_test(at(0.).position().region()));
    teach(&mut world, wizard.entity, crystal);
    world.app.world_mut().entity_mut(wizard.entity).insert(Mana::with_max(10_000));
    world.step(10);
    world.act(&wizard, DoActionType::UseSkill { ref_id: crystal.ref_id, target: ActionTarget::None });
    for _ in 0..200 { world.step(10); }
    assert_eq!([&wizard, &near, &far].map(|person| world.hidden(person.entity)), [true, true, false]);
    assert_eq!([&wizard, &near, &far].map(|person| world.sees(stranger.entity, person.entity)), [false, false, true]);
    // One of them fights. The others stay hidden.
    world.hit(near.entity, stranger.entity, 1);
    world.step(10);
    assert_eq!([&wizard, &near].map(|person| world.hidden(person.entity)), [true, false]);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_detection_potions_find_their_level_and_are_not_wasted() {
    load();
    for (id, level) in [(10372, 3), (10373, 6), (10374, 9), (10375, 12), (41005, 15)] {
        let reference = packed_test_items().find_id(id).unwrap();
        let potion = Item {
            magic: [0; 11], advanced: 0, sockets: [-1; 3], reference, variance: None,
            type_data: ItemTypeData::Consumable { amount: 5 },
        };
        let slot = MainInventorySlot::from_raw(17).unwrap();
        let left = |world: &World_, who| {
            world.app.world().get::<PlayerInventory>(who).unwrap().get_item_at(slot).map(Item::stack_size)
        };
        let drink = |world: &mut World_, who: &Person| {
            let input = ItemUseRequest { slot: 17, type_id: reference.common.type_id.to_packed_le_bytes(), extra: vec![] };
            world.app.world_mut().write_message(PlayerInputEvent::new(who.entity, input));
        };
        for (hidden_level, found) in [(level, true), (level + 1, false)] {
            for kind in [STEALTH, INVISIBLE] {
                let mut world = world();
                let (rogue, seeker) = (world.join(ROGUE, 0.), world.join(2, 50.));
                world.app.world_mut().get_mut::<PlayerInventory>(seeker.entity).unwrap().set_item(slot, potion).unwrap();
                world.buff(rogue.entity, &hide(kind, hidden_level), 7001);
                world.step(10);
                // Two in one frame: the second waits for the pause between two uses.
                drink(&mut world, &seeker);
                drink(&mut world, &seeker);
                world.step(10);
                world.step(10);
                assert_eq!((world.sees(seeker.entity, rogue.entity), left(&world, seeker.entity)), (found, Some(4)), "{id}");
                world.step(15_000);
                assert!(!world.sees(seeker.entity, rogue.entity));
                // Better detection is active, or the player is dead: refused and kept.
                world.buff(seeker.entity, &detection("dtt", 7, 99, 200, 0), 7100);
                drink(&mut world, &seeker);
                world.step(10);
                world.status(seeker.entity).buffs.clear();
                world.app.world_mut().get_mut::<Health>(seeker.entity).unwrap().reduce(5000);
                drink(&mut world, &seeker);
                world.step(10);
                assert_eq!(left(&world, seeker.entity), Some(4), "{id}");
            }
        }
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_data_has_the_documented_shape() {
    let (mut hiding, mut detecting, mut marking) = (0, 0, 0);
    for skill in crate::world::packed_test_skills().iter() {
        match SightEffect::of(skill) {
            Some(SightEffect::Hide { level, slow, .. }) => {
                assert!((1..=16).contains(&level) && slow == 50, "{}", skill.id);
                hiding += 1;
            },
            Some(SightEffect::Detect(found)) => { assert!(found.radius > 0 && found.level > 0, "{}", skill.id); detecting += 1 },
            Some(SightEffect::Mark(found)) => { assert!(found.radius > 0 && found.level > 0, "{}", skill.id); marking += 1 },
            None => {},
        }
    }
    println!("{hiding} skills hide, {detecting} detect, {marking} mark");
    assert!(hiding >= 43 && detecting >= 20 && marking >= 46);
}

/// What the buff list of one client holds after these messages. The official
/// client keeps one object for each token (010535D0). A second message for the
/// same token leaves an icon that nothing can remove any more.
fn icons(lines: &[String], known: &mut Vec<u32>) {
    let tokens = |line: &str, before: &str| -> Vec<u32> {
        line.split(before).skip(1)
            .map(|rest| rest.split("token: ").nth(1).unwrap().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap())
            .collect()
    };
    for line in lines {
        for token in tokens(line, "ActiveBuffData {").into_iter().chain(tokens(line, "BuffAdded {")) {
            assert!(!known.contains(&token), "the buff {token} comes twice: {lines:#?}");
            known.push(token);
        }
        for token in tokens(line, "SingleBuffRemoved {") {
            known.retain(|&old| old != token);
        }
    }
}

fn plain(group: u32) -> RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::Duration(500)]);
    skill.group = group;
    skill
}

#[test]
fn a_buff_that_ends_hiding_reaches_the_viewer_once() {
    let (mut world, rogue, stranger) = pair(5);
    world.step(10);
    let mut known = Vec::new();
    told(&stranger.peer);
    // The sprint of the rogue: the same frame starts the buff and ends hiding.
    world.buff(rogue.entity, &plain(5), 7002);
    world.status(rogue.entity).end_hiding(false);
    world.step(10);
    let lines = told(&stranger.peer);
    assert!(lines.iter().any(|line| line.contains("Spawn {") && line.contains("token: 7002")), "{lines:?}");
    icons(&lines, &mut known);
    assert_eq!(known, [7002]);
    for _ in 0..120 { world.step(10); icons(&told(&stranger.peer), &mut known); }
    assert_eq!(known, Vec::<u32>::new(), "the icon stays");
}

/// The damage of a monster counts when its swing starts. The client shows it at
/// the impact, up to a second later. So a player can hide in between and then
/// seem to be hit while hidden. No blow may cost a player health that is
/// already hidden, unless it reveals them.
#[test]
fn a_monster_never_hurts_a_player_who_stays_hidden() {
    let mut early = 0;
    for windup in [0, 700] {
        for start in (0..400).step_by(30) {
            let mut world = world();
            let rogue = world.join(ROGUE, 0.);
            let monster = world.mob(50, 60.);
            world.app.insert_resource(Navmesh::flat_for_test(at(0.).position().region()));
            world.step(10);
            let mut goal = GoalTracker::default();
            goal.switch_goal(AgentGoal::attacking_with(rogue.entity, swing(windup)));
            let mut health = 1000;
            for now in (0..1500).step_by(10) {
                if now == start { world.app.world_mut().entity_mut(monster).insert(std::mem::take(&mut goal)); }
                if now == 200 { world.buff(rogue.entity, &hide(STEALTH, 5), 7001); }
                let before = world.hidden(rogue.entity);
                world.step(10);
                let left = world.app.world().get::<Health>(rogue.entity).unwrap().current_health;
                if left < health && !before { early += 1; }
                assert!(left == health || !before || !world.hidden(rogue.entity), "windup {windup}, start {start}, at {now}");
                health = left;
            }
        }
    }
    assert!(early > 0, "no swing landed at all");
}

fn ext(tag: &str, values: &[u32]) -> SkillParam {
    SkillParam::Extension { tag: tag.into(), values: values.to_vec() }
}

/// A song (class 0x1d) or a dance (0x23) that costs nothing.
fn toggle(id: u32, class: u32) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::ConsumeMana { duration: 5_000, amount: 0 },
        SkillParam::AOE { origin: 2, area_type: 1, area_size: 700, unknown_type: 8, val1: 0, val2: 5 },
    ]);
    (skill.ref_id, skill.group, skill.buff_interference) = (id, id, class);
    Box::leak(Box::new(skill))
}

/// The guard takes half of the physical hits of the ward.
fn fence() -> &'static RefSkillData {
    link(1, ext("lkdr", &[4, 50, 0]))
}

fn link(kind: u8, effect: SkillParam) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::Linked { level: kind, distance: std::num::NonZeroU32::new(1500), max_links: 2, damage_share: true },
        SkillParam::Duration(300_000),
        effect,
    ]);
    (skill.ref_id, skill.group, skill.buff_interference) = (7217, 7217, 0x28);
    Box::leak(Box::new(skill))
}

impl World_ {
    fn switch_on(&mut self, who: Entity, skill: &'static RefSkillData, token: u32) {
        let uid = self.app.world().get::<GameEntity>(who).unwrap().unique_id;
        self.app.world_mut().resource_scope(|world, collector: Mut<SynchronizationCollector>| {
            let mut status = world.get_mut::<ActiveStatusEffects>(who).unwrap();
            crate::game::toggles::start(who, uid, skill, &mut status, token, (1000, 1000), &collector);
        });
    }

    fn guard(&mut self, skill: &'static RefSkillData, guard: (Entity, u32), ward: (Entity, u32)) {
        self.app.world_mut().resource_scope(|world, collector: Mut<SynchronizationCollector>| {
            world.resource_scope(|world, ids: Mut<ActionIdCounter>| {
                crate::game::links::start(skill, guard, ward, &ids, &collector, |entity, change| {
                    change(&mut world.get_mut::<ActiveStatusEffects>(entity).unwrap());
                });
            });
        });
    }

    fn skills(&self, who: Entity) -> Vec<u32> {
        self.app.world().get::<ActiveStatusEffects>(who).unwrap().buffs.iter().map(|buff| buff.skill_id).collect()
    }

    fn health(&self, who: Entity) -> u32 {
        self.app.world().get::<Health>(who).unwrap().current_health
    }
}

#[test]
fn a_hidden_bard_plays_on_for_the_party_and_the_upkeep_does_not_reveal() {
    let mut world = world();
    let [bard, friend, stranger] = [(ROGUE, 0.), (2, 40.), (3, 50.)].map(|(uid, x)| world.join(uid, x));
    world.app.insert_resource(Parties::for_test(&[bard.entity, friend.entity], 0))
        .insert_resource(Navmesh::flat_for_test(at(0.).position().region()));
    world.step(10);
    world.switch_on(bard.entity, toggle(9746, 0x4200_001d), 7100);
    world.step(1_100);
    assert_eq!(world.skills(friend.entity), [9746]);
    world.buff(bard.entity, &hide(STEALTH, 5), 7001);
    world.step(10);
    for person in [&bard, &friend, &stranger] { told(&person.peer); }
    // Two payments and several looks at who is in reach.
    for _ in 0..12 { world.step(1_000); }
    assert!(world.hidden(bard.entity) && !world.sees(stranger.entity, bard.entity));
    assert!(world.skills(bard.entity).contains(&9746));
    assert_eq!(world.skills(friend.entity), [9746]);
    assert_eq!(naming(&stranger.peer, ROGUE), Vec::<String>::new());
    // Coming back shows the song once, in the spawn message.
    world.status(bard.entity).end_hiding(false);
    world.step(10);
    let mut known = Vec::new();
    icons(&told(&stranger.peer), &mut known);
    assert_eq!(known, [7100]);
}

#[test]
fn the_guard_of_a_link_stays_hidden_and_only_the_victim_hears_of_a_bad_status() {
    use silkroad_game_base::BadStatusType;
    let mut world = world();
    let [guard, ward, stranger] = [(ROGUE, 0.), (2, 40.), (3, 50.)].map(|(uid, x)| world.join(uid, x));
    let monster = world.mob(50, 60.);
    world.app.insert_resource(Parties::for_test(&[guard.entity, ward.entity], 0));
    world.step(10);
    world.guard(fence(), (guard.entity, ROGUE), (ward.entity, 2));
    world.buff(guard.entity, &hide(STEALTH, 5), 7001);
    world.step(10);
    assert!(world.hidden(guard.entity));
    for person in [&guard, &ward, &stranger] { told(&person.peer); }
    let blow = dummy_skill(SkillType::Action, vec![SkillParam::Attack { kind: 5, phys: 0, min: 1, max: 1, mag: 0 }]);
    world.status(ward.entity).bad_status.apply(BadStatusType::Burn, 60_000, 0, 1, 50);
    world.hit_with(monster, ward.entity, 40, Box::leak(Box::new(blow)));
    world.step(10);
    world.step(10);
    assert_eq!((world.health(guard.entity), world.health(ward.entity)), (980, 980));
    assert!(world.hidden(guard.entity) && !world.sees(stranger.entity, guard.entity));
    assert_eq!(naming(&stranger.peer, ROGUE), Vec::<String>::new());
    let own = told(&ward.peer);
    let details = own.iter().position(|line| line.starts_with("PersonalStatus")).expect("30D2");
    let mask = own.iter().position(|line| line.contains("Status {") && line.starts_with("EntityBarsUpdate")).expect("3057");
    assert!(details < mask, "{own:#?}");
    assert!(told(&guard.peer).iter().all(|line| !line.starts_with("PersonalStatus")));
}

#[test]
fn a_monster_goes_for_the_ward_while_the_guard_with_its_hostility_hides() {
    for hidden in [false, true] {
        let mut world = world();
        let [guard, ward] = [(ROGUE, 0.), (2, 40.)].map(|(uid, x)| world.join(uid, x));
        let monster = world.mob(50, 60.);
        world.app.insert_resource(Parties::for_test(&[guard.entity, ward.entity], 0));
        world.step(10);
        world.guard(link(3, ext("lkag", &[75, 0])), (guard.entity, ROGUE), (ward.entity, 2));
        if hidden { world.buff(guard.entity, &hide(STEALTH, 5), 7001); }
        world.step(10);
        world.hit(ward.entity, monster, 40);
        world.step(10);
        let target = world.app.world().get::<GoalTracker>(monster).unwrap().attack_target();
        assert_eq!(target, Some(if hidden { ward.entity } else { guard.entity }));
        assert_eq!(world.hidden(guard.entity), hidden);
    }
}

#[test]
fn a_curse_and_its_cure_leave_a_song_alone() {
    let mut world = world();
    let bard = world.join(ROGUE, 0.);
    world.switch_on(bard.entity, toggle(9746, 0x4200_001d), 7100);
    let mut curse = build_skill_buff(&plain(5), 7200, 100, 100);
    (curse.skill_id, curse.group_id) = (7200, 7200);
    world.status(bard.entity).add_curse(curse, 50);
    assert_eq!(world.skills(bard.entity), [9746, 7200]);
    // No click takes the curse away, and its end leaves the song.
    assert!(world.status(bard.entity).cancel_buff(7200).is_none());
    world.step(600);
    world.step(600);
    assert_eq!(world.skills(bard.entity), [9746]);
}

/// "Cannot be used simultaneously with other skills" is in the text of a dance.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_hiding_ends_a_dance_and_keeps_the_song() {
    load();
    let hides = skill("SKILL_EU_ROG_STEALTHA_HIDING_A_03");
    let mut world = world();
    let rogue = world.join(ROGUE, 0.);
    world.step(10);
    teach(&mut world, rogue.entity, hides);
    world.switch_on(rogue.entity, toggle(9746, 0x4200_001d), 7100);
    world.switch_on(rogue.entity, toggle(9800, 0x5000_0023), 7101);
    world.step(10);
    assert_eq!(world.skills(rogue.entity), [9746, 9800]);
    world.act(&rogue, DoActionType::UseSkill { ref_id: hides.ref_id, target: ActionTarget::None });
    for _ in 0..200 { world.step(10); }
    assert!(world.hidden(rogue.entity));
    assert_eq!(world.skills(rogue.entity), [9746, hides.ref_id]);
}

mod ground {
    use super::*;
    use crate::game::ground::{GroundSkill, Plant};

    fn circle(origin: u8, radius: u16, limit: u8, loss: u32) -> SkillParam {
        SkillParam::AOE { origin, area_type: 1, area_size: radius, unknown_type: limit, val1: loss, val2: 24 }
    }

    fn trap() -> &'static RefSkillData {
        Box::leak(Box::new(dummy_skill(SkillType::Action, vec![
            SkillParam::Duration(120_000),
            SkillParam::Linked { level: 14, distance: std::num::NonZeroU32::new(300), max_links: 1, damage_share: true },
            SkillParam::Extension { tag: "trap".into(), values: vec![] },
            circle(3, 50, 1, 0),
            SkillParam::Attack { kind: 8, phys: 100, min: 50, max: 60, mag: 0 },
            circle(1, 70, 5, 35),
            SkillParam::Burn { max: 40, chance: 100, min: 10 },
            SkillParam::Invisible { kind: 4, level: 1, unknown: 50 },
        ])))
    }

    fn field() -> &'static RefSkillData {
        Box::leak(Box::new(dummy_skill(SkillType::Action, vec![
            SkillParam::Duration(30_000),
            SkillParam::Interval(3_000),
            circle(3, 100, 5, 0),
            SkillParam::Poison { unknown: 80, chance: 100, damage: 40 },
        ])))
    }

    /// The other worlds here have no ground, so nothing on it has a clear line.
    fn land() -> World_ {
        let mut world = world();
        world.app.insert_resource(Navmesh::flat_for_test(at(0.).location().region()));
        world
    }

    impl World_ {
        fn plant(&mut self, who: Entity, skill: &'static RefSkillData) -> Entity {
            let planter = EntityReference(who, *self.app.world().get::<GameEntity>(who).unwrap());
            self.app.world_mut().write_message(Plant { planter, skill });
            self.step(10);
            self.step(10);
            let mut objects = self.app.world_mut().query_filtered::<Entity, With<GroundSkill>>();
            objects.single(self.app.world()).expect("one of a kind lies on the ground")
        }

        fn lost(&self, who: Entity) -> u32 {
            1_000 - self.app.world().get::<Health>(who).unwrap().current_health
        }

        fn lies(&self, object: Entity) -> bool {
            self.app.world().get_entity(object).is_ok()
        }
    }

    #[test]
    fn a_fire_trap_is_seen_by_friends_and_detectors_and_burns_whoever_steps_on_it() {
        let mut world = land();
        let [wizard, friend, enemy, scout] = [(1, 0.), (2, 200.), (3, 210.), (4, 220.)].map(|(uid, x)| world.join(uid, x));
        world.app.insert_resource(Parties::for_test(&[wizard.entity, friend.entity], 0));
        world.buff(scout.entity, &detection("dtt", 4, 1, 0, 1), 7100);
        world.step(10);
        for person in [&wizard, &friend, &enemy, &scout] {
            told(&person.peer);
        }
        let object = world.plant(wizard.entity, trap());
        assert_eq!([&wizard, &friend, &enemy, &scout].map(|who| world.sees(who.entity, object)), [true, true, false, true]);
        assert!(told(&wizard.peer).iter().any(|line| line.contains("SkillObject")));
        assert!(!told(&enemy.peer).iter().any(|line| line.contains("SkillObject")));

        // The friend walks over it unharmed.
        *world.app.world_mut().get_mut::<Position>(friend.entity).unwrap() = at(10.);
        world.step(10);
        assert!(world.lies(object));
        *world.app.world_mut().get_mut::<Position>(enemy.entity).unwrap() = at(10.);
        world.step(10);
        world.step(10);
        assert!(!world.lies(object));
        assert!(world.lost(enemy.entity) > 0 && world.lost(friend.entity) == 0 && world.lost(wizard.entity) == 0);
        assert!(world.status(enemy.entity).bad_status.has(silkroad_game_base::BadStatusType::Burn));
        let seen = told(&wizard.peer);
        assert!(seen.iter().any(|line| line.contains("Despawn")));
        // Both see how much it took, once.
        for lines in [seen, told(&enemy.peer)] {
            assert_eq!(lines.iter().filter(|line| line.contains("Number {") && line.contains("target: 3")).count(), 1, "{lines:?}");
        }
    }

    #[test]
    fn a_fire_trap_ends_when_replaced_when_its_time_is_up_and_when_the_planter_goes() {
        let mut world = land();
        let wizard = world.join(1, 0.);
        let first = world.plant(wizard.entity, trap());
        let second = world.plant(wizard.entity, trap());
        assert!(!world.lies(first) && world.lies(second));
        *world.app.world_mut().get_mut::<Position>(wizard.entity).unwrap() = at(290.);
        world.step(10);
        assert!(world.lies(second));
        *world.app.world_mut().get_mut::<Position>(wizard.entity).unwrap() = at(310.);
        world.step(10);
        assert!(!world.lies(second));
        let third = world.plant(wizard.entity, trap());
        world.step(120_000);
        assert!(!world.lies(third));
        let fourth = world.plant(wizard.entity, trap());
        world.app.world_mut().despawn(wizard.entity);
        world.step(10);
        assert!(!world.lies(fourth));
    }

    #[test]
    fn a_poison_field_poisons_enemies_every_three_seconds() {
        use silkroad_game_base::BadStatusType::Poison;
        let mut world = land();
        let [rogue, enemy, far] = [(1, 0.), (2, 80.), (3, 150.)].map(|(uid, x)| world.join(uid, x));
        world.step(10);
        let object = world.plant(rogue.entity, field());
        assert!(world.sees(enemy.entity, object), "nothing in the data hides it");
        world.step(2_000);
        assert!(!world.status(enemy.entity).bad_status.has(Poison));
        world.step(1_000);
        assert!([rogue.entity, far.entity].iter().all(|&who| !world.status(who).bad_status.has(Poison)));
        assert!(world.status(enemy.entity).bad_status.has(Poison));
        assert!(world.lies(object), "it stays after a victim");
        world.step(27_000);
        assert!(!world.lies(object));
    }
}
