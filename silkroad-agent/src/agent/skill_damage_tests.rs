//! Average damage with and without the skill effects, on the real 1.696 data.
use super::*;
use crate::comp::status::ActiveSkillBuff;
use crate::world::{packed_test_items, packed_test_skills, WorldData};
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{BadStatusType, CombatStatModifiers, MainInventorySlot, Stats};

const ROLLS: u32 = 6000;

pub(super) fn skill(code: &str) -> &'static RefSkillData {
    packed_test_skills().iter().find(|s| s.id == code).unwrap_or_else(|| panic!("{code}"))
}

/// A normal monster of this level with the median physical defence.
fn mob(level: u8) -> &'static RefCharacterData {
    let mut all: Vec<_> = WorldData::load_characters_for_test()
        .iter()
        .filter(|c| c.level == level && c.common.id.starts_with("MOB_") && c.phy_def > 0.0 && c.hit_rate > 0.0)
        .filter(|c| matches!(c.rarity.kind(), EntityRarityType::Normal))
        // Hunters and thieves wear the armour of players.
        .filter(|c| !["NPC", "THIEF", "HUNTER"].iter().any(|part| c.common.id.contains(part)))
        .collect();
    all.sort_by(|a, b| a.phy_def.total_cmp(&b.phy_def).then(a.common.ref_id.cmp(&b.common.ref_id)));
    all[all.len() / 2]
}

/// A European fighter in plain armour of this degree.
pub(super) struct Fighter {
    level: Leveled,
    points: StatPoints,
    mastery: MasteryKnowledge,
    bag: PlayerInventory,
    id: GameEntity,
    pub status: ActiveStatusEffects,
}

impl Fighter {
    pub fn new(level: u8, degree: u8) -> Self {
        let mut bag = PlayerInventory::for_test(45);
        let kinds = ["M_HEAVY", "SWORD"];
        for (raw, part) in [(0, "HA"), (1, "BA"), (2, "SA"), (3, "AA"), (4, "LA"), (5, "FA"), (6, "")] {
            let code = if part.is_empty() {
                format!("ITEM_EU_{}_{degree:02}_A", kinds[1])
            } else {
                format!("ITEM_EU_{}_{degree:02}_{part}_A", kinds[0])
            };
            let reference = packed_test_items().iter().find(|i| i.common.id == code).unwrap_or_else(|| panic!("{code}"));
            bag.set_item(MainInventorySlot::from_raw(raw).unwrap(), Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference,
                type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
                variance: None,
            }).unwrap();
        }
        // Three points a level, all in strength.
        let points = StatPoints::new(
            Stats::new_preallocated(20 + (u16::from(level) - 1) * 4, 20 + u16::from(level) - 1), 0);
        Self {
            level: Leveled::new(level, level),
            points,
            mastery: MasteryKnowledge::new(&[(1, level)]),
            bag,
            id: GameEntity { unique_id: 1, ref_id: 14875 },
            status: ActiveStatusEffects::default(),
        }
    }

    pub fn hits(&self, skill: &RefSkillData, target: &RefCharacterData, status: &ActiveStatusEffects) -> f64 {
        let strength = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        average(|| compute_combat_damage(
            &self.id, skill, Some(&self.bag), None, Some(&self.level), Some(&self.points), Some(&self.mastery),
            Some(&self.status),
            &GameEntity { unique_id: 2, ref_id: target.common.ref_id }, Some(&strength), None, None, None, None,
            Some(status),
        ))
    }

    pub fn is_hit(&self, skill: &RefSkillData, source: &RefCharacterData, status: &ActiveStatusEffects) -> f64 {
        let strength = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        average(|| compute_combat_damage(
            &GameEntity { unique_id: 2, ref_id: source.common.ref_id }, skill, None, Some(&strength), None, None, None,
            Some(status), &self.id, None, Some(&self.level), Some(&self.points), Some(&self.bag), Some(&self.mastery),
            Some(&self.status),
        ))
    }
}

/// Learns the best rank of a passive for this level.
fn learn(player: &mut Fighter, code: &str, value: u32) {
    use silkroad_data::skilldata::SkillParam;
    let passive = packed_test_skills().iter().find(|s| s.id.starts_with(code)
        && s.params.iter().any(|p| matches!(p, SkillParam::SetValue { value: v, .. } if *v == value))).unwrap();
    player.status.attack_values = crate::game::passive::attack_values([passive].into_iter());
}

