//! Links between two players: who pays, who gains and what ends them.
use super::*;
use crate::comp::status::ActiveSkillBuff;
use crate::game::{damage::handle_damage, links, party::Parties};
use silkroad_protocol::world::{BuffAdded, SingleBuffRemoved};

fn link(id: u32, kind: u8, range: u32, class: u32, tag: &str, values: &[u32]) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::Linked { level: kind, distance: std::num::NonZeroU32::new(range), max_links: 2, damage_share: true },
        SkillParam::Duration(300_000),
        SkillParam::Extension { tag: tag.into(), values: values.to_vec() },
    ]);
    (skill.ref_id, skill.group, skill.buff_interference) = (id, id, class);
    Box::leak(Box::new(skill))
}
fn quota() -> &'static RefSkillData { link(7212, 0, 1500, 0x4b, "lkdd", &[60]) }
fn fence() -> &'static RefSkillData { link(7217, 1, 1500, 0x28, "lkdr", &[4, 50, 0]) }
fn magic_fence() -> &'static RefSkillData { link(7232, 2, 1500, 0x29, "lkdr", &[8, 50, 0]) }
fn protect() -> &'static RefSkillData { link(7246, 3, 1500, 0x2a, "lkag", &[75, 0]) }
fn mana_switch() -> &'static RefSkillData { link(24986, 15, 700, 0, "lkdh", &[0, 50, 15]) }

fn stage() -> App {
    let mut app = arena();
    app.insert_resource(Navmesh::flat_for_test(field(0.).location().region()));
    app.add_systems(Update, (links::run, tick_status_and_buffs, handle_damage).chain());
    app
}

fn tie(app: &mut App, skill: &'static RefSkillData, caster: EntityReference, target: EntityReference) {
    app.world_mut().run_system_once(move |mut all: Query<&mut ActiveStatusEffects>, ids: Res<ActionIdCounter>,
                                          collector: Res<SynchronizationCollector>| {
        links::start(skill, (caster.0, caster.1.unique_id), (target.0, target.1.unique_id), &ids, &collector,
            |entity, change| change(&mut all.get_mut(entity).unwrap()));
    }).unwrap();
}

fn group(app: &mut App, members: &[EntityReference]) {
    let members: Vec<Entity> = members.iter().map(|m| m.0).collect();
    app.insert_resource(Parties::for_test(&members, 0));
}

fn buffs(app: &App, who: EntityReference) -> &[ActiveSkillBuff] {
    &app.world().get::<ActiveStatusEffects>(who.0).unwrap().buffs
}

fn spell(kind: u32) -> &'static RefSkillData {
    strike(vec![SkillParam::Attack { kind, phys: 0, min: 1, max: 1, mag: 0 }])
}

const SWING: u32 = 5;
const MAGIC: u32 = 10;

#[test]
fn both_sides_and_a_bystander_see_a_link_start_and_end() {
    let mut app = stage();
    let (guard, own) = player(&mut app, 1, 0, field(0.));
    let (ward, partner) = player(&mut app, 2, 0, field(0.));
    let (bystander, watcher) = player(&mut app, 3, 0, field(0.));
    group(&mut app, &[guard, ward]);
    see(&mut app, guard, &[ward, bystander]);
    see(&mut app, ward, &[guard, bystander]);
    see(&mut app, bystander, &[guard, ward]);
    tie(&mut app, fence(), guard, ward);
    step(&mut app, 10);
    let told = |peer: &DetachedPeer| {
        let (mut added, mut gone) = (vec![], vec![]);
        while let Some(packet) = peer.sent() {
            if let Some(buff) = packet.as_packet::<BuffAdded>() {
                assert_eq!((buff.skill_id, buff.remaining_ms), (7217, Some(300_000)));
                added.push((buff.entity, buff.token));
            } else if let Some(buff) = packet.as_packet::<SingleBuffRemoved>() {
                gone.push(buff.token);
            }
        }
        gone.sort_unstable();
        (added, gone)
    };
    let tokens = [buffs(&app, guard)[0].token, buffs(&app, ward)[0].token];
    assert_ne!(tokens[0], tokens[1]);
    for peer in [&own, &partner, &watcher] {
        assert_eq!(told(peer), (vec![(1, tokens[0]), (2, tokens[1])], vec![]));
    }
    // Either side may cancel. The other one follows.
    let mut status = app.world_mut().get_mut::<ActiveStatusEffects>(ward.0).unwrap();
    assert!(status.cancel_buff(tokens[1]).is_some());
    step(&mut app, 10);
    assert_eq!(told(&watcher), (vec![], vec![tokens[0]]));
    assert!(buffs(&app, guard).is_empty() && buffs(&app, ward).is_empty());
}

