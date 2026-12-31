use super::*;
use crate::agent::system::action;
use crate::comp::{EntityReference, Health, monster::SpawnedBy, pos::Copied, visibility::Visibility};
use crate::event::DamageReceiveEvent;
use crate::ext::ActionIdCounter;
use crate::game::status::tests::dummy_skill;
use crate::sync::SynchronizationCollector;
use silkroad_data::skilldata::{SkillParam as P, SkillType, TargetOption as T};
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_navmesh::GlobalNavmesh;

fn support(params: Vec<P>) -> RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, params);
    skill.group = 0;
    skill.ref_id = 42;
    skill.timings.cooldown = 10_000;
    skill.timings.duration = 1000;
    skill.timings.cast_time = 0;
    skill.target = T::SELF | T::ALLY;
    skill
}

#[test]
fn independent_cooldowns_survive_retarget_and_expire_at_the_boundary() {
    let mut goal = GoalTracker::default();
    let mut skill = support(vec![]);
    let now = Duration::from_secs(7);
    goal.released(&skill, now);
    goal.reset();
    goal.switch_goal(AgentGoal::attacking(Entity::PLACEHOLDER));
    assert!(goal.ready(43, now));
    skill.ref_id = 43;
    skill.timings.cooldown = 500;
    goal.released(&skill, now);
    assert!(!goal.ready(43, now));
    assert!(goal.ready(43, now + Duration::from_millis(500)));
    assert!(!goal.ready(42, now + Duration::from_millis(9999)));
    assert!(goal.ready(42, now + Duration::from_secs(10)));
    assert!(GoalTracker::default().ready(42, now));
    // A guard keeps its target for this long, whatever it was made by.
    assert!(goal.cooling(now + Duration::from_millis(9999)) && !goal.cooling(now + Duration::from_secs(10)));
    assert!(!GoalTracker::default().cooling(now));
}

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn scene() -> (App, Entity, Entity, Entity) {
    let mut app = App::new();
    app.init_resource::<Time>().init_resource::<SynchronizationCollector>()
        .init_resource::<ActionIdCounter>().init_resource::<GameConfig>()
        .insert_resource(Navmesh::from(GlobalNavmesh::default()))
        .add_message::<DamageReceiveEvent>()
        .add_systems(Update, action);
    let world = app.world_mut();
    let enemy = world.spawn((GameEntity { unique_id: 99, ref_id: 99 }, at(60.), Health::new(100),
        Player::for_test("target"))).id();
    let mut view = Visibility::of_a_body();
    let mut mobs = Vec::new();
    for uid in 1..=7 {
        let id = GameEntity { unique_id: uid, ref_id: uid };
        let mut hp = Health::new(100);
        hp.reduce(if uid == 4 { 100 } else { 60 });
        let mut pos = at(if uid == 3 { 101. } else { uid as f32 - 1. });
        if uid == 5 {
            pos = pos.inside(Copied::new(1.try_into().unwrap(), at(0.).position()));
        }
        let origin = if uid == 6 { SpawnedBy::Fortress } else { SpawnedBy::None };
        let mob = Monster { target: Some(enemy), rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        let e = world.spawn((id, hp, pos, origin, mob, GoalTracker::default(), ActiveStatusEffects::default())).id();
        if uid != 1 {
            view.entities_in_radius.insert(EntityReference(e, id));
        }
        mobs.push(e);
    }
    view.entities_in_radius.insert(EntityReference(enemy, *world.get::<GameEntity>(enemy).unwrap()));
    world.entity_mut(mobs[0]).insert(view);
    world.get_mut::<GoalTracker>(mobs[0]).unwrap().switch_goal(AgentGoal::attacking(enemy));
    (app, mobs[0], mobs[1], enemy)
}

fn cast(app: &mut App, caster: Entity, victim: Entity, skill: RefSkillData) {
    let skill = Box::leak(Box::new(skill));
    app.world_mut().entity_mut(caster).remove::<Idle>().insert(
        PerformingSkill::new(SkillParameter::new(SkillTarget::Entity(victim), skill)));
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(10));
    app.update();
}

fn circle() -> P {
    P::AOE { origin: 1, area_type: 7, area_size: 100, unknown_type: 2, val1: 0, val2: 1 }
}

