//! Level, experience, satiety and combat values of a fellow pet.
use super::super::pet::Pet;
use super::super::world::{apart, Collector, Companions, LOST};
use super::super::{store, unix_now, Kind};
use super::{skills, Fellow};
use crate::comp::damage::DamageReceiver;
use crate::comp::exp::Leveled;
use crate::comp::monster::{Monster, SpawnedBy};
use crate::comp::pos::Position;
use crate::config::GameConfig;
use crate::event::EntityDeath;
use crate::ext::DbPool;
use crate::game::exp::calculate_exp_and_sp;
use crate::game::recovery::Recovery;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use pk2_sync::sync::Pk2;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::DataEntry;
use silkroad_game_base::{compute_character_combat_stats, CombatStatModifiers, ComputedCombatStats, SpawningState};
use silkroad_protocol::companions::{CompanionChange, CompanionUpdate};
use silkroad_protocol::fellow::FellowStats;
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarsUpdate};
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

/// Local choice. With column 8 of the table a full pet is hungry after ten hours.
const HUNGER_PAUSE: Duration = Duration::from_secs(5 * 60);
/// Satiety from skills is stored at least this often.
const SAVE_PAUSE: Duration = Duration::from_secs(30);
/// Skill experience for one point, as for players.
const EXP_PER_SP: u64 = 400;
/// How many levels a full stomach gives and an empty one takes.
const FED_LEVELS: u8 = 10;
const LOSES_FROM: u8 = 10;

/// A row of chargrowdata.txt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Growth {
    strength: u16,
    intelligence: u16,
    strength_step: u16,
    intelligence_step: u16,
    health: u32,
    health_step: u32,
    /// The window shows the satiety as a part of this (00885A63).
    pub satiety: u32,
    /// Unknown in the client. Local choice: the satiety lost in each pause.
    hunger: u32,
}

/// The row of the three pets that evolution makes. Also for a model without a row.
const PLAIN: Growth = Growth {
    strength: 20, intelligence: 20, strength_step: 2, intelligence_step: 2,
    health: 200, health_step: 2, satiety: 36_000, hunger: 300,
};

static ROWS: OnceLock<HashMap<u32, Growth>> = OnceLock::new();

pub(crate) fn load(media: &Pk2<impl std::io::Read + std::io::Seek>) {
    let mut raw = Vec::new();
    let file = media.open_file("/server_dep/silkroad/textdata/chargrowdata.txt");
    if !file.is_ok_and(|mut file| file.read_to_end(&mut raw).is_ok()) {
        tracing::warn!("chargrowdata.txt is missing. Every fellow pet grows like a plain one.");
        return;
    }
    let units: Vec<u16> = raw.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    let _ = ROWS.set(String::from_utf16_lossy(&units).lines().filter_map(parse).collect());
}

fn parse(line: &str) -> Option<(u32, Growth)> {
    let line = line.trim_start_matches('\u{feff}').trim_end();
    let values: Vec<u32> = line.split('\t').map_while(|value| value.trim().parse().ok()).collect();
    // The first column only counts the rows.
    let &[_, model, strength, intelligence, strength_step, intelligence_step, health, health_step, satiety, hunger, ..] =
        values.as_slice()
    else {
        return None;
    };
    let small = |value: u32| u16::try_from(value).ok();
    Some((model, Growth {
        strength: small(strength)?, intelligence: small(intelligence)?,
        strength_step: small(strength_step)?, intelligence_step: small(intelligence_step)?,
        health, health_step, satiety, hunger,
    }))
}

impl Growth {
    pub fn of(model: &RefCharacterData) -> Self {
        ROWS.get().and_then(|rows| rows.get(&model.ref_id())).copied().unwrap_or(PLAIN)
    }

    /// 00742DF0 calculates the same number for the window.
    pub fn full_hp(&self, level: u8) -> u32 {
        let steps = u32::from(level.max(1) - 1);
        let points = f64::from(self.health + steps * self.health_step * 10);
        (1.02f64.powi(steps as i32) * points) as u32
    }

