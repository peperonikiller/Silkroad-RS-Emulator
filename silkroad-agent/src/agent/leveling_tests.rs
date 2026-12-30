//! Measures how long one player needs for ordinary field monsters of the same level, with the
//! combat code of the server. The result is docs/leveling-kill-times.tsv. To write it again:
//! `LEVELING_KILL_TIMES=<file> cargo test -p silkroad-agent leveling_tests -- --ignored`.
use super::*;
use crate::comp::status::ActiveSkillBuff;
use crate::game::attack::Attack;
use crate::game::passive::passives_for_test;
use crate::game::status::build_skill_buff;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::itemdata::{RefItemData, RefItemRarity};
use silkroad_data::npc_pos::NpcPosition;
use silkroad_data::skilldata::SkillType;
use silkroad_definitions::type_id::ObjectWeaponType;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, Stats};
use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

/// The middle of the 32 steps for every value of an item.
const MIDDLE_ROLL: u64 = 0x4_2108_4210;
const ASSUMED: &str = "best shop gear of the level +0 with middle values and no blue options; masteries and their passives at level; \
    free stat points in the main stat; no timed buffs, no berserk, no party; next monster always in reach; no pause between attacks; \
    MP never runs out; experience at rate 1 for a solo kill";
/// Kills in a row for one line of the table.
const KILLS: u32 = 150;

struct Build {
    race: &'static str,
    name: &'static str,
    /// Item type of the weapon, and whether a shield goes with it.
    weapon: ObjectWeaponType,
    shield: bool,
    /// Type class of the armour.
    armour: u8,
    accessory: u8,
    strength: bool,
    masteries: &'static [u16],
    model: u32,
}

const BUILDS: [Build; 4] = [
    Build { race: "Chinese", name: "physical: blade and shield, Bicheon and Force, heavy armour, all STR",
        weapon: ObjectWeaponType::Blade, shield: true, armour: 3, accessory: 5, strength: true, masteries: &[257, 277], model: 1907 },
    Build { race: "Chinese", name: "magical: spear, Heuksal and Force, garment, all INT",
        weapon: ObjectWeaponType::Spear, shield: false, armour: 1, accessory: 5, strength: false, masteries: &[258, 277], model: 1907 },
    Build { race: "European", name: "physical: two-hand sword, Warrior and Cleric, heavy armour, all STR",
        weapon: ObjectWeaponType::TwoHandSword, shield: false, armour: 11, accessory: 12, strength: true, masteries: &[513, 518], model: 14717 },
    Build { race: "European", name: "magical: two-hand staff, Wizard and Cleric, robe, all INT",
        weapon: ObjectWeaponType::Staff, shield: false, armour: 9, accessory: 12, strength: false, masteries: &[514, 518], model: 14717 },
];

fn new(reference: &'static RefItemData) -> Item {
    Item {
        magic: [0; 11], advanced: 0, sockets: [-1; 3], reference,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None }, variance: Some(MIDDLE_ROLL),
    }
}

/// The best ordinary piece of this type for the level. No seals, sets, event or level-up gear.
fn piece(class: u8, part: u8, level: u8, masteries: &[u16]) -> Option<&'static RefItemData> {
    WorldData::items().iter()
        .filter(|item| item.common.service && item.common.type_id == TypeId(3, 1, class, part))
        .filter(|item| item.rarity == RefItemRarity::General && item.combat.set_id == 0)
        .filter(|item| ["_A", "_B", "_C"].iter().any(|end| item.common.id.ends_with(end)))
        .filter(|item| !item.common.id.contains("_W_") && !["EVENT", "LEVEL", "MALL", "DEF"].iter().any(|word| item.common.id.contains(word)))
        // European armour asks for a mastery instead of a level.
        .filter(|item| item.equip_requirements.met_by(level, |id| if masteries.iter().any(|&own| u32::from(own) == id) { level } else { 0 }))
        .max_by_key(|item| {
            let need = item.equip_requirements.masteries().map(|(_, need)| need).max().unwrap_or(0);
            (item.equip_requirements.level.max(need), item.combat.degree(), std::cmp::Reverse(item.common.ref_id))
        })
}