#[test]
fn a_fence_moves_its_kind_of_damage_and_nothing_is_lost() {
    for (skill, kind, left) in [
        (fence(), SWING, (80, 80)), (fence(), MAGIC, (100, 60)),
        (magic_fence(), SWING, (100, 60)), (magic_fence(), MAGIC, (80, 80)),
    ] {
        let mut app = stage();
        let (guard, _g) = player(&mut app, 1, 0, field(0.));
        let (ward, _w) = player(&mut app, 2, 0, field(0.));
        let monster = mob(&mut app, 3, field(0.));
        group(&mut app, &[guard, ward]);
        tie(&mut app, skill, guard, ward);
        hit(&mut app, monster, ward, 40, spell(kind));
        step(&mut app, 10);
        assert_eq!((hp(&app, guard), hp(&app, ward)), left);
        // It works in one direction.
        hit(&mut app, monster, guard, 10, spell(kind));
        step(&mut app, 10);
        assert_eq!((hp(&app, guard), hp(&app, ward)), (left.0 - 10, left.1));
    }
}

#[test]
fn moved_damage_never_kills_and_never_moves_again() {
    let mut app = stage();
    let (first, _a) = player(&mut app, 1, 0, field(0.));
    let (second, _b) = player(&mut app, 2, 0, field(0.));
    let (third, _c) = player(&mut app, 3, 0, field(0.));
    let monster = mob(&mut app, 4, field(0.));
    group(&mut app, &[first, second, third]);
    // A ring: 1 guards 2, 2 guards 3 and 3 guards 1.
    for (guard, ward) in [(first, second), (second, third), (third, first)] {
        app.world_mut().run_system_once(move |mut all: Query<&mut ActiveStatusEffects>, ids: Res<ActionIdCounter>,
                                              collector: Res<SynchronizationCollector>| {
            let mut skill = 0;
            links::start(link(7217 + guard.1.unique_id, 1, 1500, 0, "lkdr", &[4, 50, 0]), (guard.0, guard.1.unique_id),
                (ward.0, ward.1.unique_id), &ids, &collector, |entity, change| { skill += 1; change(&mut all.get_mut(entity).unwrap()) });
            assert_eq!(skill, 2);
        }).unwrap();
    }
    hit(&mut app, monster, second, 40, spell(SWING));
    step(&mut app, 10);
    assert_eq!([first, second, third].map(|who| hp(&app, who)), [80, 80, 100]);
    app.world_mut().get_mut::<Health>(first.0).unwrap().reduce(75);
    hit(&mut app, monster, second, 60, spell(SWING));
    step(&mut app, 10);
    // The guard has 5 left and gives 4. The other 56 stay with the victim.
    assert_eq!([first, second, third].map(|who| hp(&app, who)), [1, 24, 100]);
    assert!(app.world_mut().resource_mut::<Messages<EntityDeath>>().drain().next().is_none());
}

#[test]
fn a_quota_spreads_evenly_over_the_party_in_reach() {
    let mut app = stage();
    let (guard, _a) = player(&mut app, 1, 0, field(0.));
    let (ward, _b) = player(&mut app, 2, 0, field(0.));
    let (near, _c) = player(&mut app, 3, 0, field(0.));
    let (far, _d) = player(&mut app, 4, 0, field(1_501.));
    let (dead, _e) = player(&mut app, 5, 0, field(0.));
    let (stranger, _f) = player(&mut app, 6, 0, field(0.));
    let monster = mob(&mut app, 7, field(0.));
    put(&mut app, dead, Dead);
    group(&mut app, &[guard, ward, near, far, dead]);
    tie(&mut app, quota(), guard, ward);
    hit(&mut app, monster, ward, 50, spell(MAGIC));
    step(&mut app, 10);
    // 60 percent of 50 are 30, ten for each of the three in reach.
    assert_eq!([guard, ward, near, far, dead, stranger].map(|who| hp(&app, who)), [90, 70, 90, 100, 100, 100]);
}