    fn points(&self, level: u8) -> (u16, u16) {
        let steps = u16::from(level.max(1) - 1);
        (self.strength + steps * self.strength_step, self.intelligence + steps * self.intelligence_step)
    }
}

impl Fellow {
    pub(super) fn advance_hunger(&mut self, elapsed: Duration, cost: u32) -> bool {
        let total = self.since_meal.saturating_add(elapsed).as_nanos();
        let period = HUNGER_PAUSE.as_nanos();
        self.since_meal = Duration::from_nanos((total % period) as u64);
        let ticks = (total / period).min(u32::MAX as u128) as u32;
        self.satiety = self.satiety.saturating_sub(cost.saturating_mul(ticks));
        ticks > 0
    }

    pub fn full_hp(&self, model: &RefCharacterData) -> u32 {
        Growth::of(model).full_hp(self.level)
    }

    /// The guide of the original game: from 70 percent satiety it is as strong as one ten levels
    /// higher, up to 30 percent as one ten levels lower. Its health stays that of its own level.
    pub(super) fn fighting_level(&self, model: &RefCharacterData) -> u8 {
        let (part, full) = (u64::from(self.satiety) * 100, u64::from(Growth::of(model).satiety));
        if part >= full * 70 {
            self.level.saturating_add(FED_LEVELS)
        } else if part <= full * 30 {
            self.level.saturating_sub(FED_LEVELS).max(1)
        } else {
            self.level
        }
    }

    /// From level 10 a death costs experience, but never a level. Local choice: the same part of
    /// the level as for a player.
    fn loses(&self, experience: u64, percent: u8, needed: Option<u64>) -> u64 {
        if self.level < LOSES_FROM {
            return 0;
        }
        let part = u128::from(needed.unwrap_or(0)) * u128::from(percent.min(100)) / 100;
        part.min(u128::from(experience)) as u64
    }

    /// Add experience as the client does (00742620): the rest stays after a
    /// level. At the last possible level it stops one below the limit.
    pub(super) fn earn(&mut self, experience: &mut u64, gain: u64, highest: u8, needed: impl Fn(u8) -> Option<u64>) -> u64 {
        let mut left = gain;
        while left > 0 {
            let Some(needed) = needed(self.level).filter(|&needed| needed > 0) else { break };
            let missing = needed.saturating_sub(*experience);
            if self.level < highest && left >= missing {
                left -= missing;
                *experience = 0;
                self.level += 1;
                continue;
            }
            let added = if self.level < highest { left } else { left.min(missing.saturating_sub(1)) };
            *experience += added;
            left -= added;
            break;
        }
        gain - left
    }

    /// Skill experience for the store. Returns what to tell the client, or None
    /// if the store is full.
    pub(super) fn store_sp(&mut self, gain: u64, most: u32) -> Option<u64> {
        if gain == 0 || self.stored_sp >= most {
            return None;
        }
        let sum = u64::from(self.sp_rest) + gain;
        self.stored_sp = u64::from(self.stored_sp).saturating_add(sum / EXP_PER_SP).min(most.into()) as u32;
        self.sp_rest = (sum % EXP_PER_SP) as u16;
        Some(gain)
    }

    /// Whether the scroll can call it now.
    pub fn may_return(&self, master: u8) -> Result<(), u16> {
        if self.level > master {
            return Err(super::LEVEL_TOO_HIGH);
        }
        if unix_now() < self.rested_at {
            return Err(super::TIRED);
        }
        Ok(())
    }
}

/// What the death of a fellow pet costs. Before the change is stored.
pub(in crate::game::companions) fn mourn(pet: &mut Pet, percent: u8) {
    if !pet.is_dead() {
        return;
    }
    if let Some(fellow) = &pet.fellow {
        let needed = WorldData::levels().get(&fellow.level).map(|row| row.pet_exp);
        pet.experience -= fellow.loses(pet.experience, percent, needed);
    }
}

