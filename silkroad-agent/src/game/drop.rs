use crate::comp::drop::{Drop, DropBundle};
use crate::comp::pos::Position;
use crate::comp::{Despawn, EntityReference, GameEntity};
use crate::ext::{EntityIdPool, Navmesh};
use bevy::prelude::*;

use rand::RngExt;
use silkroad_data::DataEntry;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, Item, Vector2Ext};

#[derive(Message)]
pub(crate) struct SpawnDrop {
    pub item: Item,
    pub relative_position: GlobalLocation,
    pub fallback_y: f32,
    pub owner: Option<EntityReference>,
    pub shared_party: Option<u32>,
    pub quest_id: Option<u32>,
}

impl SpawnDrop {
    pub(crate) fn new(item: Item, relative_position: GlobalLocation, owner: Option<EntityReference>) -> Self {
        Self { item, relative_position, fallback_y: 0.0, owner, shared_party: None, quest_id: None }
    }
}

pub(crate) fn tick_drop(mut cmd: Commands, time: Res<Time>, mut drops: Query<(Entity, &mut Despawn)>) {
    for (entity, mut despawn) in drops.iter_mut() {
        despawn.0.tick(time.delta());
        if despawn.0.is_finished() {
            cmd.entity(entity).despawn();
        }
    }
}

pub(crate) fn create_drops(
    mut reader: MessageReader<SpawnDrop>,
    navmesh: Res<Navmesh>,
    mut id_gen: ResMut<EntityIdPool>,
    mut cmd: Commands,
) {
    for spawn in reader.read() {
        let pos = random_position_around(&navmesh, spawn.relative_position, spawn.fallback_y, 2.0);
        let drop_id = id_gen.request_id().expect("Should be able to generate an id");
        let rotation = rand::rng().random_range(0..360) as f32;

        cmd.spawn(DropBundle {
            drop: Drop {
                owner: spawn.owner,
                shared_party: spawn.shared_party,
                item: spawn.item,
                quest_id: spawn.quest_id,
                claimed: false,
            },
            position: Position::new(pos, Heading(rotation)),
            game_entity: GameEntity {
                unique_id: drop_id,
                ref_id: spawn.item.reference.ref_id(),
            },
            despawn: spawn.item.reference.common.despawn_time.into(),
        });
    }
}

fn random_position_around(navmesh: &Navmesh, origin: GlobalLocation, fallback_y: f32, radius: f32) -> GlobalPosition {
    let drop_position = origin.random_in_radius(radius);
    let local_drop_pos = GlobalLocation(drop_position).to_local();
    let height = match navmesh.height_for(local_drop_pos) {
        Some(terrain_y) if fallback_y != 0.0 && (fallback_y - terrain_y) > 5.0 && (fallback_y - terrain_y) < 500.0 => {
            fallback_y
        },
        Some(terrain_y) => terrain_y,
        None => fallback_y,
    };
    let drop_position = drop_position.with_height(height);
    GlobalPosition(drop_position)
}
