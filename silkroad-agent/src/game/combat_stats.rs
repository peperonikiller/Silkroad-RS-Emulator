use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::{Player, StatPoints};
use crate::comp::status::ActiveStatusEffects;
use crate::sync::{SynchronizationCollector, Update};
use bevy::prelude::*;
use silkroad_game_base::{
    compute_character_combat_stats, CombatStatModifiers, ComputedCombatStats, SpawningState,
};
use silkroad_protocol::character::CharacterStatsMessage;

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
    let mods = status
        .map(ActiveStatusEffects::aggregate_modifiers)
        .unwrap_or_else(CombatStatModifiers::default);
    let mastery_lvl = highest_mastery_level(masteries);
    let equipped: Vec<(&silkroad_data::itemdata::RefItemData, u8, u64)> = inventory
        .map(|inv| {
            inv.equipment_items()
                .filter(|(_, item)| !item.broken())
                .map(|(_, item)| (item.reference, item.upgrade_level(), item.variance.unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default();

    compute_character_combat_stats(
        level,
        stat_points.stats().strength(),
        stat_points.stats().intelligence(),
        mastery_lvl,
        equipped,
        &mods,
    )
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
    let bonus_hp = status.map_or(0, ActiveStatusEffects::total_bonus_hp);
    let bonus_mp = status.map_or(0, ActiveStatusEffects::total_bonus_mp);

    CharacterStatsMessage::new(
        computed.display_phy_atk_min(),
        computed.display_phy_atk_max(),
        computed.display_mag_atk_min(),
        computed.display_mag_atk_max(),
        computed.display_phy_def(),
        computed.display_mag_def(),
        computed.display_hit_rate(),
        computed.display_parry_rate(),
        stat_points.stats().max_health(level).saturating_add(bonus_hp),
        stat_points.stats().max_mana(level).saturating_add(bonus_mp),
        stat_points.stats().strength(),
        stat_points.stats().intelligence(),
    )
}

/// Automatically pushes updated `0x303D` combat stats whenever a player changes equipment,
/// masteries, or active buffs/debuffs.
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
) {
    for (entity, player, level, stat_points, inventory, masteries, status) in query.iter() {
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let msg = build_character_stats_message(
            level.current_level(),
            stat_points,
            Some(inventory),
            Some(masteries),
            Some(status),
        );
        collector.send_update(Update::self_update(entity, msg));
    }
}