/// Local choice: the values follow from strength, intelligence and level in the
/// way of a player, because the client only shows what the server sends.
pub(super) fn stats(pet: &Pet, mods: &CombatStatModifiers) -> ComputedCombatStats {
    let Some(fellow) = &pet.fellow else { return ComputedCombatStats::default() };
    let level = fellow.fighting_level(pet.model);
    let (strength, intelligence) = Growth::of(pet.model).points(level);
    let gear = super::gear::worn(pet)
        .map(|item| (item.reference, item.upgrade_level(), item.variance.unwrap_or_default()));
    compute_character_combat_stats(level, strength, intelligence, 0, gear, mods)
}

/// The combat values for the window.
pub(super) fn shown(pet: &Pet, uid: u32, stats: &ComputedCombatStats) -> FellowStats {
    let level = pet.fellow.as_ref().map_or(1, |fellow| fellow.fighting_level(pet.model));
    let (strength, intelligence) = Growth::of(pet.model).points(level);
    let small = |value: f32| value.round().clamp(0.0, f32::from(u16::MAX)) as u16;
    FellowStats {
        pet: uid,
        strength,
        intelligence,
        physical_attack: [stats.display_phy_atk_min(), stats.display_phy_atk_max()],
        magical_attack: [stats.display_mag_atk_min(), stats.display_mag_atk_max()],
        physical_defense: stats.display_phy_def(),
        magical_defense: stats.display_mag_def(),
        physical_resistance: small(stats.phy_abs),
        magical_resistance: small(stats.mag_abs),
        hit_rate: stats.display_hit_rate(),
        evasion_rate: stats.display_parry_rate(),
        block_rate: small(stats.block_ratio),
        critical: small(stats.crit_ratio),
        max_health: pet.full_hp(),
    }
}

/// Experience from what the owner and pet killed together, and hunger.
pub(super) fn grow(
    mut deaths: MessageReader<EntityDeath>,
    mut companions: ResMut<Companions>,
    mut owners: Query<(Collector, &Leveled), Without<Recovery>>,
    receivers: Query<(&DamageReceiver, &Position, Option<&SpawnedBy>), With<Monster>>,
    (settings, time): (Res<GameConfig>, Res<Time>),
    (mut writes, tasks, pool): (ResMut<ProgressionWrites>, Res<TaskCreator>, Res<DbPool>),
) {
    for death in deaths.read() {
        let Ok((damage, position, origin)) = receivers.get(death.died.0) else { continue };
        let total = damage.total_damage();
        if total == 0 || !SpawnedBy::pays(origin) {
            continue;
        }
        let Some(monster) = WorldData::characters().find_id(death.died.1.ref_id) else { continue };
        for (&(entity, _), active) in companions.of_kind(Kind::Fellow) {
            // The hits of the pet count for its owner already.
            let dealt = damage.total_damage_of(active.owner.unique_id);
            if dealt == 0 || active.hidden || active.ending || !active.viewers.contains(&entity) {
                continue;
            }
            let Ok((owner, _)) = owners.get(entity) else { continue };
            if owner.health.is_dead() || owner.player.character.state != SpawningState::Finished
                || apart(position, owner.position) > LOST
            {
                continue;
            }
            let Some(pet) = owner.keeper.and_then(|keeper| keeper.get(active.pet)) else { continue };
            let Some(fellow) = pet.fellow.as_ref().filter(|fellow| fellow.satiety > 0) else { continue };
            let share = dealt as f32 / total as f32;
            let drop = &settings.drop;
            let (experience, sp) = calculate_exp_and_sp(
                monster, fellow.level, fellow.level, 1.0, share, 1.0, drop.experience, drop.sp_experience,
            );
            active.fellow.earned.push((experience, sp, death.died.1.unique_id));
        }
    }
    for (&(entity, _), active) in companions.of_kind(Kind::Fellow) {
        let Ok((mut owner, master)) = owners.get_mut(entity) else { continue };
        if active.hidden || active.ending || owner.player.character.state != SpawningState::Finished {
            continue;
        }
        let known = active.viewers.contains(&entity) && !active.lost;
        let Some(keeper) = owner.keeper.as_deref_mut().filter(|keeper| known && !keeper.locked) else { continue };
        let Some(pet) = keeper.get_mut(active.pet) else { continue };
        let row = Growth::of(pet.model);
        let mut changes = Vec::new();
        let live = &mut active.fellow;
        live.since_save += time.delta();
        let mut store_now = live.unsaved && live.since_save >= SAVE_PAUSE;
        if let Some(fellow) = pet.fellow.as_mut().filter(|p| p.satiety > 0 && unix_now() >= p.full_until) {
            live.unsaved = true;
            if fellow.advance_hunger(time.delta(), row.hunger) {
                changes.push(CompanionChange::Hunger(fellow.satiety));
            }
        }
        let storing = skills::kept_sp(pet);
        let level = pet.level();
        let highest = settings.max_level.min(master.current_level());
        let needed = |level| WorldData::levels().get(&level).map(|row| row.pet_exp);
        for (experience, sp, source) in live.earned.drain(..) {
            let Some(fellow) = pet.fellow.as_mut() else { continue };
            let amount = fellow.earn(&mut pet.experience, experience, highest, needed) as i64;
            let most = WorldData::levels().get(&fellow.level).map_or(0, |row| row.pet_stored_sp);
            let kept = storing.and_then(|percent| fellow.store_sp(sp * u64::from(percent.min(100)) / 100, most));
            // The client stops on a gain of zero (00DD405C). At its last level it
            // hears of the points when the window opens again.
            if amount == 0 {
                store_now |= kept.is_some();
                continue;
            }
            changes.push(match kept {
                Some(sp) => CompanionChange::Growth { amount, skill_amount: sp as i64, stored_sp: fellow.stored_sp, source },
                None => CompanionChange::Experience { amount, source },
            });
        }
        if pet.level() != level {
            pet.hp = pet.full_hp();
            changes.push(CompanionChange::MaxHealth(pet.hp));
        }
        store_now |= !changes.is_empty();
        let companion = active.object.unique_id;
        for change in changes {
            owner.client.send(CompanionUpdate { companion, change });
        }
        if pet.level() != level {
            let source = EntityBarUpdateSource::LevelUp;
            owner.client.send(EntityBarsUpdate::hp(companion, source, pet.hp));
        }
        if store_now {
            (active.fellow.unsaved, active.fellow.since_save) = (false, Duration::ZERO);
            store::save(&mut writes, &tasks, &pool, owner.player, pet);
        }
    }
}

