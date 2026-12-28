//! Songs, dances and other skills that stay on: who gets them, what they cost
//! and what ends them, as the caster, the party and a bystander see it.
use super::*;
use crate::comp::status::ENDLESS;
use crate::game::{damage::handle_damage, party::Parties, toggles};
use silkroad_protocol::combat::PerformActionError;
use silkroad_protocol::world::{BuffAdded, SingleBuffRemoved};

const MUSIC: u32 = 0x4200_001d;
const DANCE: u32 = 0x5000_0023;

fn ext(tag: &str, values: &[u32]) -> SkillParam {
    SkillParam::Extension { tag: tag.into(), values: values.to_vec() }
}

/// A song or dance. `id` is a real one, so that the packet has its role byte.
fn toggle(id: u32, class: u32, layer: u32, mp: u32, effect: SkillParam) -> RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::ConsumeMana { duration: 5_000, amount: mp },
        SkillParam::AOE { origin: 2, area_type: 1, area_size: 700, unknown_type: 8, val1: 0, val2: 5 },
        ext("ovl2", &[layer]),
        effect,
    ]);
    (skill.ref_id, skill.group, skill.buff_interference) = (id, id, class);
    skill
}

fn guard(percent: u8) -> RefSkillData {
    toggle(9746, MUSIC, 30, 10, SkillParam::AbsorbDamage { level: 4, percent })
}

fn fixed(skill: RefSkillData) -> &'static RefSkillData {
    Box::leak(Box::new(skill))
}

fn stage() -> App {
    let mut app = arena();
    app.insert_resource(Navmesh::flat_for_test(field(0.).location().region()));
    app.add_systems(Update, (toggles::run, tick_status_and_buffs, handle_damage).chain());
    app
}

fn switch_on(app: &mut App, who: EntityReference, skill: &'static RefSkillData, token: u32) {
    app.world_mut().run_system_once(
        move |mut all: Query<&mut ActiveStatusEffects>, collector: Res<SynchronizationCollector>| {
            let mut status = all.get_mut(who.0).unwrap();
            toggles::start(who.0, who.1.unique_id, skill, &mut status, token, (100, 100), &collector);
        },
    ).unwrap();
}

fn status(app: &App, who: EntityReference) -> &ActiveStatusEffects {
    app.world().get(who.0).unwrap()
}

/// (skill, given by somebody else) of every effect on this player.
fn effects(app: &App, who: EntityReference) -> Vec<(u32, bool)> {
    status(app, who).buffs.iter().map(|b| (b.skill_id, b.origin.source.is_some())).collect()
}

/// (bearer, skill, own) of B0BD, and (0, 0, false) for a B072.
fn shown(peer: &DetachedPeer) -> Vec<(u32, u32, bool)> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| match packet.as_packet::<BuffAdded>() {
        Some(buff) => {
            assert_eq!(buff.remaining_ms, None, "no time for the client to count down");
            Some((buff.entity, buff.skill_id, buff.own))
        },
        None => packet.as_packet::<SingleBuffRemoved>().map(|_| (0, 0, false)),
    }).collect()
}

fn mp(app: &App, who: EntityReference) -> u32 {
    app.world().get::<Mana>(who.0).unwrap().current_mana
}

fn group(app: &mut App, members: &[EntityReference]) {
    let members: Vec<Entity> = members.iter().map(|m| m.0).collect();
    app.insert_resource(Parties::for_test(&members, 0));
}

