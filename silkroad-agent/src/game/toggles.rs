//! Skills that stay on until something ends them (`onff`): the songs and dances
//! of the bard, Awesome World and the ice and fire walls. They cost MP every
//! five seconds. Songs and dances reach the party around their caster.
//!
//! Read from the 1.696 client: the numbers, who blocks whom (00B80460) and the
//! skill texts. `docs/skill-parity.md` tells what is inferred or decided here.
use crate::{
    agent::state::Dead,
    comp::{
        inventory::PlayerInventory, player::Player, pos::Position,
        status::{ActiveSkillBuff, ActiveStatusEffects, Origin, Upkeep, Wall, ENDLESS},
        GameEntity, Health, Mana,
    },
    ext::{ActionIdCounter, Navmesh},
    game::{party::Parties, recovery::Recovery},
    sync::{SynchronizationCollector, Update},
    world::WorldData,
};
use bevy::prelude::*;
use rand::RngExt;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_game_base::{balance::PARTY_AURA_CHECK_MS, CombatStatModifiers};
use silkroad_protocol::{combat::PerformActionError as Error, world::SingleBuffRemoved};
use std::{cmp::Reverse, collections::HashMap};

/// Classes in the three low bytes of column 18, as 00B80460 names them.
const MUSIC: u8 = 0x1d;
const DANCE: u8 = 0x23;

/// Bits of `reqc`: what has to be active around the caster.
const FOREIGN_MUSIC: u8 = 32;
const AWESOME_WORLD: u8 = 64;
const OWN_MUSIC: u8 = 128;

pub(super) fn values<'a>(skill: &'a RefSkillData, name: &str) -> Option<&'a [u32]> {
    skill.params.iter().find_map(|param| match param {
        SkillParam::Extension { tag, values } if tag == name => Some(&values[..]),
        _ => None,
    })
}

/// Milliseconds and MP of the upkeep.
pub(super) fn upkeep(skill: &RefSkillData) -> Option<(u32, u32)> {
    skill.params.iter().find_map(|param| match *param {
        SkillParam::ConsumeMana { duration, amount } if duration > 0 => Some((duration, amount)),
        _ => None,
    })
}

fn classes(interference: u32) -> impl Iterator<Item = u8> {
    interference.to_le_bytes().into_iter().take(3).filter(|&class| class != 0)
}

pub(super) fn share_class(a: u32, b: u32) -> bool {
    classes(a).any(|class| classes(b).any(|other| other == class))
}

fn is(buff: &ActiveSkillBuff, class: u8) -> bool {
    classes(buff.buff_interference).any(|other| other == class)
}

fn own(buff: &ActiveSkillBuff) -> bool {
    buff.origin.upkeep.is_some()
}

fn awesome_world(buff: &ActiveSkillBuff) -> bool {
    own(buff) && buff.origin.skill.is_some_and(|skill| values(skill, "ycdc").is_some())
}

/// Bits of `reqc` that hold for somebody with these buffs.
fn surroundings(status: &ActiveStatusEffects) -> u8 {
    status.buffs.iter().fold(0, |bits, buff| {
        bits | match buff {
            buff if awesome_world(buff) => AWESOME_WORLD,
            buff if is(buff, MUSIC) && own(buff) => OWN_MUSIC,
            buff if is(buff, MUSIC) => FOREIGN_MUSIC,
            _ => 0,
        }
    })
}

fn missing(skill: &RefSkillData, status: &ActiveStatusEffects) -> Option<Error> {
    let wanted = skill.params.iter().find_map(|param| match *param {
        SkillParam::RequiredState(bits) => Some(bits),
        _ => None,
    })?;
    (wanted & surroundings(status) == 0)
        .then_some(if wanted & OWN_MUSIC != 0 { Error::NoOwnMusic } else { Error::NoMusic })
}

