use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentState, AgentStateQueue, Dead, Idle, PerformingSkill, Transition};
use crate::comp::damage::{DamageReceiver, Invincible};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::{ActiveSkillBuff, ActiveStatusEffects};
use crate::comp::{EntityReference, GameEntity, Health, Mana};
use crate::event::EntityDeath;
use crate::game::recovery::Recovery;
use crate::sync::{SynchronizationCollector, Update};
use crate::world::EntityLookup;
use bevy::prelude::*;
use rand::RngExt;
use silkroad_data::skilldata::{RefSkillData, SkillParam, SkillType};
use silkroad_game_base::{BadStatusType, CombatStatModifiers, Reflection, StateResistance};
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate, SingleBuffRemoved};

/// Returns true if the skill should be executed as a Buff / Weapon Imbue / Heal / Cure / Debuff
/// rather than a direct physical/magical attack swing.
pub(crate) fn is_buff_or_imbue_skill(skill: &RefSkillData) -> bool {
    matches!(skill.type_, SkillType::Imbue)
        || super::ground::lies(skill)
        || (skill.directed_damage().is_none() && !skill.params.iter().any(|p| matches!(p, SkillParam::Attack { .. })))
}

/// The first number of these effects is their strength. Its range (22 to 252 in
/// the client data) is that of the points of a cure.
fn strength(value: u32) -> u8 {
    value.clamp(1, u8::MAX.into()) as u8
}

/// Extracts `(BadStatusType, chance_pct, level, duration_ms, dot_damage)` entries from `skill.params`.
pub(crate) fn extract_skill_debuffs(skill: &RefSkillData) -> Vec<(BadStatusType, u8, u8, u32, u32)> {
    let mut out = Vec::new();
    for param in &skill.params {
        match *param {
            SkillParam::Freeze { unknown, chance } => {
                out.push((BadStatusType::Freezing, chance, strength(unknown.into()), 5_000, 0));
            },
            SkillParam::Frostbite { unknown, chance } => {
                out.push((BadStatusType::Frostbite, chance, strength(unknown.into()), 8_000, 0));
            },
            SkillParam::EffectLightning { unknown, unknown_2, .. } => {
                out.push((BadStatusType::ElectricShock, unknown_2, strength(unknown.into()), 8_000, 0));
            },
            SkillParam::Burn { max, chance, min } => {
                // As in poison: strength, chance, damage. The strength is no damage.
                out.push((BadStatusType::Burn, chance, strength(max), 10_000, min.max(5)));
            },
            SkillParam::Poison { unknown, chance, damage } => {
                out.push((BadStatusType::Poison, chance, strength(unknown.into()), 12_000, damage.max(5)));
            },
            SkillParam::Stun { duration, chance, level } => {
                out.push((BadStatusType::Stun, chance, level.max(1), duration.max(2_000), 0));
            },
            SkillParam::Sleep { duration, chance, level } => {
                out.push((BadStatusType::Sleep, chance, level.max(1), duration.max(4_000), 0));
            },
            SkillParam::DullDebuff { duration, chance, level } => {
                out.push((BadStatusType::Dull, chance, level.max(1), duration.max(6_000), 0));
            },
            SkillParam::FearDebuff { duration, chance, level } => {
                out.push((BadStatusType::Fear, chance, level.max(1), duration.max(4_000), 0));
            },
            SkillParam::BleedDebuff {
                duration,
                chance,
                level,
                damage,
                ..
            } => {
                out.push((
                    BadStatusType::Bleed,
                    chance,
                    level.max(1),
                    duration.max(8_000),
                    damage.max(5),
                ));
            },
            SkillParam::Restrain { duration, chance, level } => {
                out.push((BadStatusType::Bind, chance, level.max(1), duration.max(4_000), 0));
            },
            SkillParam::ShortSight { duration, chance, level, .. } => {
                out.push((BadStatusType::ShortSight, chance, level.max(1), duration.max(6_000), 0));
            },
            SkillParam::Impotent { duration, chance, level, .. } => {
                out.push((BadStatusType::Impotent, chance, level.max(1), duration.max(8_000), 0));
            },
            SkillParam::Darkness { duration, chance, level, .. } => {
                out.push((BadStatusType::Darkness, chance, level.max(1), duration.max(8_000), 0));
            },
            SkillParam::DecreaseMagicalDefense { duration, chance, level, .. } => {
                out.push((BadStatusType::Weaken, chance, level.max(1), duration.max(10_000), 0));
            },
            SkillParam::DecreasePhysicalDefense { duration, chance, level, .. } => {
                out.push((BadStatusType::Decay, chance, level.max(1), duration.max(10_000), 0));
            },
            SkillParam::Disease { duration, chance, level, .. } => {
                out.push((BadStatusType::Disease, chance, level.max(1), duration.max(10_000), 0));
            },
            SkillParam::Division { duration, chance, level, .. } => {
                out.push((BadStatusType::Division, chance, level.max(1), duration.max(10_000), 0));
            },
            // The last three numbers, 50 50 5 on every rank, are unknown.
            SkillParam::Extension { ref tag, ref values } if tag == "csmp" => {
                if let [duration, chance, level, ..] = values[..] {
                    out.push((BadStatusType::Combustion, chance.min(100) as u8, strength(level), duration.max(10_000), 0));
                }
            },
            // Temptation of the bard.
            SkillParam::Extension { ref tag, ref values } if tag == "ca" => {
                if let [duration, chance, level] = values[..] {
                    out.push((BadStatusType::Confusion, chance.min(100) as u8, strength(level), duration, 0));
                }
            },
            SkillParam::Panic { duration, chance, level, .. } => {
                out.push((BadStatusType::Panic, chance, level.max(1), duration.max(10_000), 0));
            },
            _ => {},
        }
    }
    out
}

/// How strong a curse of this skill is. The client reads the number but never
/// prints it. Decay and Weaken grow with the grade and are points of defence.
/// Impotent and Division stay near 35 on every grade and are percentages.
fn curse_amount(skill: &RefSkillData, kind: BadStatusType) -> u32 {
    skill.params.iter().find_map(|param| match (param, kind) {
        (SkillParam::DecreasePhysicalDefense { value, .. }, BadStatusType::Decay)
        | (SkillParam::DecreaseMagicalDefense { value, .. }, BadStatusType::Weaken) => Some((*value).into()),
        (SkillParam::Impotent { unknown, .. }, BadStatusType::Impotent)
        | (SkillParam::Division { unknown, .. }, BadStatusType::Division)
        | (SkillParam::Darkness { unknown, .. }, BadStatusType::Darkness)
        | (SkillParam::Disease { unknown, .. }, BadStatusType::Disease)
        | (SkillParam::BleedDebuff { unknown, .. }, BadStatusType::Bleed)
        | (SkillParam::Panic { max: unknown, .. }, BadStatusType::Panic) => Some((*unknown).into()),
        (SkillParam::ShortSight { distance, .. }, BadStatusType::ShortSight) => Some((*distance).into()),
        _ => None,
    }).unwrap_or(0)
}