struct Player {
    level: Leveled,
    points: StatPoints,
    mastery: MasteryKnowledge,
    bag: PlayerInventory,
    id: GameEntity,
    status: ActiveStatusEffects,
    imbue: Option<&'static RefSkillData>,
    skills: Vec<&'static RefSkillData>,
    max_hp: u32,
    max_mp: u32,
}

fn common_monster() -> Monster {
    Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) }
}

impl Player {
    fn new(build: &Build, level: u8) -> Result<Self, String> {
        let mut bag = PlayerInventory::for_test(45);
        let mut wear = |raw: u8, class: u8, part: u8| -> Result<(), String> {
            let item = piece(class, part, level, build.masteries).ok_or(format!("no ordinary item of type {class}/{part}"))?;
            bag.set_item(MainInventorySlot::from_raw(raw).unwrap(), new(item)).unwrap();
            Ok(())
        };
        wear(6, 6, build.weapon.into())?;
        if build.shield {
            wear(7, 4, if build.race == "Chinese" { 1 } else { 2 })?;
        }
        for (raw, part) in [(0, 1), (2, 2), (1, 3), (4, 4), (3, 5), (5, 6)] {
            wear(raw, build.armour, part)?;
        }
        for (raw, part) in [(9, 1), (10, 2), (11, 3), (12, 3)] {
            wear(raw, build.accessory, part)?;
        }
        // One point of each kind comes with a level, the three free ones go into the main kind.
        let (main, side) = (20 + (u16::from(level) - 1) * 4, 20 + u16::from(level) - 1);
        let stats = if build.strength { Stats::new_preallocated(main, side) } else { Stats::new_preallocated(side, main) };
        let mastery = MasteryKnowledge::new(&build.masteries.iter().map(|&id| (id.into(), level)).collect::<Vec<_>>());
        let level_now = Leveled::new(level, level);

        // The highest rank of everything that the masteries allow.
        let mut best: HashMap<u32, &'static RefSkillData> = HashMap::new();
        for skill in WorldData::skills().iter() {
            let learns = skill.mastery.is_some_and(|id| build.masteries.contains(&id.get()))
                && skill.mastery_level.is_none_or(|need| need.get() <= level)
                && skill.second_mastery_level.is_none_or(|need| need.get() <= level)
                && skill.level > 0 && !crate::agent::chain::is_follow_up(skill.ref_id);
            if learns && best.get(&skill.group).is_none_or(|old| old.level < skill.level) {
                best.insert(skill.group, skill);
            }
        }
        let book = SkillBook::new(&best.values().map(|skill| (skill.group, skill.level)).collect::<Vec<_>>());
        let points = StatPoints::new(stats, 0);
        let status = passives_for_test(WorldData::skills(), &book, &bag, &level_now, &points);
        let (max_hp, max_mp) = crate::game::combat_stats::vital_limits(level, &points, status.equipment, Some(&status));
        let hits = |skill: &RefSkillData| skill.params.iter().any(|param| matches!(param, SkillParam::Attack { .. }));
        let imbue = best.values().copied()
            .filter(|skill| matches!(skill.type_, SkillType::Imbue) && hits(skill) && check_hands(skill, &bag).is_ok())
            .max_by_key(|skill| {
                let buff: ActiveSkillBuff = build_skill_buff(skill, 1, max_hp, max_mp);
                (buff.imbue_min + buff.imbue_max, skill.ref_id)
            });
        let mut skills: Vec<_> = best.into_values()
            .filter(|skill| matches!(skill.type_, SkillType::Action) && hits(skill) && skill.requires_target)
            .filter(|skill| skill.target.intersects(silkroad_data::skilldata::TargetOption::ENEMY_MONSTER))
            // Some ask for a fallen target or a state of the fighter.
            .filter(|skill| !skill.params.iter().any(|param| matches!(param, SkillParam::RequiredState(_))))
            .filter(|skill| skill.consumed_hp == 0 && skill.consumed_mp <= max_mp && check_hands(skill, &bag).is_ok())
            .collect();
        skills.sort_by_key(|skill| skill.ref_id);
        let mut player = Self {
            level: level_now, points, mastery, bag, id: GameEntity { unique_id: 1, ref_id: build.model }, status, imbue, skills,
            max_hp, max_mp,
        };
        if let Some(imbue) = imbue {
            player.status.buffs.push(build_skill_buff(imbue, 1, max_hp, max_mp));
        }
        Ok(player)
    }