#[test]
fn a_song_reaches_the_party_in_range_and_everybody_near_sees_whose_it_is() {
    let mut app = stage();
    let (bard, own) = player(&mut app, 1, 0, field(0.));
    let (near, partner) = player(&mut app, 2, 0, field(690.));
    let (far, _p3) = player(&mut app, 3, 0, field(710.));
    let (bystander, watcher) = player(&mut app, 4, 0, field(5.));
    group(&mut app, &[bard, near, far]);
    see(&mut app, bard, &[near, bystander]);
    see(&mut app, near, &[bard, bystander]);
    see(&mut app, bystander, &[bard, near]);
    switch_on(&mut app, bard, fixed(guard(20)), 50);
    step(&mut app, 10);
    assert_eq!(effects(&app, bard), [(9746, false)]);
    assert_eq!(effects(&app, near), [(9746, true)]);
    assert_eq!((effects(&app, far), effects(&app, bystander)), (vec![], vec![]));
    let start = vec![(1, 9746, true), (2, 9746, false)];
    for peer in [&own, &partner, &watcher] {
        assert_eq!(shown(peer), start);
    }
    // No 30 seconds any more, and nothing is told twice.
    for _ in 0..8 {
        step(&mut app, 4_999);
    }
    assert_eq!((effects(&app, near), status(&app, bard).buffs[0].remaining_ms), (vec![(9746, true)], ENDLESS));
    assert_eq!(shown(&watcher), []);
    // Out of range, and back.
    put(&mut app, near, field(701.));
    step(&mut app, 1_000);
    assert_eq!((effects(&app, near), shown(&watcher)), (vec![], vec![(0, 0, false)]));
    put(&mut app, near, field(0.));
    step(&mut app, 1_000);
    assert_eq!((effects(&app, near), shown(&watcher)), (vec![(9746, true)], vec![(2, 9746, false)]));
}

/// The client draws the music around the player whose list says that the song is their own.
#[test]
fn who_arrives_during_a_song_is_told_whose_it_is() {
    use silkroad_protocol::spawn::{EntityTypeSpawnData, GroupEntitySpawnData, GroupSpawnDataContent};
    let mut app = stage();
    app.init_resource::<crate::chat::guild_extras::Plates>().init_resource::<crate::chat::guild::Directory>();
    let (bard, _p1) = player(&mut app, 1, 0, field(0.));
    let (member, _p2) = player(&mut app, 2, 0, field(0.));
    group(&mut app, &[bard, member]);
    switch_on(&mut app, bard, fixed(guard(20)), 50);
    step(&mut app, 10);
    let (late, peer) = player(&mut app, 3, 0, field(5.));
    app.world_mut().get_mut::<Visibility>(late.0).unwrap().added_entities = vec![bard, member];
    app.world_mut().run_system_once(crate::game::visibility::player_visibility_update).unwrap();
    let lists: Vec<_> = std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.as_packet::<GroupEntitySpawnData>().cloned())
        .flat_map(|spawns| spawns.content)
        .filter_map(|spawn| match spawn {
            GroupSpawnDataContent::Spawn { data: EntityTypeSpawnData::Character { unique_id, entity_state, .. } } =>
                Some((unique_id, entity_state.active_buffs.iter().map(|buff| (buff.id, buff.own)).collect::<Vec<_>>())),
            _ => None,
        })
        .collect();
    assert_eq!(lists, [(1, vec![(9746, true)]), (2, vec![(9746, false)])]);
}

#[test]
fn upkeep_is_paid_every_five_seconds_until_the_mp_is_gone() {
    let mut app = stage();
    let (bard, own) = player(&mut app, 1, 0, field(0.));
    let (member, _p) = player(&mut app, 2, 0, field(0.));
    group(&mut app, &[bard, member]);
    let mut song = guard(20);
    let SkillParam::ConsumeMana { amount, .. } = &mut song.params[0] else { unreachable!() };
    *amount = 40;
    switch_on(&mut app, bard, fixed(song), 50);
    let mut left = vec![];
    for _ in 0..4 {
        step(&mut app, 4_999);
        left.push(mp(&app, bard));
        step(&mut app, 1);
        left.push(mp(&app, bard));
    }
    assert_eq!(left, [100, 60, 60, 20, 20, 20, 20, 20]);
    assert_eq!((effects(&app, bard), effects(&app, member), mp(&app, member)), (vec![], vec![], 100));
    assert_eq!(shown(&own), [(1, 9746, true), (0, 0, false)]);
    // A long frame owes every round.
    let mut app = stage();
    let (bard, _p) = player(&mut app, 1, 0, field(0.));
    switch_on(&mut app, bard, fixed(guard(20)), 50);
    step(&mut app, 25_000);
    assert_eq!(mp(&app, bard), 50);
}