/// A timed curse on the hit rate (`thrd`), the parry rate (`terd`) or the choice
/// of the target (`hitm`). The client
/// prints both numbers as a plain decrease in points.
pub(crate) fn is_timed_curse(skill: &RefSkillData) -> bool {
    skill.params.iter().any(|p| matches!(p, SkillParam::Extension { tag, .. } if tag == "thrd" || tag == "terd" || tag == "hitm"))
}

/// Rolls each state of `states`, which come from `skill`.
pub(crate) fn roll_states(
    states: Vec<(BadStatusType, u8, u8, u32, u32)>,
    skill: &RefSkillData,
    source_uid: u32,
    target_status: &mut ActiveStatusEffects,
) -> bool {
    let mut rng = rand::rng();
    let mut changed = false;
    for (kind, chance, level, duration_ms, dot_damage) in states {
        let chance = target_status.resisted_chance(kind, level, chance);
        let level = target_status.weakened(kind, level);
        let duration_ms = target_status.equipment.duration(kind, duration_ms);
        if duration_ms > 0 && chance > 0 && rng.random_range(0u8..100) < chance.min(100) {
            if target_status
                .bad_status
                .apply(kind, duration_ms, dot_damage, level, source_uid)
            {
                changed = true;
            }
            target_status.bad_status.set_amount(kind, curse_amount(skill, kind));
        }
    }
    changed
}

/// Rolls debuffs from a cast skill and an optional active weapon imbue onto `target_status`.
/// Returns true if the target's BadStatus bitmask changed.
pub(crate) fn roll_and_apply_debuffs(
    skill: &RefSkillData,
    attacker_imbue: Option<&ActiveSkillBuff>,
    source_uid: u32,
    target_status: &mut ActiveStatusEffects,
) -> bool {
    let mut rng = rand::rng();
    let mut changed = roll_states(extract_skill_debuffs(skill), skill, source_uid, target_status);

    if let Some(imbue) = attacker_imbue {
        for &(kind, chance, level, duration_ms, dot_damage) in &imbue.imbue_states {
            let chance = target_status.resisted_chance(kind, level, chance);
            let level = target_status.weakened(kind, level);
            let duration_ms = target_status.equipment.duration(kind, duration_ms);
            if duration_ms > 0 && chance > 0 && rng.random_range(0u8..100) < chance.min(100) {
                if target_status
                    .bad_status
                    .apply(kind, duration_ms, dot_damage, level, source_uid)
                {
                    changed = true;
                }
            }
        }
    }

    changed
}