fn average(mut hit: impl FnMut() -> ComputedHit) -> f64 {
    (0..ROLLS).map(|_| f64::from(hit().amount)).sum::<f64>() / f64::from(ROLLS)
}

fn cursed(kind: BadStatusType, amount: u32) -> ActiveStatusEffects {
    let mut status = ActiveStatusEffects::default();
    status.bad_status.apply(kind, 30_000, 0, 1, 1);
    status.bad_status.set_amount(kind, amount);
    status
}

fn buffed(mods: CombatStatModifiers) -> ActiveStatusEffects {
    let mut status = ActiveStatusEffects::default();
    status.passives.push(ActiveSkillBuff {
        origin: Default::default(),
        skill_id: 1, group_id: 1, token: 1, buff_interference: 0, remaining_ms: 1_000, longer_ms: 0, mods, imbue_min: 0,
        imbue_max: 0, imbue_states: Vec::new(), is_imbue: false, is_berserk: false, bonus_hp: 0, bonus_mp: 0, sight: None,
    });
    status
}

/// Warriors strike the bound, sleeping, dull and stunned harder, a warlock the cursed.
#[test]
#[ignore = "requires local Media.pk2"]
fn some_skills_hit_harder_when_the_target_has_one_of_their_states() {
    use silkroad_data::skilldata::SkillParam;
    use BadStatusType::*;
    let held = [Sleep, Bind, Dull, Stun];
    let curses = [Decay, Weaken, Impotent, Division];
    let mut seen = std::collections::BTreeMap::new();
    for skill in packed_test_skills().iter() {
        let Some((mask, percent)) = skill.params.iter().find_map(|p| match *p {
            SkillParam::AgainstStates { mask, percent } => Some((mask, percent)),
            _ => None,
        }) else { continue };
        let factor = |kinds: &[BadStatusType]| {
            let mut status = ActiveStatusEffects::default();
            for &kind in kinds {
                status.bad_status.apply(kind, 9_000, 0, 1, 1);
            }
            (weakened_target_factor(skill, Some(&status)) * 100.).round() as u32
        };
        let (own, others) = if skill.id.contains("WARLOCK") { (curses, held) } else { (held, curses) };
        assert_eq!(own.map(|kind| factor(&[kind])), [100 + percent; 4], "{}", skill.id);
        assert_eq!(factor(&own), 100 + percent, "{}", skill.id);
        assert_eq!((factor(&others), factor(&[Burn, Poison])), (100, 100), "{}", skill.id);
        assert_eq!(weakened_target_factor(skill, None), 1.0);
        *seen.entry((skill.id.contains("WARLOCK"), mask, percent)).or_insert(0) += 1;
    }
    let kinds: Vec<_> = seen.keys().copied().collect();
    assert_eq!(kinds, [(false, 16832, 50), (true, 1966080, 20)], "{seen:?}");
}