/// Red hits a blue player whose guard has no cape, wears the same cape as the
/// attacker, or stands on the side of the victim.
#[test]
fn a_link_carries_no_damage_to_somebody_the_attacker_may_not_harm() {
    for (cape, left) in [(0, (100, 60)), (1, (100, 60)), (2, (80, 80))] {
        for skill in [fence(), link(7212, 0, 1500, 0x4b, "lkdd", &[100])] {
            let mut app = stage();
            let (guard, _g) = player(&mut app, 1, cape, field(0.));
            let (ward, _w) = player(&mut app, 2, 2, field(0.));
            let (enemy, _e) = player(&mut app, 3, 1, field(0.));
            group(&mut app, &[guard, ward]);
            tie(&mut app, skill, guard, ward);
            hit(&mut app, enemy, ward, 40, spell(SWING));
            step(&mut app, 10);
            assert_eq!((hp(&app, guard), hp(&app, ward)), left, "{cape}");
        }
    }
}

#[test]
fn protect_moves_hostility_but_not_the_share_of_the_kill() {
    let mut app = stage();
    let (guard, _g) = player(&mut app, 1, 0, field(0.));
    let (ward, _w) = player(&mut app, 2, 0, field(0.));
    let monster = mob(&mut app, 3, field(0.));
    group(&mut app, &[guard, ward]);
    tie(&mut app, protect(), guard, ward);
    hit(&mut app, ward, monster, 40, spell(SWING));
    step(&mut app, 10);
    let receiver = app.world().get::<DamageReceiver>(monster.0).unwrap();
    assert_eq!(receiver.highest_threat_attacker(Some(2)), Some(1));
    assert_eq!((receiver.total_damage_of(2), receiver.total_damage_of(1)), (40, 0));
    assert_eq!(receiver.all_attackers().collect::<Vec<_>>(), [2]);
}

#[test]
fn mana_switch_turns_damage_of_the_partner_into_mp_of_the_bard() {
    let mut app = stage();
    let (bard, _g) = player(&mut app, 1, 0, field(0.));
    let (fighter, _w) = player(&mut app, 2, 0, field(0.));
    let monster = mob(&mut app, 3, field(0.));
    // No party is needed.
    tie(&mut app, mana_switch(), bard, fighter);
    let mp = |app: &App| app.world().get::<Mana>(bard.0).unwrap().current_mana;
    app.world_mut().get_mut::<Mana>(bard.0).unwrap().spend(100);
    hit(&mut app, fighter, monster, 20, spell(SWING));
    step(&mut app, 10);
    assert_eq!(mp(&app), 10);
    hit(&mut app, fighter, monster, 60, spell(SWING));
    step(&mut app, 10);
    assert_eq!(mp(&app), 25, "at most 15 at once");
    hit(&mut app, bard, monster, 10, spell(SWING));
    step(&mut app, 10);
    // Overkill gives nothing: ten health were left.
    hit(&mut app, fighter, monster, 90, spell(SWING));
    step(&mut app, 10);
    assert_eq!(mp(&app), 30);
}

#[test]
fn mana_switch_on_a_monster_feeds_the_bard_until_it_dies() {
    let mut app = stage();
    let (bard, _g) = player(&mut app, 1, 0, field(0.));
    let (victim, _w) = player(&mut app, 2, 0, field(0.));
    let monster = mob(&mut app, 3, field(0.));
    tie(&mut app, mana_switch(), bard, monster);
    let mp = |app: &App| app.world().get::<Mana>(bard.0).unwrap().current_mana;
    app.world_mut().get_mut::<Mana>(bard.0).unwrap().spend(100);
    let before = mp(&app);
    hit(&mut app, monster, victim, 20, spell(SWING));
    step(&mut app, 10);
    assert_eq!(mp(&app), before + 10);
    // Damage that it takes gives nothing.
    hit(&mut app, victim, monster, 20, spell(SWING));
    step(&mut app, 10);
    assert_eq!((mp(&app), buffs(&app, bard).len(), buffs(&app, monster).len()), (before + 10, 1, 1));
    hit(&mut app, victim, monster, 1_000, spell(SWING));
    step(&mut app, 10);
    step(&mut app, 10);
    assert!(buffs(&app, bard).is_empty());
}

