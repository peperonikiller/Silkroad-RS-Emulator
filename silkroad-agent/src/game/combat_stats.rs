use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::{Player, StatPoints};
use crate::comp::status::ActiveStatusEffects;
use crate::game::alchemy::stones::BlueBonuses;
use crate::sync::{SynchronizationCollector, Update};
use bevy::prelude::*;
use silkroad_game_base::{
    compute_character_combat_stats, CombatStatModifiers, ComputedCombatStats, SpawningState, Stats,
};
use silkroad_protocol::character::CharacterStatsMessage;
use std::collections::HashMap;

/// Only worn, usable gear contributes. Never persist these values as spent
/// character points or apply them twice on the next login.
pub(crate) fn equipment_bonuses(inventory: Option<&PlayerInventory>) -> BlueBonuses {
    let mut effects = BlueBonuses::default();
    if let Some(inventory) = inventory {
        for (slot, item) in inventory.equipment_items() {
            if super::devil::is_spirit(item) {
                if slot != super::devil::SLOT || !super::devil::add_bonuses(item, &mut effects) {
                    continue;
                }
            }
            if !item.magic_options().is_empty() && !item.broken() {
                effects.absorb(item.magic_options());
            }
        }
        for item in super::jobs::gear::counted(inventory) {
            effects.absorb(item.magic_options());
        }
        effects.resist_all(super::sets::Worn::of(inventory).resist());
    }
    effects
}

pub(crate) fn vital_limits(
    level: u8,
    points: &StatPoints,
    bonuses: BlueBonuses,
    status: Option<&ActiveStatusEffects>,
) -> (u32, u32) {
    let bonuses = status.map_or(bonuses, |status| status.blessed(bonuses, points.stats()));
    let (hp, mp) = bonuses.limits(points.stats(), level);
    let loss = status.map_or(0.0, |status| status.aggregate_modifiers().max_hp_loss_pct).clamp(0.0, 90.0);
    let hp = hp.saturating_add(status.map_or(0, ActiveStatusEffects::total_bonus_hp));
    (
        (f64::from(hp) * (1.0 - f64::from(loss) / 100.0)).round() as u32,
        mp.saturating_add(status.map_or(0, ActiveStatusEffects::total_bonus_mp)),
    )
}

/// STR and INT with equipment and blessings, as the character window shows them.
pub(crate) fn effective_stats(
    points: &StatPoints,
    inventory: Option<&PlayerInventory>,
    status: Option<&ActiveStatusEffects>,
) -> Stats {
    let gear = equipment_bonuses(inventory);
    status.map_or(gear, |status| status.blessed(gear, points.stats())).stats(points.stats())
}

/// Returns the player's highest mastery level (used for weapon/force scaling and mastery gap).
pub(crate) fn highest_mastery_level(masteries: Option<&MasteryKnowledge>) -> u8 {
    masteries
        .map(|m| m.entries().map(|(_, lvl)| lvl).max().unwrap_or(0))
        .unwrap_or(0)
}

/// Computes authoritative RE-verified player combat stats from level, STR/INT, equipped items,
/// masteries, and active buffs/debuffs.
pub(crate) fn compute_player_combat_stats(
    level: u8,
    stat_points: &StatPoints,
    inventory: Option<&PlayerInventory>,
    masteries: Option<&MasteryKnowledge>,
    status: Option<&ActiveStatusEffects>,
) -> ComputedCombatStats {
    let blue = equipment_bonuses(inventory);
    let effective = effective_stats(stat_points, inventory, status);
    let mut mods = status
        .map(ActiveStatusEffects::aggregate_modifiers)
        .unwrap_or_else(CombatStatModifiers::default);
    mods.crit_flat += f32::from(blue.critical);
    mods.block_flat += f32::from(blue.block);
    let mastery_lvl = highest_mastery_level(masteries);
    let equipped: Vec<(&silkroad_data::itemdata::RefItemData, u8, u64)> = inventory
        .map(|inv| {
            let sets = super::sets::Worn::of(inv);
            inv.equipment_items()
                .map(|(_, item)| item)
                .filter(|item| !item.broken())
                .chain(super::jobs::gear::counted(inv))
                .map(|item| {
                    let level = item.upgrade_level().saturating_add(sets.reinforce(item));
                    let variance = super::devil::wire_variance(item);
                    if !item.magic_options().is_empty() && (blue.hit > 0 || blue.parry > 0) {
                        // MATTR_HR and MATTR_ER are item-local percentages.
                        let rates = crate::game::alchemy::stones::bonuses(item.magic_options());
                        let base = item.reference.bonuses(variance, level);
                        mods.hit_rate_flat += (base.hit * f32::from(rates.hit) / 100.).trunc();
                        mods.parry_rate_flat += (base.parry * f32::from(rates.parry) / 100.).trunc();
                    }
                    (item.reference, level, variance)
                })
                .collect()
        })
        .unwrap_or_default();

    let mut stats = compute_character_combat_stats(
        level,
        effective.strength(),
        effective.intelligence(),
        mastery_lvl,
        equipped,
        &mods,
    );
    stats.hit_rate *= 1. + f32::from(blue.hit_pct) / 100.;
    stats.parry_rate *= 1. + f32::from(blue.parry_pct) / 100.;
    if status.is_some_and(|s| crate::game::academy::honor::active(s, crate::game::academy::honor::BRONZE)) {
        stats.hit_rate *= 1.10;
    }
    stats
}

