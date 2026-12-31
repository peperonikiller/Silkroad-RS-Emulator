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
    /// The copy of a map where it fell, or 0.
    pub copy: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DamageOrigin {
    Direct,
    /// Nobody swings. The client shows the number alone.
    Effect,
    /// A follow-up damage tick. Only the opening hit starts the combat timers.
    Periodic,
    /// The Bloody Trap on its bearer. The client adds the explosion.
    BloodyTrap,
    /// World ID of the pet that strikes for its owner. It is shown as the attacker.
    Companion(u32),
    /// World ID of a siege vehicle. Its shots hurt structures and nothing else.
    Engine(u32),
}

pub(crate) struct SkillDefinition {
    pub origin: DamageOrigin,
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
    /// Whose copy of the map it appears in. None is the open world.
    pub beside: Option<crate::comp::pos::Position>,
    pub spawner: Option<SpawnedBy>,
    pub rarity: Option<silkroad_definitions::rarity::EntityRarity>,
}
