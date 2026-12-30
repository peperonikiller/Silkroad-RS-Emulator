//! Decide PvE credit once, at death, before loot, quests and broadcasts run.
use super::party::Parties;
use crate::comp::{damage::DamageReceiver, monster::Monster, player::Player, EntityReference, GameEntity};
use crate::world::EntityLookup;
use bevy::{ecs::system::SystemParam, prelude::*};
use std::{cmp::Reverse, collections::HashMap};

#[derive(SystemParam)]
pub(super) struct Credit<'w, 's> {
    players: Query<'w, 's, &'static GameEntity, With<Player>>,
    monsters: Query<'w, 's, (), With<Monster>>,
    lookup: Option<Res<'w, EntityLookup>>,
    parties: Option<Res<'w, Parties>>,
}

impl Credit<'_, '_> {
    pub(super) fn killer(&self, victim: Entity, ledger: &DamageReceiver, last: Option<EntityReference>) -> Option<EntityReference> {
        if !self.monsters.contains(victim) { return last; }
        let Some(lookup) = &self.lookup else { return last };
        winner(ledger, last, self.parties.as_deref(), |uid| {
            let entity = lookup.get_entity_for_id(uid)?;
            let obj = *self.players.get(entity).ok()?;
            (obj.unique_id == uid).then_some(EntityReference(entity, obj))
        }).or(last)
    }
}

pub(super) fn winner(
    ledger: &DamageReceiver, last: Option<EntityReference>, parties: Option<&Parties>,
    mut resolve: impl FnMut(u32) -> Option<EntityReference>,
) -> Option<EntityReference> {
    #[derive(Hash, Eq, PartialEq)]
    enum Group { Solo(u32), Party(u32) }
    let mut groups = HashMap::new();
    for uid in ledger.all_attackers() {
        let amount = ledger.total_damage_of(uid);
        if amount == 0 { continue; }
        let Some(player) = resolve(uid) else { continue };
        // Neither party EXP nor item settings affect kill ownership.
        let group = parties.and_then(|p| p.formed(player.0))
            .map_or(Group::Solo(uid), |(id, ..)| Group::Party(id));
        let rank = (amount, Some(player) == last, Reverse(uid));
        let (total, best, name) = groups.entry(group).or_insert((0u64, rank, player));
        *total = total.saturating_add(amount);
        if rank > *best { *best = rank; *name = player; }
    }
    groups.into_values().max_by_key(|&(total, rank, _)| (total, rank)).map(|(_, _, player)| player)
}

/// Only real roster changes and disconnects invalidate contributions. A player
/// who dies or changes map keeps the same actor and can return to the fight.
pub(super) fn reset(
    mut parties: ResMut<Parties>, ids: Query<&GameEntity>, mut fights: Query<&mut DamageReceiver, With<Monster>>,
) {
    if parties.reset_credit.is_empty() { return; }
    let departed: Vec<_> = parties.reset_credit.drain()
        .filter_map(|entity| ids.get(entity).ok().map(|id| id.unique_id)).collect();
    for mut fight in &mut fights {
        for &uid in &departed {
            fight.bypass_change_detection().forget(uid);
        }
    }
}
