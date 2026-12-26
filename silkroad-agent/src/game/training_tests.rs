use super::*;
use crate::game::status::{build_skill_buff, tests::dummy_skill};
use silkroad_data::skilldata::SkillType;
use silkroad_data::skilldata::RefSkillData;
use crate::agent::state::AgentStateQueue;
use crate::comp::{damage::DamageReceiver, player::Player, pos::Position, GameEntity, Health, Mana};
use bevy::prelude::*;
use silkroad_game_base::{GlobalPosition, Heading};

fn asks(names: &[&str], mut params: Vec<SkillParam>) -> RefSkillData {
    params.extend(names.iter().map(|name| SkillParam::GetValue((*name).into())));
    dummy_skill(SkillType::Action, params)
}

fn trained(values: &[(&str, u32)]) -> ActiveStatusEffects {
    ActiveStatusEffects {
        attack_values: values.iter().map(|&(name, value)| (name.into(), value)).collect(),
        ..Default::default()
    }
}

#[test]
fn a_value_counts_only_for_skills_that_ask() {
    let status = trained(&[("WIMD", 20), ("WIRU", 50), ("E2AH", 39), ("BSHP", 100), ("DTDR", 100), ("SAAA", 7)]);
    let spell = asks(&["WIMD", "WIRU"], vec![]);
    assert_eq!((saved_mp(&status, &spell), reach(Some(&status), &spell)), (20, 50.0));
    assert_eq!((hit_rate(Some(&status), &spell), drain(Some(&status), &spell)), (0.0, 0));
    assert_eq!(hit_rate(Some(&status), &asks(&["E2AH"], vec![])), 39.0);
    assert_eq!(longer(&status, &asks(&["DTDR"], vec![])), 100);
    assert_eq!(chaos(&status, &asks(&["SAAA"], vec![])), 7);
    assert_eq!((reach(None, &spell), drain(None, &spell)), (0.0, 0));
    assert_eq!(crate::game::toggles::mp_cost(&status, &spell, 200), 160);
    assert_eq!(crate::game::toggles::mp_cost(&status, &asks(&[], vec![]), 200), 200);
}

#[test]
fn heals_grow_after_the_weapon_was_added() {
    let mut cleric = trained(&[("HLRU", 20)]);
    cleric.weapon_attack = [0.0, 100.0];
    let heal = asks(&["HLRU"], vec![SkillParam::MWHH(150)]);
    assert_eq!(crate::game::hostility::heal_amount(&heal, Some(&cleric), 850, 10), (1_200, 10));
    assert_eq!(crate::game::hostility::heal_amount(&heal, None, 850, 10), (850, 10));
}

#[test]
fn a_dagger_strikes_harder_only_out_of_hiding() {
    let mut rogue = trained(&[("DGAA", 500)]);
    let stab = asks(&["DGAA"], vec![]);
    assert_eq!(ambush(Some(&rogue), &stab), 0.0);
    rogue.ambush = true;
    assert_eq!(ambush(Some(&rogue), &stab), 500.0);
    assert_eq!(ambush(Some(&rogue), &asks(&[], vec![])), 0.0);
}

#[test]
fn blessings_and_poisoned_blades_take_the_values_of_the_caster() {
    let caster = trained(&[("HLFS", 17), ("HLBP", 149), ("RPDU", 1_000), ("RPTU", 150), ("RPBU", 4_000)]).attack_values;
    let strength = asks(&["HLFS"], vec![SkillParam::Duration(1_800_000), SkillParam::Extension { tag: "stri".into(), values: vec![51, 50] }]);
    let mut buff = build_skill_buff(&strength, 1, 1, 1);
    let before = buff.mods.strength.0;
    improve(&mut buff, &strength, &caster);
    assert_eq!((buff.mods.strength.0, buff.mods.phy_def_flat), (before + 17, 0.0));

    let blade = asks(&["RPDU", "RPTU", "RPBU"], vec![SkillParam::Duration(12_000)]);
    let mut buff = build_skill_buff(&blade, 1, 1, 1);
    buff.imbue_states = vec![(BadStatusType::Poison, 20, 200, 12_000, 1_964), (BadStatusType::Burn, 20, 10, 10_000, 5)];
    improve(&mut buff, &blade, &caster);
    assert_eq!(buff.remaining_ms, 16_000);
    assert_eq!(buff.imbue_states, [(BadStatusType::Poison, 20, 255, 12_000, 2_964), (BadStatusType::Burn, 20, 10, 10_000, 5)]);
}

fn world() -> App {
    let mut app = App::new();
    let region = place(0.).position().region();
    app.init_resource::<Time>()
        .init_resource::<crate::game::party::Parties>()
        .init_resource::<crate::game::pulses::Pulses>()
        .init_resource::<crate::sync::SynchronizationCollector>()
        .init_resource::<crate::world::EntityLookup>()
        .init_resource::<crate::ext::ActionIdCounter>()
        .insert_resource(crate::ext::Navmesh::flat_for_test(region))
        .add_message::<crate::event::DamageReceiveEvent>()
        .add_message::<crate::event::EntityDeath>()
        .add_systems(Update, (crate::game::pulses::tick, crate::game::status::tick_status_and_buffs).chain());
    app
}