/// Prints the numbers in docs/skill-parity.md. "Before" repeats the old
/// percentages: a curse took 20 percent, Division 35 percent of the defence.
#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn curses_keep_fights_reasonable() {
    let swing = skill("SKILL_EU_SWORD_BASE_01");
    let none = ActiveStatusEffects::default();
    let old = |phy_def_pct| buffed(CombatStatModifiers { phy_def_pct, ..Default::default() });
    // The strongest cspd a player and a monster of about this level casts.
    for (level, degree, ours, theirs) in [(20, 3, 17, 183), (101, 11, 754, 1500)] {
        let mob = mob(level);
        let mut player = Fighter::new(level, degree);
        let plain = player.hits(swing, mob, &none);
        let row = [
            plain,
            player.hits(swing, mob, &old(-20.)),
            player.hits(swing, mob, &cursed(BadStatusType::Decay, ours)),
            player.hits(swing, mob, &old(-35.)),
            player.hits(swing, mob, &cursed(BadStatusType::Division, 35)),
        ];
        println!("level {level} hits {} (hp {}, def {}): plain, decay before/after, division before/after {row:.0?}",
            mob.common.id, mob.hp, mob.phy_def);
        let taken = player.is_hit(swing, mob, &none);
        let weak = player.is_hit(swing, mob, &cursed(BadStatusType::Impotent, 35));
        player.status = old(-20.);
        let decay_old = player.is_hit(swing, mob, &none);
        player.status = cursed(BadStatusType::Decay, theirs);
        let decay = player.is_hit(swing, mob, &none);
        player.status = cursed(BadStatusType::Division, 30);
        let division = player.is_hit(swing, mob, &none);
        println!("level {level} is hit: plain, impotent monster, decay before/after, division after {:.0?}",
            [taken, weak, decay_old, decay, division]);
        assert!(row[2] >= plain * 0.98 && row[2] < plain * 1.6, "{row:?}");
        assert!((row[4] / plain - 1.35).abs() < 0.05, "{row:?}");
        assert!((weak / taken - 0.65).abs() < 0.03, "{weak} {taken}");
        assert!(decay > taken && decay < taken * 1.6, "{taken} {decay}");
        assert!((division / taken - 1.3).abs() < 0.05, "{division} {taken}");
    }
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn european_passives_raise_the_attack_of_their_own_weapon_only() {
    let none = ActiveStatusEffects::default();
    let swing = skill("SKILL_EU_SWORD_BASE_01");
    let strike = skill("SKILL_EU_WARRIOR_ONEHANDA_STRIKE_A_01");
    let chinese = skill("SKILL_CH_SWORD_BASE_01");
    for (level, degree, value) in [(20, 3, 20), (101, 11, 100)] {
        let mob = mob(level);
        let mut player = Fighter::new(level, degree);
        let before = [swing, strike, chinese].map(|skill| player.hits(skill, mob, &none));
        learn(&mut player, "SKILL_EU_WARRIOR_SHIELDP_ATTACK_A_", value);
        assert_eq!(player.status.attack_values.get("E1SA"), Some(&value));
        let after = [swing, strike, chinese].map(|skill| player.hits(skill, mob, &none));
        println!("level {level} with E1SA {value} hits {} (hp {}): swing, strike, chinese before {before:.0?} after {after:.0?}",
            mob.common.id, mob.hp);
        assert!(after[0] > before[0] * 1.1 && after[1] > before[1] * 1.1, "{before:?} {after:?}");
        assert!((after[2] / before[2] - 1.0).abs() < 0.05, "{before:?} {after:?}");
    }
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn some_skills_hit_harder_on_the_ground_and_curses_on_the_rates_shift_the_roll() {
    use silkroad_data::skilldata::SkillParam;
    let none = ActiveStatusEffects::default();
    let down = cursed(BadStatusType::KnockDown, 0);
    for (level, degree, curse) in [(20, 3, 43.), (101, 11, 94.)] {
        let mob = mob(level);
        let player = Fighter::new(level, degree);
        let (strike, swing) = (skill("SKILL_EU_WARRIOR_ONEHANDA_STRIKE_A_01"), skill("SKILL_EU_SWORD_BASE_01"));
        assert!(strike.params.iter().any(|p| matches!(p, SkillParam::DownAttack(150))));
        let row = [player.hits(strike, mob, &none), player.hits(strike, mob, &down)];
        assert!((row[1] / row[0] - 1.5).abs() < 0.05, "{row:?}");
        assert!((player.hits(swing, mob, &down) / player.hits(swing, mob, &none) - 1.).abs() < 0.05);
        let parry = [player.hits(swing, mob, &none),
            player.hits(swing, mob, &buffed(CombatStatModifiers { parry_rate_flat: -curse, ..Default::default() }))];
        let hit = [player.is_hit(swing, mob, &none),
            player.is_hit(swing, mob, &buffed(CombatStatModifiers { hit_rate_flat: -curse, ..Default::default() }))];
        println!("level {level} {}: strike standing/lying {row:.0?}, parry curse before/after {parry:.0?}, hit curse on the monster {hit:.0?}",
            mob.common.id);
        assert!(parry[1] >= parry[0] && parry[1] < parry[0] * 1.5, "{parry:?}");
        assert!(hit[1] <= hit[0], "{hit:?}");
    }
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn critical_defence_leaves_fewer_critical_hits() {
    let swing = skill("SKILL_EU_SWORD_BASE_01");
    let (attacker, mut target) = (Fighter::new(80, 9), Fighter::new(80, 9));
    let mut attacker_status = buffed(CombatStatModifiers { crit_flat: 38., ..Default::default() });
    attacker_status.equipment = Default::default();
    let mut criticals = |trained: f32| {
        target.status = buffed(CombatStatModifiers { critical_evasion: trained, ..Default::default() });
        let hits = (0..ROLLS).filter(|_| compute_combat_damage(
            &attacker.id, swing, Some(&attacker.bag), None, Some(&attacker.level), Some(&attacker.points),
            Some(&attacker.mastery), Some(&attacker_status), &GameEntity { unique_id: 2, ref_id: 14875 }, None,
            Some(&target.level), Some(&target.points), Some(&target.bag), Some(&target.mastery), Some(&target.status),
        ).is_crit).count();
        hits as f64 / f64::from(ROLLS)
    };
    let (plain, half, none) = (criticals(0.), criticals(50.), criticals(100.));
    assert!(plain > 0.3 && (half / plain - 0.5).abs() < 0.08 && none == 0., "{plain} {half} {none}");
}

#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn attack_points_show_as_points_and_the_shield_stance_costs_the_shield_only() {
    let mut fighter = Fighter::new(80, 9);
    let stats = |fighter: &Fighter| crate::game::combat_stats::compute_player_combat_stats(
        80, &fighter.points, Some(&fighter.bag), Some(&fighter.mastery), Some(&fighter.status));
    let shield = packed_test_items().iter().find(|i| i.common.id == "ITEM_EU_SHIELD_09_A").unwrap();
    let bare = stats(&fighter);
    fighter.bag.set_item(MainInventorySlot::from_raw(7).unwrap(), Item {
        magic: [0; 11], advanced: 0, sockets: [-1; 3], reference: shield, variance: None,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
    }).unwrap();
    let plain = stats(&fighter);
    assert!(plain.phy_def > bare.phy_def + 1. && plain.block_ratio > bare.block_ratio);
    let stance = |percent, points| buffed(crate::game::status::build_skill_buff(
        &crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, vec![
            silkroad_data::skilldata::SkillParam::Extension { tag: "spda".into(), values: vec![percent, points] }]), 1, 1, 1).mods);
    fighter.status = stance(50, 76);
    let half = stats(&fighter);
    assert!((plain.phy_def - half.phy_def - (plain.phy_def - bare.phy_def) / 2.).abs() < 0.1, "{plain:?} {half:?}");
    assert!((half.phy_atk_max - plain.phy_atk_max - 76.).abs() < 0.1 && (half.phy_atk_min - plain.phy_atk_min - 76.).abs() < 0.1);
    assert_eq!((half.mag_def, half.block_ratio, half.mag_atk_max), (plain.mag_def, plain.block_ratio, plain.mag_atk_max));
    fighter.status = stance(110, 176);
    assert!((stats(&fighter).phy_def - bare.phy_def).abs() < 0.1, "never less than without a shield");
}