#[test]
fn whatever_takes_the_bard_or_the_member_away_ends_the_effect() {
    use crate::game::recovery::Recovery;
    for case in ["bard dies", "bard travels", "bard signs out", "bard leaves", "member leaves", "member dies", "member travels", "other copy"] {
        let mut app = stage();
        let (bard, _p1) = player(&mut app, 1, 0, field(0.));
        let (member, _p2) = player(&mut app, 2, 0, field(0.));
        group(&mut app, &[bard, member]);
        switch_on(&mut app, bard, fixed(guard(20)), 50);
        step(&mut app, 10);
        assert_eq!(effects(&app, member).len(), 1);
        let on_bard = match case {
            "bard dies" => { put(&mut app, bard, Dead); false },
            "bard travels" => { put(&mut app, bard, Recovery::for_test()); false },
            "bard signs out" => { app.world_mut().despawn(bard.0); false },
            "bard leaves" => { group(&mut app, &[member]); true },
            "member leaves" => { group(&mut app, &[bard]); true },
            "member dies" => { put(&mut app, member, Dead); true },
            "member travels" => { put(&mut app, member, Recovery::for_test()); true },
            _ => {
                use crate::comp::pos::Copied;
                let place = field(0.);
                let copy = Copied::new(std::num::NonZeroU32::new(3).unwrap(), place.position());
                put(&mut app, member, place.inside(copy));
                true
            },
        };
        step(&mut app, 10);
        assert_eq!(effects(&app, member), [], "{case}");
        if case != "bard signs out" {
            assert_eq!(!effects(&app, bard).is_empty(), on_bard, "{case}");
        }
    }
}

#[test]
fn two_bards_give_one_effect_of_a_kind_and_the_stronger_one() {
    let mut app = stage();
    let (first, _p1) = player(&mut app, 1, 0, field(0.));
    let (second, _p2) = player(&mut app, 2, 0, field(0.));
    let (member, view) = player(&mut app, 3, 0, field(0.));
    group(&mut app, &[first, second, member]);
    switch_on(&mut app, first, fixed(guard(20)), 50);
    step(&mut app, 10);
    switch_on(&mut app, second, fixed(guard(20)), 40);
    for _ in 0..5 {
        step(&mut app, 1_000);
    }
    assert_eq!(status(&app, member).buffs[0].origin.source, Some(50), "an equal song changes nothing");
    assert_eq!(shown(&view), [(3, 9746, false)]);
    // The bards keep their own song and do not add the other one.
    assert_eq!((effects(&app, first), effects(&app, second)), (vec![(9746, false)], vec![(9746, false)]));
    assert_eq!(status(&app, member).after_absorption(100, false), 80);
    switch_on(&mut app, second, fixed(guard(30)), 60);
    step(&mut app, 10);
    assert_eq!(status(&app, member).after_absorption(100, false), 70);
    app.world_mut().despawn(second.0);
    step(&mut app, 10);
    assert_eq!(status(&app, member).after_absorption(100, false), 80);
    // Another kind goes on top.
    let mana = toggle(9757, MUSIC, 31, 1, SkillParam::AbsorbDamage { level: 8, percent: 23 });
    let (third, _p4) = player(&mut app, 4, 0, field(0.));
    group(&mut app, &[first, third, member]);
    switch_on(&mut app, third, fixed(mana), 70);
    step(&mut app, 10);
    assert_eq!(effects(&app, member), [(9746, true), (9757, true)]);
    assert_eq!((status(&app, member).after_absorption(100, false), status(&app, member).after_absorption(100, true)), (80, 77));
}

#[test]
fn a_song_reaches_eight_with_its_bard() {
    let mut app = stage();
    let all: Vec<_> = (1..=11).map(|uid| player(&mut app, uid, 0, field(uid as f32))).collect();
    let members: Vec<_> = all.iter().map(|(who, _)| *who).collect();
    group(&mut app, &members);
    switch_on(&mut app, members[0], fixed(guard(20)), 50);
    for _ in 0..3 {
        step(&mut app, 1_000);
        let with: Vec<bool> = members.iter().map(|who| !effects(&app, *who).is_empty()).collect();
        assert_eq!(with, (1..=11).map(|uid| uid <= 8).collect::<Vec<_>>());
    }
}