fn place(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn member(app: &mut App, uid: u32, x: f32, hp: u32) -> Entity {
    let mut health = Health::new(1_000);
    health.reduce(1_000 - hp);
    let mut mana = Mana::with_max(1_000);
    mana.current_mana = 1_000;
    app.world_mut().spawn((
        GameEntity { unique_id: uid, ref_id: 1907 }, place(x), health, mana, Player::for_test("member"),
        ActiveStatusEffects::default(), DamageReceiver::default(), AgentStateQueue::default(),
    )).id()
}

fn step(app: &mut App, ms: u64) {
    app.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(ms));
    app.update();
}

#[test]
fn recovery_division_heals_the_weakest_member_at_every_step() {
    let mut app = world();
    let [cleric, warrior, mage, away] =
        [(1, 0., 900), (2, 50., 500), (3, 80., 600), (4, 900., 100)].map(|(uid, x, hp)| member(&mut app, uid, x, hp));
    app.insert_resource(crate::game::party::Parties::for_test(&[cleric, warrior, mage, away], 0));
    let skill: &'static _ = Box::leak(Box::new(asks(&[], vec![
        SkillParam::Duration(15_000), SkillParam::Interval(5_000),
        SkillParam::AOE { origin: 1, area_type: 1, area_size: 300, unknown_type: 1, val1: 0, val2: 5 },
        SkillParam::Extension { tag: "eshp".into(), values: vec![1] },
        SkillParam::Heal { hp_abs: 200, hp_percentage: 0, mp_abs: 0, mp_percentage: 0 },
    ])));
    let cycle = crate::game::pulses::Cycle::new(skill, (200, 0)).unwrap();
    app.world_mut().get_mut::<ActiveStatusEffects>(cleric).unwrap().buffs.push(build_skill_buff(skill, 9, 1_000, 1_000));
    app.world_mut().resource_mut::<crate::game::pulses::Pulses>().heal(cleric, cleric, 100, 9, 15_000, &cycle);
    let hp = |app: &App| [cleric, warrior, mage, away].map(|e| app.world().get::<Health>(e).unwrap().current_health);
    step(&mut app, 4_000);
    assert_eq!(hp(&app), [900, 500, 600, 100]);
    step(&mut app, 1_000);
    assert_eq!(hp(&app), [900, 700, 600, 100], "the member out of reach gets nothing");
    step(&mut app, 5_000);
    assert_eq!(hp(&app), [900, 700, 800, 100]);
    step(&mut app, 4_999);
    step(&mut app, 1);
    assert_eq!(hp(&app), [900, 900, 800, 100]);
    step(&mut app, 5_000);
    assert_eq!(hp(&app), [900, 900, 800, 100], "it is over");
}

#[test]
fn a_buff_with_a_price_takes_it_when_it_runs_out() {
    let mut app = world();
    let player = member(&mut app, 1, 0., 800);
    let extension = |tag: &str, percent| SkillParam::Extension { tag: tag.into(), values: vec![percent] };
    let skill = asks(&[], vec![SkillParam::Duration(2_000), extension("chcr", 50), extension("cmcr", 30)]);
    app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().buffs.push(build_skill_buff(&skill, 9, 1_000, 1_000));
    let left = |app: &App| (app.world().get::<Health>(player).unwrap().current_health, app.world().get::<Mana>(player).unwrap().current_mana);
    step(&mut app, 1_000);
    assert_eq!(left(&app), (800, 1_000));
    step(&mut app, 1_000);
    assert_eq!(left(&app), (400, 700));
}

#[test]
fn mana_dry_leaves_the_state_that_slows_mp_potions() {
    let skill = asks(&[], vec![SkillParam::Extension { tag: "csmp".into(), values: vec![30_000, 80, 7, 50, 50, 5] }]);
    assert_eq!(crate::game::status::extract_skill_debuffs(&skill), [(BadStatusType::Combustion, 80, 7, 30_000, 0)]);
}

/// Every value has a passive that sets it and a skill that asks for it, and the
/// server reads both. The poisoned blade really carries its poison.
#[test]
#[ignore = "requires local Media.pk2"]
fn packed_passives_reach_their_skills() {
    let skills = crate::world::packed_test_skills();
    let set = values(skills.iter().filter(|skill| skill.id.starts_with("SKILL_EU_") && matches!(skill.type_, SkillType::Passive)));
    for name in NAMES {
        assert!(set.get(name).is_some_and(|&value| value > 0), "nobody sets {name}");
        assert!(skills.iter().any(|skill| skill.id.starts_with("SKILL_EU_") && gain(&set, skill, name) > 0), "nobody asks for {name}");
    }
    assert_eq!((set["HLRU"], set["WIMD"], set["WIRU"], set["DTDR"]), (20, 20, 50, 100));
    let blade = skills.iter().find(|skill| skill.id == "SKILL_EU_ROG_POISONA_BLADE_A_01").unwrap();
    let mut buff = build_skill_buff(blade, 1, 1, 1);
    let old = buff.imbue_states.clone();
    improve(&mut buff, blade, &set);
    assert!(buff.is_imbue && !old.is_empty() && buff.imbue_states[0].4 > old[0].4, "{old:?} {:?}", buff.imbue_states);
    let division = skills.iter().find(|skill| skill.id == "SKILL_EU_CLERIC_RECOVERYA_GROUP_A_01").unwrap();
    assert_eq!(crate::game::pulses::seeks_weakest(division), Some(250));
    let hymn = skills.iter().find(|skill| skill.id == "SKILL_EU_CLERIC_HEALA_CYCLE_A_01").unwrap();
    assert_eq!(crate::game::pulses::seeks_weakest(hymn), None);
}