    fn strike(&self, skill: &RefSkillData, target: &RefCharacterData) -> u64 {
        (0..hit_count(skill)).map(|_| u64::from(compute_combat_damage(
            &self.id, skill, Some(&self.bag), None, Some(&self.level), Some(&self.points), Some(&self.mastery),
            Some(&self.status), &GameEntity { unique_id: 2, ref_id: target.common.ref_id }, Some(&common_monster()),
            None, None, None, None, None,
        ).amount)).sum()
    }

    fn is_struck(&self, skill: &RefSkillData, source: &RefCharacterData) -> u64 {
        (0..hit_count(skill)).map(|_| u64::from(compute_combat_damage(
            &GameEntity { unique_id: 2, ref_id: source.common.ref_id }, skill, None, Some(&common_monster()), None, None, None,
            None, &self.id, None, Some(&self.level), Some(&self.points), Some(&self.bag), Some(&self.mastery), Some(&self.status),
        ).amount)).sum()
    }
}

/// The blows of a skill with its follow-ups: when each lands and when the next one can begin, in
/// milliseconds, as in `action`.
fn blows(skill: &'static RefSkillData, player: bool) -> Vec<(u64, u64, &'static RefSkillData)> {
    let (mut all, mut stage, mut depth) = (Vec::new(), skill, 0);
    loop {
        let windup = u64::from(stage.timings.preparation_time) + u64::from(stage.timings.cast_time);
        let prepared = player && stage.mastery.is_some() && stage.timings.is_drawn();
        let swing = u64::try_from(stage.timings.duration).unwrap_or(0);
        let wait = if prepared { swing } else { u64::from(stage.timings.cast_time) + swing };
        all.push((if prepared { windup } else { 0 }, crate::agent::chain::recovery_ms(stage.ref_id, stage.next_in_chain.is_some(), wait), stage));
        let next = stage.next_in_chain.and_then(|id| WorldData::skills().find_id(id.into()));
        let Some((link, deeper)) = next.and_then(|link| Some((link, crate::agent::chain::advance(depth, skill.group, link.group)?))) else {
            return all;
        };
        (stage, depth) = (link, deeper);
    }
}

struct Outcome {
    seconds: f64,
    dps: f64,
    basic_dps: f64,
    mp: f64,
    used: BTreeMap<&'static str, u32>,
}