/// Why this skill cannot be switched on now. `None` for any other skill.
/// A second use of a running skill is refused. The player ends it with a right
/// click on its icon.
pub(super) fn refusal(skill: &RefSkillData, status: &ActiveStatusEffects) -> Option<Error> {
    upkeep(skill)?;
    let around = surroundings(status);
    let dance = classes(skill.buff_interference).any(|class| class == DANCE);
    let blocked = status.buffs.iter().any(|buff| {
        // Music of somebody else never blocks. A dance of somebody else does.
        if is(buff, MUSIC) && !own(buff) {
            false
        } else if buff.group_id == skill.group {
            buff.origin.skill.is_none_or(|running| running.level >= skill.level)
        } else {
            share_class(buff.buff_interference, skill.buff_interference)
        }
    });
    if blocked
        || dance && around & OWN_MUSIC != 0 && around & AWESOME_WORLD == 0
        || values(skill, "ycdc").is_some() && around & FOREIGN_MUSIC != 0
    {
        return Some(Error::BuffsIntersect);
    }
    missing(skill, status)
}

/// A dance under Awesome World has its own rank with half the effect. The data
/// links it to the usual rank with `rpcs`.
fn replaced(skill: &'static RefSkillData, status: &ActiveStatusEffects) -> &'static RefSkillData {
    if values(skill, "repl").is_none() || surroundings(status) & AWESOME_WORLD == 0 {
        return skill;
    }
    WorldData::skills()
        .iter()
        .find(|other| values(other, "rpcs").is_some_and(|original| original.first() == Some(&skill.ref_id)))
        .unwrap_or(skill)
}

/// Bard passives: reach and resistance of songs (MUER, MUCR) and dances (DSER,
/// DSCR) and cheaper bard skills (BDMD). The highest rank counts.
const BARD_VALUES: [&str; 5] = ["MUER", "MUCR", "DSER", "DSCR", "BDMD"];

pub(super) fn bard_values<'a>(passives: impl Iterator<Item = &'a RefSkillData>) -> HashMap<String, u32> {
    let mut values: HashMap<String, u32> = HashMap::new();
    for param in passives.flat_map(|skill| &skill.params) {
        if let SkillParam::SetValue { var, value, .. } = param {
            if BARD_VALUES.contains(&var.as_str()) {
                let entry = values.entry(var.clone()).or_default();
                *entry = (*entry).max(*value);
            }
        }
    }
    values
}

/// A named value from the passives and from the running skills of this player.
fn value(status: &ActiveStatusEffects, wanted: &str) -> u32 {
    let running = status.buffs.iter().filter(|buff| own(buff)).filter_map(|buff| buff.origin.skill);
    let active: u32 = running.flat_map(|skill| &skill.params).map(|param| match param {
        SkillParam::SetValue { var, value, .. } if var == wanted => *value,
        _ => 0,
    }).sum();
    status.attack_values.get(wanted).copied().unwrap_or(0) + active
}

fn asks_for(skill: &RefSkillData, wanted: &str) -> bool {
    skill.params.iter().any(|param| matches!(param, SkillParam::GetValue(name) if name == wanted))
}

/// MP after the dance that saves MP and after Music Life (BDMD) of a bard.
pub(crate) fn mp_cost(status: &ActiveStatusEffects, skill: &RefSkillData, mp: u32) -> u32 {
    let saved: f32 = status.buffs.iter().map(|buff| buff.mods.mp_saving_pct).fold(0.0, f32::max);
    let own = if asks_for(skill, "BDMD") { value(status, "BDMD") } else { super::training::saved_mp(status, skill) };
    let left = |mp: u32, percent: u32| (u64::from(mp) * u64::from(100 - percent.min(100)) / 100) as u32;
    left(left(mp, saved as u32), own)
}

/// HP that a heal of this size gives to somebody with these buffs.
pub(super) fn heal_received(status: &ActiveStatusEffects, hp: u32) -> u32 {
    let more: f32 = status.buffs.iter().map(|buff| buff.mods.heal_received_pct).fold(0.0, f32::max);
    let whole = u64::from(hp) * (100 + u64::from(more as u32)) / 100;
    // Whoever is in a panic receives only a part of it.
    (whole as f64 * f64::from(status.bad_status.heal_share())).min(u32::MAX.into()) as u32
}