/// Constructs an `ActiveSkillBuff` from a buff or imbue `RefSkillData`.
pub(crate) fn build_skill_buff(skill: &RefSkillData, token: u32, max_hp: u32, max_mp: u32) -> ActiveSkillBuff {
    // Type 1 also includes instant utility buffs such as Grass Walk.
    let is_imbue = matches!(skill.type_, SkillType::Imbue)
        && skill.params.iter().any(|p| matches!(p, SkillParam::Attack { .. }));
    let mut duration_ms = if skill.timings.duration > 0 {
        skill.timings.duration as u32
    } else if is_imbue {
        15_000
    } else {
        30_000
    };
    let mut mods = CombatStatModifiers::default();
    let mut imbue_min = 0u32;
    let mut imbue_max = 0u32;
    let mut is_berserk = false;
    let mut bonus_hp = 0u32;
    let mut bonus_mp = 0u32;

    for param in &skill.params {
        match *param {
            SkillParam::Duration(ms) if ms > 0 => duration_ms = ms,
            SkillParam::Attack { min, max, .. } if is_imbue => {
                imbue_min = imbue_min.max(min);
                imbue_max = imbue_max.max(max);
            },
            SkillParam::IncreaseDefense { phys, mag, .. } => {
                mods.phy_def_flat += phys as f32;
                mods.mag_def_flat += mag as f32;
            },
            SkillParam::IncreaseDamage { phys, mag } => {
                mods.phy_atk_pct += f32::from(phys);
                mods.mag_atk_pct += f32::from(mag);
            },
            SkillParam::IncreaseAttackPower { physical, magical } => {
                mods.phy_atk_flat += f32::from(physical);
                mods.mag_atk_flat += f32::from(magical);
            },
            // "Reduce %d%% Phy. def. pwr. of shield, Increase %d Phy. atk. pwr."
            SkillParam::Extension { ref tag, ref values } if tag == "spda" => {
                if let [percent, points] = values[..] {
                    mods.shield_def_loss_pct = mods.shield_def_loss_pct.max(percent.min(100) as f32);
                    mods.phy_atk_flat += points as f32;
                }
            },
            SkillParam::Extension { ref tag, ref values } if tag == "reat" => {
                if let [mask, points] = values[..] {
                    mods.state_reduction = Some((mask, points));
                }
            },
            SkillParam::ReduceNegativeEffects { kind, amount, .. } => {
                mods.state_reduction = Some((kind.into(), amount.into()));
            },
            SkillParam::IncreaseCrit { amount, .. } => {
                mods.crit_flat += f32::from(amount);
            },
            SkillParam::IncreaseHitRate { attack_rate, hit_rate } => {
                mods.hit_rate_flat += f32::from(attack_rate.max(hit_rate));
            },
            SkillParam::IncreaseEvasion { evasion, parry } => {
                mods.parry_rate_flat += f32::from(evasion.max(parry));
            },
            SkillParam::BlockRatio { percent, .. } => {
                mods.block_flat += f32::from(percent);
            },
            // Snow Shield (`dgmp`) pays with MP. The other one (`odar`) names the
            // kinds of damage in a mask: 4 physical, 8 magical.
            SkillParam::AbsorbDamage { level: mask, percent } if mask != 0 => {
                if mask & 4 != 0 { mods.absorb_physical_pct = mods.absorb_physical_pct.max(f32::from(percent)); }
                if mask & 8 != 0 { mods.absorb_magical_pct = mods.absorb_magical_pct.max(f32::from(percent)); }
            },
            SkillParam::Extension { ref tag, ref values } if tag == "dcmp" => {
                mods.mp_saving_pct = values.first().copied().unwrap_or_default() as f32;
            },
            SkillParam::Extension { ref tag, ref values } if tag == "rhru" => {
                mods.heal_received_pct = values.first().copied().unwrap_or_default() as f32;
            },
            SkillParam::AbsorbDamage { percent, .. } => {
                mods.snow_shield_absorb_pct = mods.snow_shield_absorb_pct.max(f32::from(percent));
            },
            SkillParam::Extension { ref tag, ref values } if tag == "hst3"
                && (super::devil::spirit_skill(skill) || super::fortress::ranks::is_rank(skill.ref_id)) =>
            {
                mods.speed_pct += values.first().copied().unwrap_or_default() as f32;
            },
            SkillParam::IncreaseSpeed(pct) => {
                mods.speed_pct += pct as f32;
            },
            // Rogue sprint. The client prints it like `hste`, as percent.
            SkillParam::Extension { ref tag, ref values } if tag == "hst2" => {
                mods.speed_pct += values.first().copied().unwrap_or_default() as f32;
            },
            SkillParam::Extension { ref tag, ref values } if tag == "thrd" => {
                mods.hit_rate_flat -= values.first().copied().unwrap_or_default() as f32;
            },
            SkillParam::Extension { ref tag, ref values } if tag == "terd" => {
                mods.parry_rate_flat -= values.first().copied().unwrap_or_default() as f32;
            },
            SkillParam::Extension { ref tag, ref values } if tag == "dmgr" => {
                if let [chance, physical, magical, radius] = values[..] {
                    mods.reflect = Some(Reflection { chance, physical, magical, radius });
                }
            },
            // The price of a stance. The client prints "Decrease ... %d%%" for each.
            SkillParam::Extension { ref tag, ref values } if matches!(tag.as_str(), "pmdp" | "pmdg" | "pmhp") => {
                if let [_, first, second, ..] = values[..] {
                    let (first, second) = (first.min(100) as f32, second.min(100) as f32);
                    match tag.as_str() {
                        "pmdp" => { mods.phy_def_pct -= first; mods.mag_def_pct -= second; },
                        "pmdg" => { mods.phy_atk_pct -= first; mods.mag_atk_pct -= second; },
                        // The first number would be points. No skill uses it.
                        _ => mods.max_hp_loss_pct = mods.max_hp_loss_pct.max(second),
                    }
                }
            },
            SkillParam::Extension { ref tag, .. } if tag == "hitm" => {
                mods.scorn_reach = skill.params.iter().find_map(|param| match *param {
                    SkillParam::Linked { distance, .. } => distance.map(|reach| reach.get() as f32),
                    _ => None,
                }).unwrap_or(200.0);
            },
            SkillParam::Extension { ref tag, ref values } if tag == "chcr" || tag == "cmcr" => {
                let percent = values.first().map_or(0, |&percent| percent.min(100) as u8);
                if tag == "chcr" { mods.end_loss_pct.0 = percent } else { mods.end_loss_pct.1 = percent }
            },
            SkillParam::Extension { ref tag, ref values } if tag == "dcri" => {
                mods.critical_evasion += values.first().copied().unwrap_or_default() as f32;
            },
            // What the first number (1 or 3) means is unknown. The client prints only the level.
            SkillParam::Extension { ref tag, ref values } if tag == "pola" => {
                mods.quiet_level = mods.quiet_level.max(values.get(1).copied().unwrap_or_default());
            },
            SkillParam::IncreaseTaunt { aggro_percent, .. } => mods.threat_pct += f32::from(aggro_percent),
            SkillParam::Real { buff_interference: mask, chance: percent, level } => {
                mods.resistance = Some(StateResistance { mask, percent, level });
            },
            SkillParam::IncreaseStr { amount, unknown } => mods.strength = (amount.into(), unknown),
            SkillParam::IncreaseInt { amount, unknown } => mods.intelligence = (amount.into(), unknown),
            SkillParam::IncreaseRange(extra) => mods.shot_range += f32::from(extra),
            SkillParam::IncreaseBerserk(val) => {
                is_berserk = true;
                mods.berserk_bonus += f32::from(val) / 100.0;
            },
            SkillParam::IncreaseHP { absolute, percent } => {
                bonus_hp = bonus_hp
                    .saturating_add(absolute)
                    .saturating_add((u64::from(max_hp) * u64::from(percent) / 100) as u32);
            },
            SkillParam::IncreaseMP { absolute, percent } => {
                bonus_mp = bonus_mp
                    .saturating_add(absolute)
                    .saturating_add((u64::from(max_mp) * u64::from(percent) / 100) as u32);
            },
            _ => {},
        }
    }

    let imbue_states = if is_imbue { extract_skill_debuffs(skill) } else { Vec::new() };

    ActiveSkillBuff {
        skill_id: skill.ref_id,
        group_id: skill.group,
        token,
        origin: Default::default(),
        buff_interference: skill.buff_interference,
        remaining_ms: duration_ms.max(1_000),
        longer_ms: 0,
        mods,
        imbue_min,
        imbue_max,
        imbue_states,
        is_imbue,
        is_berserk,
        bonus_hp,
        bonus_mp,
        sight: super::stealth::SightEffect::of(skill),
    }
}

fn effective_run_speed(base: f32, effects: &ActiveStatusEffects, drug_percent: u32) -> f32 {
    // Always recompute from the unmodified rate so replacement and expiry are reversible.
    let bonus = effects.buffs.iter().map(|buff| buff.mods.speed_pct)
        .fold(drug_percent as f32, f32::max);
    let normal = base * (1.0 + bonus / 100.0) * effects.bad_status.speed_share() * super::stealth::speed_share(effects);
    // Red Berserk stacks with the winning speed buff. Always start from base,
    // including when a buff expires while the player is still in Berserk.
    if effects.frenzy_until.is_some() { normal * 2.0 } else { normal }
}

/// The official 1.696 handler for 30D0 (00DCD950) writes absolute walk and
/// run rates. 30BF changes the body and pace, not these two values.
pub(crate) fn sync_run_speed(
    mut players: Query<(Entity, &GameEntity, &mut crate::agent::component::Agent,
        &ActiveStatusEffects, Option<&crate::comp::player::Buffed>, Has<crate::comp::monster::Monster>, &Health),
        Or<(With<crate::comp::net::Client>, With<crate::comp::monster::Monster>)>>,
    collector: Res<SynchronizationCollector>,
) {
    for (entity, actor, mut agent, effects, items, monster, health) in &mut players {
        // Death clears the states. A corpse needs no speed.
        if monster && health.is_dead() {
            continue;
        }
        let drug = items.and_then(|b| b.speed_drug.as_ref()).map_or(0, |d| d.bonus_percent);
        let speed = effective_run_speed(agent.base_run_speed, effects, drug);
        let walk = agent.base_walk_speed * effects.bad_status.speed_share() * super::stealth::speed_share(effects);
        if speed == agent.running_speed && walk == agent.walking_speed {
            continue;
        }
        agent.running_speed = speed;
        agent.walking_speed = walk;
        tracing::info!(source = actor.unique_id, speed, drug, "30D0 run speed changed");
        collector.send_update(Update::update_all(entity, silkroad_protocol::movement::ChangeSpeed {
            entity: actor.unique_id,
            walk_speed: walk,
            running_speed: speed,
        }));
    }
}