#[test]
fn support_keeps_the_opponent_and_never_enters_the_damage_queue() {
    let (mut app, caster, ally, enemy) = scene();
    let skill = support(vec![P::Duration(8000), circle(), P::IncreaseDamage { phys: 30, mag: 20 },
        P::Extension { tag: "defr".into(), values: vec![5, 10] }]);
    cast(&mut app, caster, enemy, skill);
    let world = app.world_mut();
    let goal = world.get::<GoalTracker>(caster).unwrap();
    assert_eq!(goal.attack_target(), Some(enemy));
    assert!(!goal.ready(42, Duration::from_secs(1)));
    assert!(world.resource::<Messages<DamageReceiveEvent>>().is_empty());
    for e in [caster, ally] {
        let status = world.get::<ActiveStatusEffects>(e).unwrap();
        let mods = status.aggregate_modifiers();
        assert_eq!((mods.phy_atk_pct, mods.mag_atk_pct, mods.phy_def_pct, mods.mag_def_pct), (30., 20., 5., 10.));
        assert_eq!(status.buffs[0].remaining_ms, 8000);
        assert_eq!(status.buffs[0].origin.caster, 1);
    }
    assert_eq!(world.query::<&ActiveStatusEffects>().iter(world).filter(|s| !s.buffs.is_empty()).count(), 2);
    world.resource_mut::<Time>().advance_by(Duration::from_secs(2));
    app.update();
    assert!(app.world().get::<Idle>(caster).is_some());
}

#[test]
fn direct_heal_caps_at_missing_hp_and_excludes_other_copies_dead_and_guards() {
    let (mut app, caster, ally, enemy) = scene();
    let mut area = circle();
    if let P::AOE { unknown_type, .. } = &mut area { *unknown_type = 8; }
    let heal = P::Heal { hp_abs: 20, hp_percentage: 50, mp_abs: 0, mp_percentage: 0 };
    cast(&mut app, caster, enemy, support(vec![area, heal]));
    let w = app.world_mut();
    for (e, hp) in w.query_filtered::<(Entity, &Health), With<Monster>>().iter(w) {
        if e == caster || e == ally || w.get::<GameEntity>(e).unwrap().unique_id == 7 {
            assert_eq!(hp.current_health, 100);
        } else {
            assert!(hp.current_health == 40 || hp.is_dead());
        }
    }
    assert!(w.resource::<Messages<DamageReceiveEvent>>().is_empty());
}

#[test]
fn self_only_cast_does_not_buff_neighbours_and_cannot_refresh_early() {
    let (mut app, caster, ally, enemy) = scene();
    let mut buff = support(vec![P::Duration(8000), circle(), P::IncreaseCrit { amount: 10, unknown: 0 }]);
    buff.target = T::SELF;
    cast(&mut app, caster, enemy, buff);
    let w = app.world_mut();
    let status = w.get::<ActiveStatusEffects>(caster).unwrap();
    assert_eq!(status.aggregate_modifiers().crit_flat, 10.);
    assert!(w.get::<ActiveStatusEffects>(ally).unwrap().buffs.is_empty());
    let other = support(vec![P::Duration(8000), P::IncreaseDamage { phys: 20, mag: 0 }]);
    assert!(!monster_support::available(&other, status));
}

#[test]
fn attacking_records_reuse_only_on_a_real_hit_and_blocks_early_replay() {
    let (mut app, caster, _, enemy) = scene();
    app.world_mut().entity_mut(enemy).insert(at(1.));
    let strike = || {
        let mut skill = support(vec![P::FixedDamage(10)]);
        skill.target = T::ENEMY_PLAYER | T::ENEMY_MONSTER;
        skill.requires_target = true;
        skill.range = 50;
        skill.consumed_mp = 0;
        skill
    };
    for expected in [1, 0] {
        cast(&mut app, caster, enemy, strike());
        assert_eq!(app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count(), expected);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn packed_monster_support_and_long_reuse() {
    use monster_support::Kind;
    let data = crate::world::packed_test_skills();
    let skill = |id| data.find_id(id).unwrap();
    for id in [10454, 10461, 10522, 10619, 10678, 31251, 31252, 31385, 33144] {
        assert_eq!(monster_support::kind(skill(id)), Some(Kind::Buff), "{id}");
    }
    for (id, flat, pct) in [(10618, 7500, 0), (30632, 20000, 0), (31253, 50000, 0), (32482, 0, 50)] {
        assert_eq!(monster_support::kind(skill(id)), Some(Kind::Heal(flat, pct)), "{id}");
    }
    for id in [10647, 25060, 31422] {
        assert_eq!(monster_support::kind(skill(id)), None);
    }
    assert_eq!(skill(10724).timings.cooldown, 10_000);
    let chars = WorldData::load_characters_for_test();
    let linked: std::collections::HashSet<_> = chars.iter().filter(|c| c.common.id.starts_with("MOB_"))
        .flat_map(|c| c.skills.iter().copied()).collect();
    let mut counts = [0usize; 3];
    for row in data.iter().filter(|s| linked.contains(&s.ref_id)) {
        let Some(effect) = monster_support::kind(row) else { continue };
        assert_eq!(row.group, 0, "{}", row.id);
        counts[match effect {
            Kind::Buff if row.target.contains(T::ALLY) => 1,
            Kind::Buff => 0,
            Kind::Heal(..) => 2,
        }] += 1;
    }
    assert_eq!(counts, [74, 28, 15]);
}
