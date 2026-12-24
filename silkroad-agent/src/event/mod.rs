use crate::comp::monster::SpawnedBy;
use crate::comp::{EntityReference, GameEntity};
use bevy::prelude::*;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::GlobalLocation;

#[derive(Message)]
pub(crate) struct ClientConnectedEvent(pub Entity);

#[derive(Message)]
pub(crate) struct ClientDisconnectedEvent(pub Entity);

#[derive(Message)]
pub(crate) struct PlayerLevelUp(pub Entity, pub u8);

#[derive(Message)]
pub(crate) struct UniqueKilledEvent {
    pub player: String,
    pub unique: GameEntity,
}

pub(crate) struct SkillDefinition {
    pub secondary_effect: bool,
    pub skill: &'static RefSkillData,
    pub instance: u32,
    pub prepared: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct DamageHitInstance {
    pub amount: u32,
    pub is_crit: bool,
    pub is_blocked: bool,
    pub is_knockdown: bool,
    pub is_knockback: bool,
}

#[derive(Message)]
pub(crate) struct DamageReceiveEvent {
    pub primary: EntityReference,
    pub source: EntityReference,
    pub target: EntityReference,
    pub attack: SkillDefinition,
    pub hits: Vec<DamageHitInstance>,
    pub threat_pct: u64,
    /// World ID of the pet that strikes for `source`. It is shown as the attacker.
    pub pet: Option<u32>,
}

#[derive(Message)]
pub(crate) struct EntityDeath {
    pub died: EntityReference,
    pub killer: Option<EntityReference>,
}

#[derive(Message)]
pub(crate) struct SpawnMonster {
    pub ref_id: u32,
    pub location: GlobalLocation,
    pub spawner: Option<SpawnedBy>,
    pub rarity: Option<silkroad_definitions::rarity::EntityRarity>,
}