/// Ticks BadStatus DoTs/CC/expirations and timed skill buffs for all living entities (players and monsters).
pub(crate) fn tick_status_and_buffs(
    credit: super::credit::Credit,
    time: Res<Time>,
    collector: Res<SynchronizationCollector>,
    lookup: Res<EntityLookup>,
    fighters: super::free_pvp::Fighters,
    travelling: Query<(), (With<Player>, With<Recovery>)>,
    identities: Query<&GameEntity>,
    mut entity_died: MessageWriter<EntityDeath>,
    mut cmd: Commands,
    mut query: Query<
        (
            Entity,
            &GameEntity,
            &Position,
            (&mut Health, Option<&mut Mana>),
            &mut ActiveStatusEffects,
            &mut DamageReceiver,
            &mut AgentStateQueue,
            Option<&mut GoalTracker>,
            Option<&mut Player>,
            Option<&Invincible>,
            Has<PerformingSkill>,
            Has<Recovery>,
            Has<super::arrival::Untouchable>,
            Has<super::instance::Warded>,
        ),
        Without<Dead>,
    >,
) {
    let dt_ms = time.delta().as_millis().min(u32::MAX as u128) as u32;
    if dt_ms == 0 {
        return;
    }

    for (
        entity,
        game_entity,
        position,
        (mut health, mut mana),
        mut status,
        mut damage_receiver,
        mut state_queue,
        mut goal_tracker,
        mut player_opt,
        invincible,
        is_performing_skill,
        recovering,
        protected,
        warded,
    ) in query.iter_mut()
    {
        if health.is_dead() {
            continue;
        }

        // Nothing holds on to it, wherever it came from. Step 4 tells the clients.
        if warded {
            for token in status.end_curses_from(|_| true) {
                collector.send_update(Update::update_all(entity, SingleBuffRemoved { count: 1, token }));
            }
            status.bad_status.clear_all();
            status.player_sources.clear();
            status.trap = None;
        }

        // 1. Tick timed skill buffs & imbues
        let expired_buffs = status.tick_buffs(dt_ms);
        for expired in expired_buffs {
            expired.pay_end(&mut health, mana.as_deref_mut());
            collector.send_update(Update::update_all(
                entity,
                SingleBuffRemoved {
                    count: 1,
                    token: expired.token,
                },
            ));
        }

        // What another player caused ends with the fight: one side switched
        // free PvP off, joined the same team, entered a town, teleported or
        // logged out. Step 4 tells the clients, as for an effect that runs out.
        if !status.player_sources.is_empty() {
            let over: Vec<u32> = status.player_sources.iter().copied().filter(|&uid| {
                recovering
                    || !lookup.get_entity_for_id(uid).is_some_and(|source| {
                        !travelling.contains(source) && fighters.duel_allowed(source, entity)
                    })
            }).collect();
            for token in status.end_curses_from(|uid| over.contains(&uid)) {
                collector.send_update(Update::update_all(entity, SingleBuffRemoved { count: 1, token }));
            }
            let ActiveStatusEffects { player_sources, bad_status, curses, .. } = &mut *status;
            bad_status.end_from(|uid| over.contains(&uid));
            player_sources.retain(|&uid| bad_status.has_source(uid) || curses.iter().any(|&(_, by)| by == uid));
        }

        // 2. Tick BadStatus DoTs & durations
        let mut remaining = health.current_health;
        let mut last_source = 0;
        let outcome = status.bad_status.tick_with_damage(dt_ms, |uid, damage| {
            let removed = super::events::seasonal::hit_damage(game_entity.ref_id, damage).min(remaining);
            if removed == 0 || invincible.is_some() || recovering || protected { return; }
            remaining -= removed;
            last_source = uid;
            if uid != 0 {
                damage_receiver.record_damage(uid, u64::from(removed));
            }
        });
        // Direct hits already skip a loading player. Damage over time must too:
        // a death here would be lost in the world reset.
        if outcome.dot_damage > 0 && invincible.is_none() && !recovering && !protected {
            let dot_dmg = health.current_health - remaining;
            health.reduce(dot_dmg);
            if health.is_dead() {
                if let Some(goal) = goal_tracker.as_deref_mut() {
                    goal.reset();
                }
                if let Some(player) = player_opt.as_deref_mut() {
                    player.reverse.death(*position);
                }
                let (had_bad, removed_tokens) = status.clear_all();
                for token in removed_tokens {
                    collector.send_update(Update::update_all(entity, SingleBuffRemoved { count: 1, token }));
                }
                if had_bad || status.last_sent_bad_status_mask != 0 {
                    status.last_sent_bad_status_mask = 0;
                    collector.send_update(Update::update_all(
                        entity,
                        EntityBarsUpdate {
                            unique_id: game_entity.unique_id,
                            source: EntityBarUpdateSource::Damage,
                            updates: EntityBarUpdates::Status {
                                effects: 0,
                                levels: Vec::new(),
                            },
                        },
                    ));
                }
                // The whole identity: quests compare it before they credit a kill.
                let killer = (last_source != 0)
                    .then(|| lookup.get_entity_for_id(last_source))
                    .flatten()
                    .and_then(|source| identities.get(source).ok().map(|actor| EntityReference(source, *actor)));
                entity_died.write(EntityDeath {
                    died: EntityReference(entity, *game_entity),
                    killer: credit.killer(entity, &damage_receiver, killer),
                });
                state_queue.clear();
                state_queue.push(Transition::force(AgentState::Dead));
                continue;
            }
        }

        // 3. Enforce Hard CC (Stun / Freeze / Sleep / Petrify / Fear / Bind)
        // A monster keeps its goal, or it would give up and walk home to heal.
        if status.is_action_blocked() && is_performing_skill {
            if let Some(goal) = goal_tracker.as_deref_mut().filter(|_| player_opt.is_some()) {
                goal.reset();
            }
            if player_opt.is_some() {
                use silkroad_protocol::combat::{PerformActionError, PerformActionResponse};
                collector.send_update(Update::self_update(entity,
                    PerformActionResponse::Stop(PerformActionError::Completed)));
            }
            cmd.entity(entity).try_remove::<PerformingSkill>().try_insert(Idle);
        }
        // The movement system stops blocked walkers and tells the clients.

        // 4. Broadcast 0x3057 Status bitmask whenever active debuffs change
        let current_mask = status.bad_status.bitmask_u32();
        let applied = status.bad_status.take_applications();
        let timer_reset = player_opt.is_some() && applied & current_mask != 0;
        if current_mask != status.last_sent_bad_status_mask || timer_reset {
            status.last_sent_bad_status_mask = current_mask;
            // The 3057 receiver allocates detail slots only for other entities.
            // The owner needs 30D2 first, even for a single burn.
            if player_opt.is_some() && current_mask != 0 {
                use silkroad_protocol::world::{PersonalStatus, StatusDetail, STATES_WITH_LEVEL};
                let entries = status.bad_status.in_bit_order().map(|state| StatusDetail {
                    duration_ticks: state.duration_ms.div_ceil(100),
                    elapsed_ticks: (state.duration_ms.div_ceil(100) - state.remaining_ms.div_ceil(100))
                        .min(u16::MAX.into()) as u16,
                    // The first six effects have a 16-bit field. Use the
                    // server's effect level until a distinct power is known.
                    value: if state.kind.bit() & (STATES_WITH_LEVEL | 0x3f) != 0 {
                        u16::from(state.level)
                    } else { 0 },
                }).collect();
                tracing::info!(uid = game_entity.unique_id, current_mask, "30D2 before 3057 status");
                collector.send_update(Update::self_update(entity, PersonalStatus { effects: current_mask, entries }));
            }
            collector.send_update(Update::update_all(entity, status.bars_update(game_entity.unique_id)));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use silkroad_data::skilldata::{AutoAttack, SkillTimings, TargetOption};

    pub(crate) fn dummy_skill(type_: SkillType, params: Vec<SkillParam>) -> RefSkillData {
        RefSkillData {
            ref_id: 9001,
            group: 100,
            id: "SKILL_TEST".to_string(),
            original: None,
            level: 1,
            type_,
            next_in_chain: None,
            timings: SkillTimings {
                preparation_time: 0,
                cast_time: 0,
                duration: 15_000,
                cooldown: 1_000,
                next_delay: 0,
            },
            projectile_speed: 0,
            buff_interference: 0,
            auto_attack: AutoAttack::No,
            range: 0,
            requires_target: false,
            target: TargetOption::SELF,
            mastery: None,
            mastery_level: None,
            second_mastery_level: None,
            required_skills: Vec::new(),
            sp: 0,
            race: 0,
            weapon_requirements: [None, None],
            consumed_hp: 0,
            consumed_mp: 10,
            usage_chance: 100,
            usage_type: 0,
            params,
        }
    }

    #[test]
    fn passive_limits_survive_buff_expiration_and_death() {
        let passive=dummy_skill(SkillType::Passive,vec![SkillParam::IncreaseHP{absolute:102,percent:0},SkillParam::IncreaseHitRate{attack_rate:9,hit_rate:0}]);
        let mut status=ActiveStatusEffects::default();
        status.passives.push(build_skill_buff(&passive,0,1000,200));
        assert!(status.tick_buffs(999999).is_empty());
        status.clear_all();
        assert_eq!(status.total_bonus_hp(),102);
        assert_eq!(status.aggregate_modifiers().hit_rate_flat,9.);
        status.passives.clear();
        assert_eq!(status.total_bonus_hp(),0);
    }
    #[test]
    fn fixed_damage_requires_direct_enemy_target() {
        let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::FixedDamage(623)]);
        skill.requires_target = false;
        skill.target = TargetOption::ENEMY_MONSTER;
        assert!(is_buff_or_imbue_skill(&skill));
        skill.requires_target = true;
        assert_eq!(skill.directed_damage(), Some(623));
        assert!(!is_buff_or_imbue_skill(&skill));
        skill.target = TargetOption::SELF;
        assert!(is_buff_or_imbue_skill(&skill));
    }

    #[test]
    fn grass_walk_is_reversible_across_other_buffs_potions_and_recasts() {
        let mut row = vec!["0"; 129];
        for (index, value) in [(1, "1284"), (2, "260"), (3, "SKILL_CH_LIGHTNING_GYEONGGONG_A_10"),
            (7, "10"), (8, "1"), (18, "6"), (50, "255"), (51, "255"), (53, "407"),
            (68, "3"), (69, "1685418593"), (70, "491597"), (71, "1752396901"), (72, "47")] {
            row[index] = value;
        }
        let grass = row.join("\t").parse::<RefSkillData>().unwrap();
        assert!(!build_skill_buff(&grass, 1, 100, 100).is_imbue);
        let mut status = ActiveStatusEffects::default();
        status.add_or_replace_buff(build_skill_buff(&grass, 1, 100, 100));
        assert_eq!(effective_run_speed(50., &status, 0), 73.5);
        let mut fire = dummy_skill(SkillType::Action, vec![]);
        fire.ref_id += 1;
        fire.group += 1;
        fire.buff_interference = 103;
        assert!(status.add_or_replace_buff(build_skill_buff(&fire, 2, 100, 100)).is_empty());
        assert_eq!(effective_run_speed(50., &status, 25), 73.5);
        assert_eq!(effective_run_speed(50., &status, 100), 100.);
        assert_eq!(status.add_or_replace_buff(build_skill_buff(&grass, 3, 100, 100)), vec![1]);
        assert_eq!(effective_run_speed(50., &status, 0), 73.5);
        status.cancel_buff(3).unwrap();
        assert_eq!(effective_run_speed(50., &status, 50), 75.);
        status.add_or_replace_buff(build_skill_buff(&grass, 4, 100, 100));
        status.tick_buffs(491596);
        assert_eq!(effective_run_speed(50., &status, 0), 73.5);
        status.tick_buffs(1);
        assert_eq!(effective_run_speed(50., &status, 0), 50.);
    }

    /// The skill level is another scale. A cure compares its points with this.
    #[test]
    fn the_first_number_of_an_element_is_the_strength_of_its_state() {
        let skill = dummy_skill(SkillType::Action, vec![
            SkillParam::Freeze { unknown: 36, chance: 100 },
            SkillParam::Frostbite { unknown: 68, chance: 100 },
            SkillParam::EffectLightning { unknown: 108, unknown_2: 100, unknown_3: 0 },
            SkillParam::Burn { max: 172, chance: 100, min: 5 },
            SkillParam::Poison { unknown: 300, chance: 100, damage: 5 },
            SkillParam::Restrain { duration: 5_000, chance: 100, level: 3 },
        ]);
        let mut status = ActiveStatusEffects::default();
        roll_and_apply_debuffs(&skill, None, 1, &mut status);
        let levels: Vec<_> = status.bad_status.active().map(|(_, level)| level).collect();
        assert_eq!(levels, [36, 68, 108, 172, 255, 3], "by ascending bit");
        // The state of an imbue keeps its strength too.
        let imbue = dummy_skill(SkillType::Imbue, vec![
            SkillParam::Attack { kind: 2, phys: 0, min: 1, max: 1, mag: 100 },
            SkillParam::Burn { max: 90, chance: 100, min: 5 },
        ]);
        let mut status = ActiveStatusEffects::default();
        let plain = dummy_skill(SkillType::Action, vec![]);
        roll_and_apply_debuffs(&plain, Some(&build_skill_buff(&imbue, 1, 1, 1)), 1, &mut status);
        assert_eq!(status.bad_status.active().collect::<Vec<_>>(), [(BadStatusType::Burn, 90)]);
    }

    /// Fire Bolt at mastery level 20 and at 80. Both numbers used to be averaged: 40 and 130.
    #[test]
    fn burn_damage_leaves_out_the_strength_for_skills_and_imbues() {
        for (points, damage) in [(60, 20), (180, 80)] {
            let burn = || SkillParam::Burn { max: points, chance: 100, min: damage };
            let attack = SkillParam::Attack { kind: 2, phys: 0, min: 1, max: 1, mag: 100 };
            let bolt = dummy_skill(SkillType::Action, vec![burn()]);
            let imbue = build_skill_buff(&dummy_skill(SkillType::Imbue, vec![attack, burn()]), 1, 1, 1);
            let plain = dummy_skill(SkillType::Action, vec![]);
            for (skill, imbue) in [(&bolt, None), (&plain, Some(&imbue))] {
                let mut status = ActiveStatusEffects::default();
                roll_and_apply_debuffs(skill, imbue, 1, &mut status);
                assert_eq!(status.bad_status.active().collect::<Vec<_>>(), [(BadStatusType::Burn, points as u8)]);
                assert_eq!(status.bad_status.tick(2000).dot_damage, damage);
            }
        }
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to the local 1.696 Media.pk2"]
    fn packed_burns_hurt_by_their_third_number() {
        let skills = crate::world::packed_test_skills();
        for (id, points, damage) in [(8752, 60, 20), (8767, 180, 80), (1376, 61, 15), (3423, 192, 77)] {
            let skill = skills.find_id(id).unwrap();
            let burn = extract_skill_debuffs(skill).into_iter().find(|state| state.0 == BadStatusType::Burn).unwrap();
            assert_eq!((burn.2, burn.4), (points, damage), "{}", skill.id);
        }
    }

    #[test]
    fn a_rogue_sprint_runs_faster_and_a_slow_state_slows_the_rest() {
        let sprint = dummy_skill(SkillType::Action, vec![
            SkillParam::Duration(15_000),
            SkillParam::Extension { tag: "hst2".into(), values: vec![48] },
        ]);
        let mut status = ActiveStatusEffects::default();
        status.add_or_replace_buff(build_skill_buff(&sprint, 1, 100, 100));
        assert_eq!(effective_run_speed(50., &status, 0), 74.);
        assert_eq!(effective_run_speed(50., &status, 100), 100., "the better of skill and drug counts");
        status.bad_status.apply(BadStatusType::Dull, 5_000, 0, 1, 1);
        assert_eq!(effective_run_speed(50., &status, 100), 65.);
        status.tick_buffs(15_000);
        status.bad_status.cure(BadStatusType::Dull);
        assert_eq!(effective_run_speed(50., &status, 0), 50.);
    }

    #[test]
    fn a_blessing_adds_points_up_to_its_share_and_ends_with_the_buff() {
        use crate::comp::player::StatPoints;
        use crate::game::combat_stats::{build_character_stats_message, effective_stats};
        use silkroad_game_base::Stats;
        let points = StatPoints::new(Stats::new_preallocated(60, 30), 0);
        let mut strength = dummy_skill(SkillType::Action, vec![SkillParam::IncreaseStr { amount: 25, unknown: 50 }]);
        strength.group = 1;
        let mut mind = dummy_skill(SkillType::Action, vec![SkillParam::IncreaseInt { amount: 25, unknown: 50 }]);
        (mind.ref_id, mind.group) = (9002, 2);
        let window = |status: &ActiveStatusEffects| {
            let stats = build_character_stats_message(20, &points, None, None, Some(status));
            (stats.strength, stats.intelligence, stats.max_hp, stats.max_mp, stats.phys_attack_max)
        };
        let mut status = ActiveStatusEffects::default();
        let plain = window(&status);
        status.add_or_replace_buff(build_skill_buff(&strength, 1, 100, 100));
        status.add_or_replace_buff(build_skill_buff(&mind, 2, 100, 100));
        let blessed = window(&status);
        // 25 INT is more than half of 30, so only 15 count.
        assert_eq!((blessed.0, blessed.1), (85, 45));
        let whole = Stats::new(85, 45);
        assert_eq!((blessed.2, blessed.3), (whole.max_health(20), whole.max_mana(20)));
        assert!(blessed.4 > plain.4);
        let fight = effective_stats(&points, None, Some(&status));
        assert_eq!((fight.strength(), fight.intelligence()), (85, 45), "the fight uses the same values");
        status.cancel_buff(1).unwrap();
        status.cancel_buff(2).unwrap();
        assert_eq!(window(&status), plain);
    }

    #[test]
    #[ignore = "requires the local 1.696 Media pack"]
    fn packed_bow_skills_lengthen_shots_and_only_shots() {
        use silkroad_game_base::AttackSkill;
        let skill = |code: &str| crate::world::packed_test_skills().iter().find(|s| s.id == code).unwrap();
        let item = |code: &str| Some(crate::world::packed_test_items().iter().find(|i| i.common.id == code).unwrap());
        let (bow, crossbow, sword) = (item("ITEM_CH_BOW_03_A"), item("ITEM_EU_CROSSBOW_03_A"), item("ITEM_CH_SWORD_03_A"));
        let mut status = ActiveStatusEffects::default();
        assert_eq!(status.shot_range(bow), 0.);
        status.add_or_replace_buff(build_skill_buff(skill("SKILL_CH_BOW_NORMAL_A_01"), 1, 100, 100));
        assert_eq!((status.shot_range(bow), status.shot_range(sword), status.shot_range(None)), (20., 0., 0.));
        let reach = |code: &str, weapon: Option<&silkroad_data::itemdata::RefItemData>| {
            AttackSkill::get_range_for_attack(skill(code), weapon) - f32::from(skill(code).range)
                - f32::from(weapon.unwrap().range.unwrap().get())
        };
        assert_eq!(reach("SKILL_EU_ROG_BOWA_FAST_A_01", crossbow), 150.);
        assert_eq!(reach("SKILL_EU_ROG_BOWA_RANGE_A_12", crossbow), 70.);
        assert_eq!(reach("SKILL_CH_BOW_NORMAL_A_01", bow), 0., "casting the buff reaches no further");
        // Every blessing and sprint of the data has an effect.
        let mut counts = (0, 0);
        for skill in crate::world::packed_test_skills().iter() {
            let mods = build_skill_buff(skill, 1, 100, 100).mods;
            if skill.id.starts_with("SKILL_EU_CLERIC_BLESSA_") && (skill.id.contains("_STR_") || skill.id.contains("_INT_")) {
                assert!(mods.strength.0 + mods.intelligence.0 > 0, "{}", skill.id);
                counts.0 += 1;
            }
            if skill.id.starts_with("SKILL_EU_ROG_DAGGERA_SPEED_") {
                assert!(mods.speed_pct >= 48., "{}", skill.id);
                counts.1 += 1;
            }
        }
        assert!(counts.0 >= 35 && counts.1 >= 12, "{counts:?}");
    }

    #[test]
    fn a_resistance_lowers_the_chance_of_its_states_up_to_its_grade() {
        let guard = dummy_skill(SkillType::Action, vec![
            SkillParam::Real { buff_interference: BadStatusType::Stun.bit() | BadStatusType::Bind.bit(), chance: 50, level: 3 },
        ]);
        let mut status = ActiveStatusEffects::default();
        assert_eq!(status.resisted_chance(BadStatusType::Stun, 1, 80), 80);
        status.add_or_replace_buff(build_skill_buff(&guard, 1, 100, 100));
        assert_eq!(status.resisted_chance(BadStatusType::Stun, 3, 80), 40);
        assert_eq!(status.resisted_chance(BadStatusType::Stun, 4, 80), 80, "a higher grade");
        assert_eq!(status.resisted_chance(BadStatusType::Sleep, 1, 80), 80, "another state");
        status.passives.push(build_skill_buff(&guard, 0, 100, 100));
        assert_eq!(status.resisted_chance(BadStatusType::Bind, 1, 80), 20, "a second source halves the rest");
        // The roll uses it.
        let full = dummy_skill(SkillType::Action, vec![
            SkillParam::Real { buff_interference: BadStatusType::Stun.bit(), chance: 100, level: 3 },
        ]);
        status.passives.push(build_skill_buff(&full, 0, 100, 100));
        let stun = dummy_skill(SkillType::Action, vec![SkillParam::Stun { duration: 5_000, chance: 100, level: 3 }]);
        assert!(!roll_and_apply_debuffs(&stun, None, 1, &mut status) && status.bad_status.is_empty());
    }

    /// "Increase %d Phy./Mag. atk. pwr." and "Reduce %d%% Phy. def. pwr. of shield".
    #[test]
    fn attack_power_is_points_and_a_stance_costs_the_shield() {
        let of = |param| build_skill_buff(&dummy_skill(SkillType::Action, vec![param]), 1, 100, 100).mods;
        let power = of(SkillParam::IncreaseAttackPower { physical: 265, magical: 363 });
        assert_eq!([power.phy_atk_flat, power.mag_atk_flat, power.phy_atk_pct, power.mag_atk_pct], [265., 363., 0., 0.]);
        let stance = of(SkillParam::Extension { tag: "spda".into(), values: vec![110, 176] });
        assert_eq!([stance.shield_def_loss_pct, stance.phy_atk_flat, stance.phy_def_pct], [100., 176., 0.]);
    }

    #[test]
    fn a_disease_opens_the_door_for_other_states_of_skills_and_imbues() {
        let ill = dummy_skill(SkillType::Action, vec![SkillParam::Disease { duration: 20_000, chance: 100, level: 3, unknown: 20 }]);
        let mut status = ActiveStatusEffects::default();
        assert!(roll_and_apply_debuffs(&ill, None, 1, &mut status));
        assert_eq!(status.resisted_chance(BadStatusType::Stun, 1, 50), 60);
        assert_eq!(status.resisted_chance(BadStatusType::Stun, 1, 90), 100, "never more than certain");
        assert_eq!(status.resisted_chance(BadStatusType::Stun, 1, 0), 0);
        // An imbue meets the resistances too.
        let imbue = build_skill_buff(&dummy_skill(SkillType::Imbue, vec![
            SkillParam::Attack { kind: 2, phys: 0, min: 1, max: 1, mag: 100 },
            SkillParam::Burn { max: 90, chance: 100, min: 5 },
        ]), 1, 1, 1);
        let guard = dummy_skill(SkillType::Action, vec![
            SkillParam::Real { buff_interference: BadStatusType::Burn.bit(), chance: 100, level: 90 },
        ]);
        status.passives.push(build_skill_buff(&guard, 0, 100, 100));
        roll_and_apply_debuffs(&dummy_skill(SkillType::Action, vec![]), Some(&imbue), 1, &mut status);
        assert!(!status.bad_status.has(BadStatusType::Burn));
    }

    /// Fire Shield (`bgra`) and three passives (`reat`): the state comes, but a weaker cure ends it.
    #[test]
    fn a_state_arrives_weaker_behind_a_shield_of_fire() {
        let burn = dummy_skill(SkillType::Action, vec![SkillParam::Burn { max: 100, chance: 100, min: 5 }]);
        let shield = dummy_skill(SkillType::Action, vec![SkillParam::ReduceNegativeEffects { kind: 63, amount: 78, empty: 0 }]);
        let passive = dummy_skill(SkillType::Passive, vec![SkillParam::Extension { tag: "reat".into(), values: vec![28, 200] }]);
        let mut status = ActiveStatusEffects::default();
        let level = |status: &mut ActiveStatusEffects| {
            roll_and_apply_debuffs(&burn, None, 1, status);
            status.bad_status.active().next().unwrap()
        };
        assert_eq!(level(&mut status), (BadStatusType::Burn, 100));
        status.add_or_replace_buff(build_skill_buff(&shield, 1, 100, 100));
        assert_eq!(level(&mut status), (BadStatusType::Burn, 22));
        status.passives.push(build_skill_buff(&passive, 0, 100, 100));
        assert_eq!(level(&mut status), (BadStatusType::Burn, 1));
        assert_eq!(status.weakened(BadStatusType::Stun, 9), 9, "not in the mask");
    }

    #[test]
    #[ignore = "requires the local 1.696 Media pack"]
    fn packed_states_of_players_carry_their_numbers() {
        use BadStatusType::*;
        let mut seen = std::collections::BTreeMap::new();
        for skill in crate::world::packed_test_skills().iter().filter(|s| s.id.starts_with("SKILL_CH_") || s.id.starts_with("SKILL_EU_")) {
            for (kind, ..) in extract_skill_debuffs(skill) {
                if matches!(kind, Darkness | Disease | Bleed | Panic | ShortSight) {
                    let amount = curse_amount(skill, kind);
                    let range = seen.entry(kind).or_insert((amount, amount));
                    *range = (range.0.min(amount), range.1.max(amount));
                }
            }
        }
        println!("{seen:?}");
        assert_eq!((seen[&Darkness], seen[&Disease], seen[&Panic]), ((30, 30), (20, 20), (50, 50)));
        assert!(seen[&Bleed].0 >= 10 && seen[&Bleed].1 <= 20 && seen[&ShortSight].0 >= 50 && seen[&ShortSight].1 <= 65);
    }

    /// Client 007453F0 shows cspd as state 17 and csmd as state 18.
    #[test]
    fn a_curse_shows_its_own_state_and_carries_the_amount_of_the_skill() {
        let skill = dummy_skill(SkillType::Action, vec![
            SkillParam::DecreasePhysicalDefense { duration: 30_000, chance: 100, level: 2, value: 17 },
            SkillParam::DecreaseMagicalDefense { duration: 30_000, chance: 100, level: 2, value: 49 },
            SkillParam::Impotent { duration: 30_000, chance: 100, level: 2, unknown: 35 },
            SkillParam::Division { duration: 30_000, chance: 100, level: 2, unknown: 30 },
        ]);
        let mut status = ActiveStatusEffects::default();
        assert!(roll_and_apply_debuffs(&skill, None, 1, &mut status));
        assert_eq!(status.bad_status.bitmask_u32(), 0x1E_0000);
        let mods = status.aggregate_modifiers();
        assert_eq!((mods.phy_def_curse, mods.mag_def_curse), (17., 49.));
        assert_eq!((mods.damage_dealt_pct, mods.damage_taken_pct), (-35., 30.));
        status.bad_status.tick(30_000);
        let mods = status.aggregate_modifiers();
        assert_eq!((mods.phy_def_curse, mods.damage_dealt_pct, mods.damage_taken_pct), (0., 0., 0.));
    }

    #[test]
    fn a_curse_that_misses_changes_nothing() {
        let skill = dummy_skill(SkillType::Action, vec![
            SkillParam::DecreasePhysicalDefense { duration: 30_000, chance: 0, level: 2, value: 17 },
        ]);
        let mut status = ActiveStatusEffects::default();
        assert!(!roll_and_apply_debuffs(&skill, None, 1, &mut status));
        assert_eq!(status.aggregate_modifiers().phy_def_curse, 0.);
    }

    #[test]
    #[ignore = "requires the local 1.696 Media pack"]
    fn packed_curses_have_the_state_of_their_description() {
        let first = |code: &str| {
            let skill = crate::world::packed_test_skills().iter().find(|s| s.id == code).unwrap();
            let (kind, ..) = extract_skill_debuffs(skill)[0];
            (kind, curse_amount(skill, kind))
        };
        assert_eq!(first("SKILL_EU_WARLOCK_RAZEA_PHYSICAL_A_01"), (BadStatusType::Decay, 17));
        assert_eq!(first("SKILL_EU_WARLOCK_RAZEA_MAGICAL_A_01").0, BadStatusType::Weaken);
        assert_eq!(first("SKILL_EU_WARLOCK_RAZEA_INT_A_08"), (BadStatusType::Division, 35));
        assert_eq!(first("SKILL_CH_WATER_CANCEL_F_04"), (BadStatusType::Division, 35));
        assert_eq!(first("SKILL_CH_WATER_CANCEL2_C_02"), (BadStatusType::Impotent, 30));
        // No curse of a player comes without a strength. Three bosses have an Impotent of 0.
        let players = |id: &str| id.starts_with("SKILL_CH_") || id.starts_with("SKILL_EU_");
        for skill in crate::world::packed_test_skills().iter().filter(|s| players(&s.id)) {
            for (kind, ..) in extract_skill_debuffs(skill) {
                if matches!(kind, BadStatusType::Decay | BadStatusType::Weaken
                    | BadStatusType::Impotent | BadStatusType::Division) {
                    assert!(curse_amount(skill, kind) > 0, "{}", skill.id);
                }
            }
        }
    }

    /// Ice imbue 91 freezes at 5 % and gives frostbite at 25 %.
    #[test]
    fn every_state_of_an_imbue_has_its_own_chance() {
        let states = |freeze, frostbite| {
            let imbue = build_skill_buff(&dummy_skill(SkillType::Imbue, vec![
                SkillParam::Attack { kind: 2, phys: 0, min: 1, max: 1, mag: 100 },
                SkillParam::Freeze { unknown: 1, chance: freeze },
                SkillParam::Frostbite { unknown: 1, chance: frostbite },
            ]), 1, 1, 1);
            let mut status = ActiveStatusEffects::default();
            roll_and_apply_debuffs(&dummy_skill(SkillType::Action, vec![]), Some(&imbue), 1, &mut status);
            [BadStatusType::Freezing, BadStatusType::Frostbite].map(|kind| status.bad_status.has(kind))
        };
        assert_eq!(states(100, 0), [true, false]);
        assert_eq!(states(0, 100), [false, true]);
        assert_eq!(states(100, 100), [true, true]);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to the local 1.696 Media.pk2"]
    fn packed_ice_imbue_keeps_both_states() {
        let skills = crate::world::packed_test_skills();
        let imbue = build_skill_buff(skills.find_id(91).unwrap(), 1, 1, 1);
        let states: Vec<_> = imbue.imbue_states.iter().map(|state| (state.0, state.1)).collect();
        assert_eq!(states, [(BadStatusType::Freezing, 5), (BadStatusType::Frostbite, 25)]);
    }

    #[test]
    fn imbue_and_snow_shield_buffs_parse_and_replace_cleanly() {
        let fire_imbue = dummy_skill(
            SkillType::Imbue,
            vec![
                SkillParam::Duration(15_000),
                SkillParam::Attack {
                    kind: 2,
                    phys: 0,
                    min: 40,
                    max: 60,
                    mag: 100,
                },
                SkillParam::Burn {
                    max: 24,
                    chance: 20,
                    min: 16,
                },
            ],
        );
        let snow_shield = dummy_skill(
            SkillType::Action,
            vec![
                SkillParam::Duration(300_000),
                SkillParam::AbsorbDamage { level: 0, percent: 45 },
                SkillParam::IncreaseDefense {
                    phys: 30,
                    mag: 40,
                    unknown: 0,
                },
            ],
        );

        assert!(is_buff_or_imbue_skill(&fire_imbue));
        assert!(is_buff_or_imbue_skill(&snow_shield));

        let mut status = ActiveStatusEffects::default();
        let b1 = build_skill_buff(&fire_imbue, 10, 1000, 1000);
        assert!(b1.is_imbue);
        assert_eq!(b1.imbue_min, 40);
        assert_eq!(b1.imbue_max, 60);
        assert_eq!(b1.imbue_states.iter().map(|s| s.0).collect::<Vec<_>>(), [BadStatusType::Burn]);

        let mut b2 = build_skill_buff(&snow_shield, 20, 1000, 1000);
        b2.skill_id = 9002;
        b2.group_id = 200;

        assert!(status.add_or_replace_buff(b1).is_empty());
        assert!(status.add_or_replace_buff(b2).is_empty());
        assert_eq!(status.snow_shield_pct(), 45.0);
        let mods = status.aggregate_modifiers();
        assert_eq!(mods.phy_def_flat, 30.0);
        assert_eq!(mods.mag_def_flat, 40.0);

        // Replacing fire imbue with another imbue evicts token 10 cleanly
        let mut ice_imbue = build_skill_buff(&fire_imbue, 30, 1000, 1000);
        ice_imbue.skill_id = 9003;
        ice_imbue.group_id = 300;
        let evicted = status.add_or_replace_buff(ice_imbue);
        assert_eq!(evicted, vec![10]);

        // Cancel snow shield by token or skill_id
        assert!(status.cancel_buff(9002).is_some());
        assert_eq!(status.snow_shield_pct(), 0.0);
    }
}