/// Kills the same monster again and again. The next one is always within reach.
fn hunt(player: &Player, target: &RefCharacterData) -> Outcome {
    let basic = Attack::find_attack_for_player(&player.bag).unwrap();
    // Damage and time of every attack, to choose the best one that is ready.
    let weigh = |skill: &'static RefSkillData| {
        let blows = blows(skill, true);
        let time: u64 = blows.iter().map(|(windup, recovery, _)| windup + recovery).sum();
        let damage: u64 = (0..40).map(|_| blows.iter().map(|(.., stage)| player.strike(stage, target)).sum::<u64>()).sum();
        (damage as f64 / 40., time, blows)
    };
    let (basic_damage, basic_time, basic_blows) = weigh(basic);
    let mut attacks: Vec<_> = player.skills.iter().map(|&skill| (skill, weigh(skill))).collect();
    let rate = |damage: f64, time: u64| damage / time as f64;
    // Anything slower than the basic attack is not worth its MP.
    attacks.retain(|(_, (damage, time, _))| rate(*damage, *time) > rate(basic_damage, basic_time));
    attacks.sort_by(|a, b| rate(b.1.0, b.1.1).total_cmp(&rate(a.1.0, a.1.1)));

    let (mut now, mut fight, mut mp, mut dealt) = (0u64, 0u64, 0u64, 0u64);
    let mut ready: HashMap<u32, u64> = HashMap::new();
    let mut any_ready = 0;
    let mut used = BTreeMap::new();
    for _ in 0..KILLS {
        let start = now;
        let mut left = i64::from(target.hp);
        while left > 0 {
            let choice = attacks.iter().filter(|_| any_ready <= now)
                .find(|(skill, _)| ready.get(&skill.group).is_none_or(|&at| at <= now));
            let (skill, blows) = choice.map_or((basic, &basic_blows), |(skill, (.., blows))| (*skill, blows));
            *used.entry(skill.id.as_str()).or_insert(0) += 1;
            mp += u64::from(if skill.mastery.is_some() { skill.consumed_mp } else { 0 });
            for (index, (windup, recovery, stage)) in blows.iter().enumerate() {
                now += windup;
                if index == 0 && skill.mastery.is_some() {
                    ready.insert(skill.group, now + u64::from(skill.timings.cooldown));
                    any_ready = any_ready.max(now + u64::from(skill.timings.next_delay));
                }
                let damage = player.strike(stage, target);
                left -= damage as i64;
                dealt += damage;
                // The next blow waits for the swing, also after a kill.
                now += recovery;
                if left <= 0 {
                    break;
                }
            }
        }
        // With the rest of the last swing, so that kills in a row add up.
        fight += now - start;
    }
    let seconds = fight as f64 / 1000.;
    // The imbue is renewed when it ends.
    if let Some(imbue) = player.imbue {
        let every = f64::from(player.status.active_imbue().unwrap().remaining_ms.max(imbue.timings.cooldown)) / 1000.;
        mp += (seconds / every * f64::from(imbue.consumed_mp)) as u64;
    }
    Outcome {
        seconds: seconds / f64::from(KILLS),
        dps: dealt as f64 / seconds,
        basic_dps: basic_damage / basic_time as f64 * 1000.,
        mp: mp as f64 / f64::from(KILLS),
        used,
    }
}

/// Damage per second of one monster that strikes without a break.
fn threat(player: &Player, source: &RefCharacterData) -> Option<f64> {
    let skill = Attack::find_attack_for_monster(GameEntity { unique_id: 2, ref_id: source.common.ref_id })?;
    let blows = blows(skill, false);
    let time: u64 = blows.iter().map(|(windup, recovery, _)| windup + recovery).sum();
    let damage: u64 = (0..300).map(|_| blows.iter().map(|(.., stage)| player.is_struck(stage, source)).sum::<u64>()).sum();
    Some(damage as f64 / 300. / time as f64 * 1000.)
}