#[test]
fn a_link_ends_for_both_with_either_side() {
    use crate::game::recovery::Recovery;
    for side in [0, 1] {
        for case in ["stays", "dies", "travels", "signs out", "walks away", "leaves the party", "time"] {
            let mut app = stage();
            let (guard, _g) = player(&mut app, 1, 0, field(0.));
            let (ward, _w) = player(&mut app, 2, 0, field(0.));
            let monster = mob(&mut app, 3, field(0.));
            group(&mut app, &[guard, ward]);
            tie(&mut app, fence(), guard, ward);
            let (gone, other) = if side == 0 { (guard, ward) } else { (ward, guard) };
            let mut wait = 10;
            match case {
                "dies" => hit(&mut app, monster, gone, 1_000, spell(MAGIC)),
                "travels" => put(&mut app, gone, Recovery::for_test()),
                "signs out" => { app.world_mut().despawn(gone.0); },
                "walks away" => put(&mut app, gone, field(1_501.)),
                "leaves the party" => group(&mut app, &[other]),
                "time" => wait = 300_000,
                _ => {},
            }
            step(&mut app, wait);
            step(&mut app, 10);
            assert_eq!(buffs(&app, other).len(), usize::from(case == "stays"), "{case} {side}");
            if case != "signs out" {
                assert_eq!(buffs(&app, gone).len(), usize::from(case == "stays"), "{case} {side}");
            }
        }
    }
}

#[test]
fn a_link_needs_another_member_and_there_is_one_of_a_kind() {
    let mut world = World::new();
    let [a, b, c] = std::array::from_fn(|_| world.spawn_empty().id());
    let none = ActiveStatusEffects::default();
    let why = |skill, grouped, caster, target| links::refusal(skill, grouped, caster, target).map(|e| format!("{e:?}"));
    let is = |name: &str| Some(name.to_string());
    assert_eq!(why(strike(vec![]), false, (a, &none), (a, &none)), None);
    for skill in [quota(), fence(), magic_fence(), protect(), mana_switch()] {
        assert_eq!(why(skill, true, (a, &none), (a, &none)), is("InvalidTarget"));
        assert_eq!(why(skill, true, (a, &none), (b, &none)), None);
    }
    assert_eq!(why(fence(), false, (a, &none), (b, &none)), is("InvalidTarget"));
    assert_eq!(why(mana_switch(), false, (a, &none), (b, &none)), None);
    let mut app = stage();
    let (guard, _g) = player(&mut app, 1, 0, field(0.));
    let (ward, _w) = player(&mut app, 2, 0, field(0.));
    for skill in [fence(), mana_switch()] {
        tie(&mut app, skill, guard, ward);
    }
    let status = |who: EntityReference| app.world().get::<ActiveStatusEffects>(who.0).unwrap();
    assert_eq!(why(fence(), true, (guard.0, status(guard)), (c, &none)), is("BuffsIntersect"));
    assert_eq!(why(fence(), true, (c, &none), (ward.0, status(ward))), is("BuffsIntersect"));
    assert_eq!(why(fence(), true, (ward.0, status(ward)), (c, &none)), is("BuffsIntersect"), "no chain");
    assert_eq!(why(magic_fence(), true, (guard.0, status(guard)), (ward.0, status(ward))), None);
    // The bard may cast again, another bard may not.
    assert_eq!(why(mana_switch(), true, (guard.0, status(guard)), (ward.0, status(ward))), None);
    assert_eq!(why(mana_switch(), true, (c, &none), (ward.0, status(ward))), is("BuffsIntersect"));
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_links_have_one_of_five_effects() {
    use crate::game::links::Effect;
    let mut counts = [0; 6];
    for skill in crate::world::packed_test_skills().iter() {
        let family = ["_DAMAGE_DIVIDE_A_", "_GUARDA_DIVIDE_A_", "_GUARDA_PHYSICAL_A_", "_GUARDA_MAGIC_A_", "_GUARDA_AGGRO_A_",
            "_BATTLAA_MPSTEAL_", "_SOULA_STUNLINK_"].iter().any(|name| skill.id.contains(name));
        let Some((effect, range)) = links::of(skill) else {
            assert!(!family, "{} has no effect", skill.id);
            continue;
        };
        assert!(family, "{} is no link of a player", skill.id);
        assert!(crate::game::status::is_buff_or_imbue_skill(skill), "{}", skill.id);
        let (kind, reach, percent) = match effect {
            Effect::Spread(percent) => (0, 1500., percent),
            Effect::Shield { magical: false, percent } => (1, 1500., percent),
            Effect::Shield { magical: true, percent } => (2, 1500., percent),
            Effect::Hostility(percent) => (3, 1500., percent),
            Effect::Mana { percent, most } => { assert!(most > 0); (4, 700., percent) },
            Effect::Horror { reach: 150, chance, level: 1.., duration_ms: 3_000 | 5_000 } => (5, 1500., u32::from(chance)),
            Effect::Horror { .. } => panic!("{}: {effect:?}", skill.id),
        };
        assert!(range == reach && (18..=75).contains(&percent), "{}", skill.id);
        counts[kind] += 1;
    }
    assert_eq!(counts, [20, 15, 14, 14, 26, 12]);
}