/// The strongest attack points of a rank up to 110 used to count as percent.
#[test]
#[ignore = "requires the local 1.696 Media pack"]
fn states_and_attack_points_keep_fights_reasonable() {
    let swing = skill("SKILL_EU_SWORD_BASE_01");
    let none = ActiveStatusEffects::default();
    for (level, degree, points) in [(20, 3, 18.), (101, 11, 265.)] {
        let mob = mob(level);
        let mut player = Fighter::new(level, degree);
        let plain = player.hits(swing, mob, &none);
        player.status = buffed(CombatStatModifiers { phy_atk_flat: points, ..Default::default() });
        let strong = player.hits(swing, mob, &none);
        player.status = Default::default();
        let bleeding = player.hits(swing, mob, &cursed(BadStatusType::Bleed, 20));
        let shocked = player.hits(swing, mob, &cursed(BadStatusType::ElectricShock, 0));
        let taken = player.is_hit(swing, mob, &none);
        let dark = player.is_hit(swing, mob, &cursed(BadStatusType::Darkness, 30));
        println!("level {level}: plain, attack points, bleeding, shocked {:.0?}, hit by a monster in the light and in the dark {:.0?}",
            [plain, strong, bleeding, shocked], [taken, dark]);
        assert!(strong > plain && strong < plain * 1.6, "{plain} {strong}");
        assert!(bleeding > plain && bleeding < plain * 1.4, "{plain} {bleeding}");
        assert!(shocked > plain && shocked < plain * 1.4, "{plain} {shocked}");
        assert!(dark < taken && dark > taken * 0.8, "{taken} {dark}");
    }
}