fn with_chance(mut skill: RefSkillData, chance: u32) -> &'static RefSkillData {
    skill.params.extend([ext("skc", &[15, 0, chance]), SkillParam::GetValue("MUCR".into())]);
    fixed(skill)
}

#[test]
fn an_attack_ends_the_song_and_a_hit_ends_it_with_its_chance() {
    // chance, resistance, who hits, damage, song goes on
    for (chance, resisted, attacks, damage, stays) in [
        (0, 0, true, 5, false),
        (0, 0, true, 0, false),
        (100, 0, false, 5, false),
        (100, 0, false, 0, true),
        (0, 0, false, 5, true),
        (80, 80, false, 5, true),
    ] {
        let mut app = stage();
        let (bard, _p) = player(&mut app, 1, 0, field(0.));
        let monster = mob(&mut app, 2, field(0.));
        switch_on(&mut app, bard, with_chance(guard(20), chance), 50);
        app.world_mut().get_mut::<ActiveStatusEffects>(bard.0).unwrap().attack_values.insert("MUCR".into(), resisted);
        let (from, to) = if attacks { (bard, monster) } else { (monster, bard) };
        hit(&mut app, from, to, damage, strike(vec![]));
        step(&mut app, 10);
        assert_eq!(!effects(&app, bard).is_empty(), stays, "{chance} {resisted} {attacks} {damage}");
    }
}

#[test]
fn a_member_who_fights_keeps_the_song_of_the_bard_and_cannot_switch_it_off() {
    let mut app = stage();
    let (bard, _p1) = player(&mut app, 1, 0, field(0.));
    let (member, _p2) = player(&mut app, 2, 0, field(0.));
    let monster = mob(&mut app, 3, field(0.));
    group(&mut app, &[bard, member]);
    switch_on(&mut app, bard, with_chance(guard(20), 100), 50);
    step(&mut app, 10);
    hit(&mut app, member, monster, 5, strike(vec![]));
    hit(&mut app, monster, member, 50, strike(vec![]));
    step(&mut app, 10);
    assert_eq!((effects(&app, bard).len(), effects(&app, member).len()), (1, 1));
    assert_eq!((hp(&app, member), mp(&app, member)), (60, 100), "a fifth is absorbed and costs no MP");
    let token = status(&app, member).buffs[0].token;
    let mut on_member = app.world_mut().get_mut::<ActiveStatusEffects>(member.0).unwrap();
    assert!(on_member.cancel_buff(token).is_none() && on_member.cancel_buff(9746).is_none());
    assert!(app.world_mut().get_mut::<ActiveStatusEffects>(bard.0).unwrap().cancel_buff(9746).is_some());
    step(&mut app, 10);
    assert_eq!(effects(&app, member), []);
}

