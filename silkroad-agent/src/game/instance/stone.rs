//! The Guardian Stone in the middle of a battlefield. The monsters go for it, and the battle is
//! lost when it falls.
use super::Instances;
use crate::agent::component::{Agent, MovementState};
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health};
use bevy::prelude::*;
use std::collections::HashMap;

/// REF_STRUCT_GUARD_MONSTER_AGGRO of all eight worlds. A player has to be hated more than this.
const AGGRO: u64 = 100_000;
/// Local choice: the whole field, so that nothing walks home on its way.
const FIELD: f32 = 2_000.;

#[derive(Component)]
pub(crate) struct GuardianStone;

/// A monster that goes for the stone when no player keeps it busy.
#[derive(Component)]
pub(crate) struct Besieger {
    pub(crate) stone: Entity,
}

#[derive(Bundle)]
pub(super) struct StoneBundle {
    stone: GuardianStone,
    entity: GameEntity,
    health: Health,
    position: Position,
    visibility: Visibility,
    agent: Agent,
    queue: AgentStateQueue,
    movement: MovementState,
    damage: DamageReceiver,
    status: ActiveStatusEffects,
}

impl StoneBundle {
    pub(super) fn new(unique_id: u32, ref_id: u32, health: u32, position: Position) -> Self {
        Self {
            stone: GuardianStone,
            entity: GameEntity { unique_id, ref_id },
            health: Health::new(health),
            position,
            visibility: Visibility::with_radius(500.),
            agent: Agent::default(),
            queue: AgentStateQueue::default(),
            movement: MovementState::default_monster(),
            damage: DamageReceiver::default(),
            status: ActiveStatusEffects::default(),
        }
    }
}

/// Sends every new monster of a battlefield to its stone.
pub(super) fn besiege(
    mut monsters: Query<(Entity, &Position, &mut RandomStroll, &mut DamageReceiver), Added<Monster>>,
    stones: Query<(Entity, &GameEntity, &Position), With<GuardianStone>>,
    instances: Res<Instances>,
    mut commands: Commands,
) {
    if instances.copies.is_empty() || monsters.is_empty() {
        return;
    }
    let stones: HashMap<u32, _> = stones.iter().map(|stone| (stone.2.copy_number(), stone)).collect();
    for (monster, place, mut stroll, mut hated) in &mut monsters {
        let Some((stone, object, at)) = stones.get(&place.copy_number()) else { continue };
        hated.provoke(object.unique_id, AGGRO);
        stroll.center = at.location();
        stroll.leash = FIELD;
        commands.entity(monster).try_insert(Besieger { stone: *stone });
    }
}