#[cfg(test)]
pub(super) fn plain_full_hp(level: u8) -> u32 {
    PLAIN.full_hp(level)
}

#[test]
fn satiety_is_worth_ten_levels_and_a_death_takes_no_level() {
    let model = super::super::tests::model();
    let mut pet = Fellow { level: 20, ..Fellow::new(model) };
    let full = Growth::of(model).satiety;
    for (percent, level) in [(100, 30), (70, 30), (69, 20), (31, 20), (30, 10), (0, 10)] {
        pet.satiety = full / 100 * percent;
        assert_eq!(pet.fighting_level(model), level, "{percent}");
    }
    pet.level = 4;
    assert_eq!(pet.fighting_level(model), 1);
    assert_eq!((pet.loses(500, 2, Some(1000)), { pet.level = 9; pet.loses(500, 2, Some(1000)) }), (0, 0));
    pet.level = 10;
    assert_eq!([500, 7, 0].map(|has| pet.loses(has, 2, Some(1000))), [20, 7, 0]);
    assert_eq!((pet.loses(500, 0, Some(1000)), pet.loses(500, 2, None)), (0, 0));
}

#[test]
fn rows_and_health_follow_the_client() {
    let line = "8\t38716\t20\t20\t4\t1\t360\t8\t36000\t300\t70";
    let (model, bear) = parse(line).unwrap();
    assert_eq!((model, bear.points(1), bear.points(11)), (38716, (20, 20), (60, 30)));
    assert_eq!((bear.full_hp(1), bear.full_hp(2)), (360, 448));
    assert!(parse("//comment\t1").is_none() && parse("1\t2\t3").is_none());
}