#[test]
fn dances_need_music_and_block_each_other() {
    let dance = |id, bits| {
        let mut skill = toggle(id, DANCE, 56, 1, SkillParam::IncreaseDamage { phys: 10, mag: 0 });
        skill.params.push(SkillParam::RequiredState(bits));
        fixed(skill)
    };
    let world = {
        let mut skill = toggle(36760, 0, 99, 1, ext("ycdc", &[]));
        skill.params.retain(|p| !matches!(p, SkillParam::AOE { .. }));
        skill.params.push(SkillParam::RequiredState(128));
        fixed(skill)
    };
    let refusal = |app: &App, who, skill| toggles::refusal(skill, status(app, who)).map(|error: PerformActionError| format!("{error:?}"));
    let is = |name: &str| Some(name.to_string());
    let mut app = stage();
    let (bard, _p1) = player(&mut app, 1, 0, field(0.));
    let (dancer, _p2) = player(&mut app, 2, 0, field(0.));
    let song = fixed(guard(20));
    assert_eq!(refusal(&app, dancer, dance(9932, 96)), is("NoMusic"));
    assert_eq!(refusal(&app, dancer, world), is("NoOwnMusic"));
    assert_eq!(refusal(&app, bard, strike(vec![])), None);
    assert_eq!(refusal(&app, bard, song), None);
    group(&mut app, &[bard, dancer]);
    switch_on(&mut app, bard, song, 50);
    step(&mut app, 10);
    assert_eq!(refusal(&app, bard, song), is("BuffsIntersect"), "a second use");
    assert_eq!(refusal(&app, dancer, song), None, "the music of another bard is no obstacle");
    assert_eq!(refusal(&app, bard, dance(9932, 96)), is("BuffsIntersect"), "own music");
    assert_eq!(refusal(&app, dancer, world), is("BuffsIntersect"));
    assert_eq!(refusal(&app, dancer, dance(9932, 96)), None);
    switch_on(&mut app, dancer, dance(9932, 96), 60);
    step(&mut app, 10);
    assert_eq!(effects(&app, bard), [(9746, false), (9932, true)]);
    // The end of the music takes the dance along, for everybody.
    app.world_mut().get_mut::<ActiveStatusEffects>(bard.0).unwrap().cancel_buff(9746);
    step(&mut app, 10);
    step(&mut app, 10);
    assert_eq!((effects(&app, bard), effects(&app, dancer)), (vec![], vec![]));
    // Alone: the own song, Awesome World, and the dance under it.
    switch_on(&mut app, bard, song, 70);
    assert_eq!(refusal(&app, bard, world), None);
    switch_on(&mut app, bard, world, 71);
    assert_eq!(refusal(&app, bard, dance(36767, 64)), None);
    switch_on(&mut app, bard, dance(36767, 64), 72);
    step(&mut app, 10);
    assert_eq!(effects(&app, bard).len(), 3);
    app.world_mut().get_mut::<ActiveStatusEffects>(bard.0).unwrap().cancel_buff(9746);
    step(&mut app, 10);
    assert_eq!(effects(&app, bard), []);
}

#[test]
fn dances_save_mp_and_raise_heals() {
    let mut effects = ActiveStatusEffects::default();
    for (id, param) in [(9962, ext("dcmp", &[22])), (9953, ext("rhru", &[18, 0]))] {
        let skill = toggle(id, DANCE, id, 1, param);
        effects.buffs.push(crate::game::status::build_skill_buff(&skill, id, 100, 100));
    }
    effects.attack_values.insert("BDMD".into(), 10);
    let other = strike(vec![]);
    let bards = strike(vec![SkillParam::GetValue("BDMD".into())]);
    assert_eq!((toggles::mp_cost(&effects, other, 1_000), toggles::mp_cost(&effects, bards, 1_000)), (780, 702));
    assert_eq!(toggles::mp_cost(&ActiveStatusEffects::default(), bards, 7), 7);
    assert_eq!(toggles::heal_received(&effects, 1_000), 1_180);
}

#[test]
fn an_absorbed_hit_goes_back_without_the_absorbed_part() {
    use crate::game::reflect::reflect;
    let mut app = stage();
    app.add_systems(Update, reflect.before(handle_damage));
    let (bard, _p) = player(&mut app, 1, 0, field(0.));
    let monster = mob(&mut app, 2, field(0.));
    switch_on(&mut app, bard, fixed(guard(50)), 50);
    let mirror = dummy_skill(SkillType::Action, vec![ext("dmgr", &[100, 50, 0, 100])]);
    let mirror = crate::game::status::build_skill_buff(&mirror, 9, 100, 100);
    app.world_mut().get_mut::<ActiveStatusEffects>(bard.0).unwrap().buffs.push(mirror);
    hit(&mut app, monster, bard, 40, strike(vec![]));
    step(&mut app, 10);
    step(&mut app, 10);
    assert_eq!((hp(&app, bard), hp(&app, monster)), (80, 90));
}