/// Builds a real `0x303D CharacterStatsMessage` reflecting actual equipment, masteries, and buffs/debuffs.
pub(crate) fn build_character_stats_message(
    level: u8,
    stat_points: &StatPoints,
    inventory: Option<&PlayerInventory>,
    masteries: Option<&MasteryKnowledge>,
    status: Option<&ActiveStatusEffects>,
) -> CharacterStatsMessage {
    let computed = compute_player_combat_stats(level, stat_points, inventory, masteries, status);
    let blue = equipment_bonuses(inventory);
    let effective = effective_stats(stat_points, inventory, status);
    let (hp, mp) = vital_limits(level, stat_points, blue, status);

    CharacterStatsMessage::new(
        computed.display_phy_atk_min(),
        computed.display_phy_atk_max(),
        computed.display_mag_atk_min(),
        computed.display_mag_atk_max(),
        computed.display_phy_def(),
        computed.display_mag_def(),
        computed.display_hit_rate(),
        computed.display_parry_rate(),
        hp,
        mp,
        effective.strength(),
        effective.intelligence(),
    )
}

/// Automatically pushes updated `0x303D` combat stats whenever a player changes equipment,
/// masteries, or active buffs/debuffs.
///
/// The running times of buffs count as changes in every tick, so the values decide.
pub(crate) fn sync_combat_stats_on_change(
    collector: Res<SynchronizationCollector>,
    query: Query<
        (
            Entity,
            &Player,
            &Leveled,
            &StatPoints,
            &PlayerInventory,
            &MasteryKnowledge,
            &ActiveStatusEffects,
        ),
        Or<(
            Changed<PlayerInventory>,
            Changed<MasteryKnowledge>,
            Changed<ActiveStatusEffects>,
        )>,
    >,
    mut gone: RemovedComponents<Player>,
    mut sent: Local<HashMap<Entity, CharacterStatsMessage>>,
) {
    for entity in gone.read() {
        sent.remove(&entity);
    }
    for (entity, player, level, stat_points, inventory, masteries, status) in query.iter() {
        if player.character.state != SpawningState::Finished {
            // After a loading screen the client needs them again.
            sent.remove(&entity);
            continue;
        }
        let msg = build_character_stats_message(
            level.current_level(),
            stat_points,
            Some(inventory),
            Some(masteries),
            Some(status),
        );
        if sent.insert(entity, msg) != Some(msg) {
            collector.send_update(Update::self_update(entity, msg));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_effects_send_the_stats_only_when_a_value_changes() {
        let mut app = App::new();
        app.init_resource::<SynchronizationCollector>().add_systems(bevy::prelude::Update, sync_combat_stats_on_change);
        let points = |strength| StatPoints::new(Stats::new_preallocated(strength, 20), 0);
        let bag = PlayerInventory::for_test(45);
        let person = (Player::for_test("one"), Leveled::new(20, 110), points(20), bag);
        let player = app.world_mut().spawn((person, MasteryKnowledge::new(&[]), ActiveStatusEffects::default())).id();
        let mut sent = |app: &mut App, change: &dyn Fn(&mut World)| {
            change(app.world_mut());
            // Every tick counts down the effects of everybody.
            app.world_mut().get_mut::<ActiveStatusEffects>(player).unwrap().set_changed();
            app.update();
            app.world_mut().resource_mut::<SynchronizationCollector>().collect_updates().len()
        };
        assert_eq!(sent(&mut app, &|_| {}), 1);
        for _ in 0..5 {
            assert_eq!(sent(&mut app, &|_| {}), 0);
        }
        assert_eq!(sent(&mut app, &|world| { world.entity_mut(player).insert(points(40)); }), 1);
        assert_eq!(sent(&mut app, &|_| {}), 0);
        // The client forgets them on a loading screen.
        let state = |state| move |world: &mut World| world.get_mut::<Player>(player).unwrap().character.state = state;
        assert_eq!(sent(&mut app, &state(SpawningState::Loading)), 0);
        assert_eq!(sent(&mut app, &state(SpawningState::Finished)), 1);
    }
}