pub(super) fn ended(entity: Entity, tokens: impl IntoIterator<Item = u32>, collector: &SynchronizationCollector) {
    for token in tokens {
        collector.send_update(Update::update_all(entity, SingleBuffRemoved { count: 1, token }));
    }
}

/// Takes the buffs away for which `over` holds and returns their tokens.
pub(super) fn end(status: &mut ActiveStatusEffects, over: impl Fn(&ActiveSkillBuff) -> bool) -> Vec<u32> {
    let tokens: Vec<u32> = status.buffs.iter().filter(|buff| over(buff)).map(|buff| buff.token).collect();
    status.buffs.retain(|buff| !tokens.contains(&buff.token));
    tokens
}

pub(super) fn start(
    entity: Entity,
    uid: u32,
    skill: &'static RefSkillData,
    status: &mut ActiveStatusEffects,
    token: u32,
    limits: (u32, u32),
    collector: &SynchronizationCollector,
) {
    let skill = replaced(skill, status);
    let Some((every, _)) = upkeep(skill) else { return };
    let mut buff = super::status::build_skill_buff(skill, token, limits.0, limits.1);
    buff.remaining_ms = ENDLESS;
    buff.origin = Origin { caster: uid, skill: Some(skill), upkeep: Some(Upkeep { left_ms: every }), wall: wall(skill), ..default() };
    // A lower rank of the same skill, and the same effect from another bard.
    let layer = layer(&buff);
    let old = end(status, |old| {
        old.group_id == buff.group_id || !own(old) && layer.is_some() && self::layer(old) == layer
    });
    ended(entity, old, collector);
    collector.send_update(buff.shown_on(entity, uid));
    status.buffs.push(buff);
}

/// "Absorbs the physical attack by creating the wall of ice", or the magical
/// attack with fire. The mask has 1 and 2 set on both.
fn wall(skill: &RefSkillData) -> Option<Wall> {
    skill.params.iter().find_map(|param| match *param {
        SkillParam::CreateWall { unknown: kinds, unknown_2: health, level, .. } => {
            Some(Wall { kinds, health, absorption: level.into() })
        },
        _ => None,
    })
}

/// A wall without health is gone.
pub(super) fn end_broken_wall(entity: Entity, status: &mut ActiveStatusEffects, collector: &SynchronizationCollector) {
    let over = end(status, |buff| buff.origin.wall.is_some_and(|wall| wall.health == 0));
    ended(entity, over, collector);
}

/// "Cannot be used simultaneously with other skills" is in the text of every dance.
pub(super) fn used_another_skill(entity: Entity, status: &mut ActiveStatusEffects, collector: &SynchronizationCollector) {
    let over = end(status, |buff| own(buff) && is(buff, DANCE));
    ended(entity, over, collector);
}

/// Songs disappear "when attacked or attacking".
pub(super) fn attacked_somebody(entity: Entity, status: &mut ActiveStatusEffects, collector: &SynchronizationCollector) {
    let over = end(status, |buff| own(buff) && (is(buff, DANCE) || is(buff, MUSIC)));
    ended(entity, over, collector);
}

/// Chance in percent that a hit ends this song or dance: the third number of
/// `skc` without the resistance of the passives Prism and Screen Dance.
fn interruption(status: &ActiveStatusEffects, buff: &ActiveSkillBuff) -> u32 {
    let Some(skill) = buff.origin.skill.filter(|_| own(buff)) else { return 0 };
    let Some(&[_, _, chance]) = values(skill, "skc") else { return 0 };
    let resisted: u32 = ["MUCR", "DSCR"].into_iter()
        .filter(|name| asks_for(skill, name)).map(|name| value(status, name)).sum();
    chance.saturating_sub(resisted)
}

/// A hit that cost health.
pub(super) fn was_hit(entity: Entity, status: &mut ActiveStatusEffects, collector: &SynchronizationCollector) {
    if !status.buffs.iter().any(own) {
        return;
    }
    let mut rng = rand::rng();
    let over: Vec<u32> = status.buffs.iter()
        .filter(|buff| rng.random_range(0..100) < interruption(status, buff))
        .map(|buff| buff.token).collect();
    ended(entity, end(status, |buff| over.contains(&buff.token)), collector);
}