fn wall(kinds: u8, health: u32, level: u8) -> &'static RefSkillData {
    let mut skill = dummy_skill(SkillType::Action, vec![
        SkillParam::ConsumeMana { duration: 5_000, amount: 40 },
        SkillParam::CreateWall { unknown: kinds, unknown_2: health, empty: 0, level },
    ]);
    (skill.ref_id, skill.group, skill.buff_interference) = (1168, 246, 0x0b);
    fixed(skill)
}

#[test]
fn a_wall_takes_hits_of_its_kind_until_it_breaks() {
    let magic = || strike(vec![SkillParam::Attack { kind: 10, phys: 0, min: 1, max: 1, mag: 0 }]);
    for (kinds, own_kind, other) in [(7, strike(vec![]), magic()), (11, magic(), strike(vec![]))] {
        let mut app = stage();
        let (mage, own) = player(&mut app, 1, 0, field(0.));
        let (friend, near) = player(&mut app, 2, 0, field(0.));
        let monster = mob(&mut app, 3, field(0.));
        group(&mut app, &[mage, friend]);
        see(&mut app, mage, &[friend]);
        see(&mut app, friend, &[mage]);
        switch_on(&mut app, mage, wall(kinds, 30, 100), 50);
        step(&mut app, 10);
        assert_eq!(effects(&app, friend), [], "around oneself");
        assert!(toggles::refusal(wall(11, 5, 5), status(&app, mage)).is_some(), "one wall at a time");
        hit(&mut app, monster, friend, 10, own_kind);
        hit(&mut app, monster, mage, 10, other);
        hit(&mut app, monster, mage, 40, own_kind);
        step(&mut app, 10);
        assert_eq!((hp(&app, mage), hp(&app, friend)), (90, 90));
        assert_eq!(status(&app, mage).buffs[0].origin.wall.unwrap().health, 10);
        // Ten health hold twenty of the next forty.
        hit(&mut app, monster, mage, 40, own_kind);
        step(&mut app, 10);
        assert_eq!((hp(&app, mage), effects(&app, mage)), (70, vec![]));
        for peer in [&own, &near] {
            assert_eq!(shown(peer), [(1, 1168, true), (0, 0, false)]);
        }
    }
}