/// The monster with the middle HP among the ordinary ones of this level that stand in the open field.
/// The Forgotten World is left out, as its gate has to be opened first.
fn quarry(spawns: &[NpcPosition], level: u8, home: &[&str]) -> &'static RefCharacterData {
    let mut found: BTreeMap<(u32, u32), &'static RefCharacterData> = BTreeMap::new();
    let mut levels: Vec<_> = (1..=140u8).collect();
    levels.sort_by_key(|other| (other.abs_diff(level), *other));
    for near in levels {
        for spawn in spawns.iter().filter(|spawn| !silkroad_definitions::Region::new(spawn.region).is_dungeon()) {
            let Some(monster) = WorldData::characters().find_id(spawn.npc_id) else { continue };
            if monster.level == near && matches!(monster.rarity.kind(), EntityRarityType::Normal) && monster.exp > 0
                && monster.phy_def > 0. && crate::world::spawning::is_nest(spawn, monster)
                && !["NPC", "THIEF", "HUNTER", "_GOD_"].iter().any(|part| monster.common.id.contains(part))
            {
                found.insert((monster.hp, monster.common.ref_id), monster);
            }
        }
        if !found.is_empty() {
            break;
        }
    }
    // The first levels are spent near the own towns, as long as there is something to hunt.
    if found.values().any(|monster| home.iter().any(|area| monster.common.id.starts_with(area))) {
        found.retain(|_, monster| home.iter().any(|area| monster.common.id.starts_with(area)));
    }
    *found.values().nth(found.len() / 2).unwrap()
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn kill_times_for_every_tenth_level() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), crate::world::BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let spawns = NpcPosition::from(&media).unwrap();
    let mut table = String::from(
        "race\tbuild\tlevel\tmonster\tmonster_level\texp_per_kill\tsp_exp_per_kill\thp\tdamage_per_second\tbasic_attack_dps\t\
         seconds_to_kill\tdamage_taken\tplayer_hp\tmp_per_kill\tplayer_mp\tgear\tattacks_used\tassumptions\n");
    for build in &BUILDS {
        for level in std::iter::once(1).chain((10..=140).step_by(10)) {
            let monster = quarry(&spawns, level, if build.race == "Chinese" { &["MOB_CH_", "MOB_WC_"] } else { &["MOB_EU_", "MOB_AM_", "MOB_CA_"] });
            let player = match Player::new(build, level) {
                Ok(player) => player,
                Err(why) => {
                    writeln!(table, "{}\t{}\t{level}\t{}\t{}\t{}\t\t{}\t\t\t\t\t\t\t\t\t\tnot computed: {why}", build.race, build.name,
                        monster.common.id, monster.level, monster.exp, monster.hp).unwrap();
                    continue;
                },
            };
            let gained = crate::game::exp::player_kill_reward(
                monster, level, level, crate::game::exp::kill_reference(level), 1.0, 1.0, 1.0, (1.0, 1.0),
            );
            let hunt = hunt(&player, monster);
            assert!(hunt.seconds > 0.3 && hunt.dps > 0., "{} {level}", build.name);
            let taken = threat(&player, monster).map_or("unknown".into(), |dps| format!("{:.0}", dps * hunt.seconds));
            let worn: Vec<_> = player.bag.equipment_items().map(|(slot, item)| (MainInventorySlot::from(slot).as_raw(), item.reference.common.id.to_string())).collect();
            let worn = |slot: u8| worn.iter().find(|(at, _)| *at == slot).map_or("", |(_, code)| code.as_str());
            let mut used: Vec<_> = hunt.used.iter().collect();
            used.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
            let used: Vec<_> = used.iter().map(|(id, count)| format!("{id} x{count}")).collect();
            writeln!(table, "{}\t{}\t{level}\t{}\t{}\t{}\t{}\t{}\t{:.0}\t{:.0}\t{:.2}\t{taken}\t{}\t{:.0}\t{}\t{} {} {} {} {}\t{}\t{}",
                build.race, build.name, monster.common.id, monster.level, gained.0, gained.1, monster.hp, hunt.dps, hunt.basic_dps, hunt.seconds,
                player.max_hp, hunt.mp, player.max_mp, worn(6), worn(7), worn(1), worn(10), worn(11), used.join(", "),
                player.imbue.map_or(format!("no imbue; {ASSUMED}"), |imbue| format!("imbue {} always on; {ASSUMED}", imbue.id))).unwrap();
        }
    }
    println!("{table}");
    if let Some(file) = std::env::var_os("LEVELING_KILL_TIMES") {
        std::fs::write(file, table).unwrap();
    }
}
