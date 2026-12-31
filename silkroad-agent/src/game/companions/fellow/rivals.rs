//! The players whom a fellow pet may strike: exactly those whom its master may attack now, by
//! `game/free_pvp.rs`. They are read before the fight, which borrows all players for writing.
use super::battle::Side;
use super::super::world::Companions;
use super::Kind;
use crate::agent::state::Dead;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::player::{Player, StatPoints};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::game::combat_stats::compute_player_combat_stats;
use crate::game::free_pvp::Fighters;
use crate::game::recovery::Recovery;
use bevy::prelude::*;
use std::collections::HashMap;

pub(super) struct Rival {
    pub(super) object: GameEntity,
    pub(super) place: Position,
    pub(super) health: (u32, u32),
    /// Area skills spare the party of the master.
    pub(super) splash: bool,
    pub(super) side: Side,
}

/// For each master with a fellow pet.
#[derive(Resource, Default)]
pub(super) struct Rivals(HashMap<Entity, HashMap<Entity, Rival>>);

impl Rivals {
    pub(super) fn get(&self, master: Entity, target: Entity) -> Option<&Rival> {
        self.0.get(&master)?.get(&target)
    }

    pub(super) fn of(&self, master: Entity) -> impl Iterator<Item = (EntityReference, &Rival)> {
        self.0.get(&master).into_iter().flatten().map(|(&target, rival)| (EntityReference(target, rival.object), rival))
    }
}

type Defender = (
    &'static GameEntity,
    &'static Position,
    &'static Health,
    &'static Leveled,
    Option<&'static StatPoints>,
    Option<&'static PlayerInventory>,
    Option<&'static MasteryKnowledge>,
    Option<&'static ActiveStatusEffects>,
);

pub(super) fn survey(
    mut companions: ResMut<Companions>,
    masters: Query<&Visibility, (With<Player>, Without<Recovery>)>,
    players: Query<Defender, (With<Player>, Without<Dead>, Without<Recovery>, Without<crate::game::arrival::Untouchable>)>,
    fighters: Fighters,
    mut rivals: ResMut<Rivals>,
) {
    rivals.0.clear();
    for (&(master, _), _) in companions.of_kind(Kind::Fellow) {
        let Ok(view) = masters.get(master) else { continue };
        let mut found = HashMap::new();
        for near in &view.entities_in_radius {
            let Ok((object, place, health, level, stats, bag, masteries, status)) = players.get(near.0) else { continue };
            if *object != near.1 || health.is_dead() || !fighters.duel_allowed(master, near.0) || !fighters.sees(master, near.0) {
                continue;
            }
            let level = level.current_level();
            let values = stats.map(|stats| compute_player_combat_stats(level, stats, bag, masteries, status));
            found.insert(near.0, Rival {
                object: *object,
                place: *place,
                health: (health.current_health, health.max_health),
                splash: fighters.splash_allowed(master, near.0),
                side: Side::of_player(level, values, status),
            });
        }
        if !found.is_empty() {
            rivals.0.insert(master, found);
        }
    }
}