#[test]
fn a_wall_needs_mp_and_goes_with_its_owner_and_returns_nothing() {
    use crate::game::reflect::reflect;
    let mut app = stage();
    app.add_systems(Update, reflect.before(handle_damage));
    let (mage, _p) = player(&mut app, 1, 0, field(0.));
    let monster = mob(&mut app, 2, field(0.));
    switch_on(&mut app, mage, wall(7, 1_000, 0), 50);
    let mirror = dummy_skill(SkillType::Action, vec![SkillParam::Duration(60_000), ext("dmgr", &[100, 100, 0, 100])]);
    let mirror = crate::game::status::build_skill_buff(&mirror, 9, 100, 100);
    app.world_mut().get_mut::<ActiveStatusEffects>(mage.0).unwrap().buffs.push(mirror);
    hit(&mut app, monster, mage, 40, strike(vec![]));
    step(&mut app, 10);
    step(&mut app, 10);
    assert_eq!((hp(&app, mage), hp(&app, monster)), (100, 100));
    step(&mut app, 10_000);
    assert_eq!((mp(&app, mage), effects(&app, mage).len()), (20, 2));
    step(&mut app, 5_000);
    assert_eq!((mp(&app, mage), effects(&app, mage)), (20, vec![(9001, false)]));
    switch_on(&mut app, mage, wall(7, 1_000, 0), 51);
    put(&mut app, mage, Dead);
    step(&mut app, 10);
    assert_eq!(effects(&app, mage), [(9001, false)]);
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_walls_hold_one_kind_of_damage() {
    let mut counts = (0, 0);
    for skill in crate::world::packed_test_skills().iter() {
        let Some((kinds, health, level)) = skill.params.iter().find_map(|p| match *p {
            SkillParam::CreateWall { unknown, unknown_2, level, .. } => Some((unknown, unknown_2, level)),
            _ => None,
        }) else { continue };
        let ice = skill.id.contains("_COLD_BINGBYEOK_");
        assert!(ice || skill.id.contains("_FIRE_HWABYEOK_"), "{}", skill.id);
        assert_eq!(kinds & 12, if ice { 4 } else { 8 }, "{}", skill.id);
        assert!(health >= 824 && (11..=123).contains(&level), "{}", skill.id);
        let (_, upkeep) = toggles::upkeep(skill).unwrap();
        assert!(upkeep > 0 && upkeep <= skill.consumed_mp / 4 + 1, "{}", skill.id);
        if ice { counts.0 += 1 } else { counts.1 += 1 }
    }
    assert_eq!(counts, (35, 30));
}

/// Every rank of the bard's songs and dances with the packed numbers.
#[test]
#[ignore = "requires local Media.pk2"]
fn packed_songs_and_dances_have_all_that_the_rules_read() {
    use silkroad_protocol::world::{buff_has_added_time, buff_has_role, buff_names_scorner};
    let skills = crate::world::packed_test_skills();
    let has = |skill: &RefSkillData, name: &str| skill.params.iter()
        .any(|p| matches!(p, SkillParam::Extension { tag, .. } if tag == name));
    let asks_for_time = |skill: &RefSkillData| skill.params.iter()
        .any(|p| matches!(p, SkillParam::GetValue(name) if ["RPBU", "STDU", "DTDR"].contains(&name.as_str())));
    let mut counts = (0, 0, 0, 0, 0);
    for skill in skills.iter() {
        assert_eq!(has(skill, "efta"), buff_has_role(skill.ref_id), "{}", skill.id);
        assert_eq!(has(skill, "hitm"), buff_names_scorner(skill.ref_id), "{}", skill.id);
        assert_eq!(asks_for_time(skill), buff_has_added_time(skill.ref_id), "{}", skill.id);
        let Some((every, mp)) = toggles::upkeep(skill) else { continue };
        assert!(every == 5_000 && mp > 0, "{}", skill.id);
        let mods = crate::game::status::build_skill_buff(skill, 1, 100, 100).mods;
        assert_eq!(mods.snow_shield_absorb_pct, 0., "{}", skill.id);
        let class = skill.buff_interference & 0xff;
        if class == 0x1d || class == 0x23 {
            assert_eq!(crate::game::action::party_area(skill), Some((700, 8)), "{}", skill.id);
            assert!(has(skill, "efta") && has(skill, "ovl2") && has(skill, "skc"), "{}", skill.id);
            let effect = mods.phy_atk_pct + mods.mag_atk_pct + mods.hit_rate_flat + mods.mp_saving_pct
                + mods.heal_received_pct + mods.absorb_physical_pct + mods.absorb_magical_pct;
            assert!(effect > 0., "{} does nothing", skill.id);
        }
        match (class, skill.id.contains("_DD")) {
            (0x1d, _) => counts.0 += 1,
            (0x23, false) => {
                counts.1 += 1;
                let half = skills.iter().filter(|other| other.params.iter().any(|p| matches!(p,
                    SkillParam::Extension { tag, values } if tag == "rpcs" && values[0] == skill.ref_id))).count();
                assert_eq!(half, 1, "{}", skill.id);
            },
            (0x23, true) => counts.2 += 1,
            (0x0b, _) => counts.3 += 1,
            _ => { assert!(has(skill, "ycdc"), "{}", skill.id); counts.4 += 1 },
        }
    }
    println!("songs, dances, dances under Awesome World, walls, Awesome World: {counts:?}");
    assert_eq!((counts.0, counts.4), (30, 6));
    assert_eq!(counts.1, counts.2);
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_bard_passives_set_the_values_that_songs_and_dances_ask_for() {
    let skills = crate::world::packed_test_skills();
    let passives = skills.iter().filter(|skill| matches!(skill.type_, SkillType::Passive) && skill.id.contains("_BARD_"));
    let values = toggles::bard_values(passives);
    let mut names: Vec<_> = values.iter().map(|(name, value)| (name.as_str(), *value)).collect();
    names.sort_unstable();
    assert_eq!(names, [("BDMD", 40), ("DSCR", 18), ("DSER", 200), ("MUCR", 18), ("MUER", 200)]);
}