/// Effects with the same `ovl2` number do not add up.
fn layer(buff: &ActiveSkillBuff) -> Option<u32> {
    values(buff.origin.skill?, "ovl2")?.first().copied()
}

fn power(mods: &CombatStatModifiers) -> f32 {
    mods.phy_atk_pct + mods.mag_atk_pct + mods.hit_rate_flat + mods.absorb_physical_pct + mods.absorb_magical_pct
        + mods.mp_saving_pct + mods.heal_received_pct
}

/// Radius and number of members, the caster included.
fn area(status: &ActiveStatusEffects, skill: &RefSkillData) -> Option<(f32, usize)> {
    let (size, limit) = super::action::party_area(skill)?;
    let wider: u32 = ["MUER", "DSER"].into_iter()
        .filter(|name| asks_for(skill, name)).map(|name| value(status, name)).sum();
    Some((f32::from(size) + wider as f32, limit.into()))
}

struct Source {
    entity: Entity,
    buff: ActiveSkillBuff,
    radius: f32,
    limit: usize,
}

type Players<'w, 's> = Query<'w, 's, (
    Entity,
    &'static GameEntity,
    &'static Position,
    &'static Health,
    Option<&'static mut Mana>,
    &'static mut ActiveStatusEffects,
    Option<&'static PlayerInventory>,
    Has<Dead>,
    Has<Recovery>,
), With<Player>>;

/// Charges the upkeep, ends what lost its ground and gives the songs and dances
/// to the party members in reach.
pub(super) fn run(
    time: Res<Time>,
    parties: Res<Parties>,
    nav: Res<Navmesh>,
    ids: Res<ActionIdCounter>,
    collector: Res<SynchronizationCollector>,
    mut since: Local<u32>,
    mut reached: Local<HashMap<u32, Vec<Entity>>>,
    mut players: Players,
) {
    let dt = time.delta().as_millis().min(u128::from(u32::MAX)) as u32;
    let mut sources = Vec::new();
    for (entity, _, _, hp, mana, mut status, bag, dead, away) in &mut players {
        if status.buffs.iter().all(|buff| !own(buff) && buff.origin.source.is_none()) {
            continue;
        }
        let over = if dead || away || hp.is_dead() {
            end(&mut status, |buff| own(buff) || buff.origin.source.is_some())
        } else {
            maintain(&mut status, mana, bag, dt)
        };
        ended(entity, over, &collector);
        for buff in status.buffs.iter().filter(|buff| own(buff)) {
            if let Some((radius, limit)) = buff.origin.skill.and_then(|skill| area(&status, skill)) {
                sources.push(Source { entity, buff: buff.clone(), radius, limit });
            }
        }
    }

    // Who is in reach changes about once a second, so that a member on the edge
    // does not flicker. Leaving the party or the map counts at once.
    *since = since.saturating_add(dt);
    let measure = *since >= PARTY_AURA_CHECK_MS;
    if measure {
        *since = 0;
    }
    let mut wanted: HashMap<Entity, Vec<&Source>> = HashMap::new();
    let mut now = HashMap::new();
    for source in &sources {
        let group = parties.members(source.entity).unwrap_or_default();
        let known = reached.remove(&source.buff.token).filter(|_| !measure);
        let Ok((_, _, center, ..)) = players.get(source.entity) else { continue };
        let mut near: Vec<(f32, Entity)> = group.iter().filter(|&&member| member != source.entity).filter_map(|&member| {
            let (_, _, place, hp, _, _, _, dead, away) = players.get(member).ok()?;
            let distance = center.distance_to(place);
            if dead || away || hp.is_dead() || !distance.is_finite() {
                return None;
            }
            let stays = match &known {
                Some(known) => known.contains(&member),
                None => distance <= source.radius.powi(2) && nav.clear_segment(center, place, |_| true),
            };
            stays.then_some((distance, member))
        }).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.truncate(source.limit.saturating_sub(1));
        for &(_, member) in &near {
            wanted.entry(member).or_default().push(source);
        }
        now.insert(source.buff.token, near.into_iter().map(|(_, member)| member).collect());
    }
    *reached = now;

    for (entity, id, _, _, _, mut status, ..) in &mut players {
        let offers = wanted.get(&entity).map_or(&[][..], |offers| offers);
        let had: Vec<u32> = status.buffs.iter().filter_map(|buff| buff.origin.source).collect();
        if offers.is_empty() && had.is_empty() {
            continue;
        }
        let taken: Vec<Option<u32>> = status.buffs.iter().filter(|buff| own(buff)).map(layer).collect();
        let mut best: HashMap<Option<u32>, &Source> = HashMap::new();
        for &source in offers {
            let layer = layer(&source.buff);
            if taken.contains(&layer) {
                continue;
            }
            // The stronger effect wins. Of two equal ones the running one stays.
            let rank = |source: &Source| (had.contains(&source.buff.token), Reverse(source.buff.token));
            let better = |old: &&Source| power(&source.buff.mods).total_cmp(&power(&old.buff.mods))
                .then_with(|| rank(source).cmp(&rank(old))).is_gt();
            if best.get(&layer).is_none_or(|old| better(old)) {
                best.insert(layer, source);
            }
        }
        let keep: Vec<u32> = best.values().map(|source| source.buff.token).collect();
        let gone = end(&mut status, |buff| buff.origin.source.is_some_and(|source| !keep.contains(&source)));
        ended(entity, gone, &collector);
        let mut new: Vec<&Source> = best.into_values().filter(|source| !had.contains(&source.buff.token)).collect();
        new.sort_by_key(|source| source.buff.token);
        for source in new {
            let mut buff = source.buff.clone();
            buff.token = next_token(&ids);
            buff.origin.upkeep = None;
            buff.origin.source = Some(source.buff.token);
            collector.send_update(buff.shown_on(entity, id.unique_id));
            status.buffs.push(buff);
        }
    }
}

pub(super) fn next_token(ids: &ActionIdCounter) -> u32 {
    match ids.next() {
        0 => ids.next(),
        id => id,
    }
}

fn maintain(
    status: &mut ActiveStatusEffects,
    mut mana: Option<Mut<Mana>>,
    bag: Option<&PlayerInventory>,
    dt: u32,
) -> Vec<u32> {
    let mut over = end(status, |buff| {
        own(buff) && buff.origin.skill.is_some_and(|skill| {
            bag.is_some_and(|bag| super::attack::check_hands(skill, bag).is_err())
        })
    });
    let running: Vec<u32> = status.buffs.iter().filter(|buff| own(buff)).map(|buff| buff.token).collect();
    for token in running {
        let Some(at) = status.buffs.iter().position(|buff| buff.token == token) else { continue };
        let Some(skill) = status.buffs[at].origin.skill else { continue };
        let Some((every, mp)) = upkeep(skill) else { continue };
        let price = mp_cost(status, skill, mp);
        let Some(Upkeep { left_ms }) = &mut status.buffs[at].origin.upkeep else { continue };
        let mut wait = dt;
        let mut broke = false;
        while wait >= *left_ms && !broke {
            wait -= *left_ms;
            *left_ms = every;
            match mana.as_mut().filter(|mana| mana.current_mana >= price) {
                Some(mana) if price > 0 => mana.spend(price),
                Some(_) => {},
                None => broke = true,
            }
        }
        *left_ms -= wait.min(*left_ms);
        if broke {
            status.buffs.remove(at);
            over.push(token);
        }
    }
    // Awesome World needs the own song, and the dance under it needs Awesome World.
    loop {
        let lost: Vec<u32> = status.buffs.iter()
            .filter(|buff| own(buff) && buff.origin.skill.is_some_and(|skill| missing(skill, status).is_some()))
            .map(|buff| buff.token).collect();
        if lost.is_empty() {
            return over;
        }
        over.extend(end(status, |buff| lost.contains(&buff.token)));
    }
}
