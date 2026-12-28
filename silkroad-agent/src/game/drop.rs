use crate::comp::drop::{Drop, DropBundle};
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::{Despawn, EntityReference, GameEntity};
use crate::ext::{EntityIdPool, Navmesh};
use bevy::prelude::*;

use rand::RngExt;
use silkroad_data::DataEntry;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, Item, Vector2Ext};

// Remember the source even after ownership protection expires.
#[derive(Component)]
pub(crate) struct MonsterGold;

#[derive(Message)]
pub(crate) struct SpawnDrop {
    pub item: Item,
    /// The item falls next to it, in the same copy of the map.
    pub origin: Position,
    pub fallback_y: f32,
    pub owner: Option<EntityReference>,
    pub shared_party: Option<u32>,
    pub quest_id: Option<u32>,
    pub trader: Option<String>,
}

impl SpawnDrop {
    pub(crate) fn new(item: Item, origin: &Position, owner: Option<EntityReference>) -> Self {
        Self { item, origin: *origin, fallback_y: 0.0, owner, shared_party: None, quest_id: None, trader: None }
    }
}

pub(crate) fn tick_drop(
    mut cmd: Commands,
    time: Res<Time>,
    mut drops: Query<(Entity, &mut Despawn, Option<&mut Drop>)>,
) {
    for (entity, mut despawn, drop) in drops.iter_mut() {
        despawn.0.tick(time.delta());
        if despawn.0.is_finished() {
            cmd.entity(entity).despawn();
        } else if despawn.0.elapsed_secs() >= 30.0 {
            if let Some(mut drop) = drop {
                if (drop.owner.is_some() || drop.shared_party.is_some())
                    && !drop.claimed
                    && drop.quest_id.is_none()
                    && matches!(
                        drop.item.reference.common.id.as_str(),
                        "ITEM_ETC_SD_TOKEN_03" | "ITEM_ETC_SD_TOKEN_04"
                    )
                {
                    drop.owner = None;
                    drop.owner_character = None;
                    drop.shared_party = None;
                }
            }
        }
    }
}

pub(crate) fn create_drops(
    mut reader: MessageReader<SpawnDrop>,
    navmesh: Res<Navmesh>,
    mut id_gen: ResMut<EntityIdPool>,
    players: Query<&Player>,
    mut cmd: Commands,
) {
    for spawn in reader.read() {
        // Shared backstop for monster, event, quest and GM ground spawns.
        // Non-storable quest objectives and caravan cargo have dedicated
        // pickup rules. Neither can be transferred through account storage.
        let objective = !spawn.item.reference.can_store
            && (spawn.quest_id.is_some() && super::quest::is_quest_item(&spawn.item)
                || super::events::is_carnival_rubber(&spawn.item)
                || super::companions::is_trade_goods(spawn.item.reference));
        if !objective && !super::events::seasonal::collectible(&spawn.item) && !spawn.item.reference.allows_ground_loot() {
            continue;
        }
        let pos = random_position_around(&navmesh, spawn.origin.position(), spawn.fallback_y, 2.0);
        let drop_id = id_gen.request_id().expect("Should be able to generate an id");
        let rotation = rand::rng().random_range(0..360) as f32;

        let mut dropped = cmd.spawn(DropBundle {
            drop: Drop {
                owner: spawn.owner,
                owner_character: spawn.owner.and_then(|owner| players.get(owner.0).ok()).map(|p| p.character.id),
                shared_party: spawn.shared_party,
                item: spawn.item,
                quest_id: spawn.quest_id,
                trader: spawn.trader.clone(),
                claimed: false,
            },
            position: spawn.origin.beside(pos, Heading(rotation)),
            game_entity: GameEntity {
                unique_id: drop_id,
                ref_id: spawn.item.reference.ref_id(),
            },
            despawn: spawn.item.reference.common.despawn_time.into(),
        });
        if spawn.owner.is_some() && matches!(spawn.item.type_data, silkroad_game_base::ItemTypeData::Gold { .. }) {
            dropped.insert(MonsterGold);
        }
    }
}

fn random_position_around(navmesh: &Navmesh, origin: GlobalPosition, fallback_y: f32, radius: f32) -> GlobalPosition {
    let drop_position = origin.to_location().random_in_radius(radius);
    let height = match navmesh.footing(origin, GlobalLocation(drop_position)) {
        // It lies on the floor of the fight. Next to a wall it stays where it fell.
        Some(floor) if origin.region().is_dungeon() => floor,
        None if origin.region().is_dungeon() => return origin,
        Some(terrain_y) if fallback_y != 0.0 && (fallback_y - terrain_y) > 5.0 && (fallback_y - terrain_y) < 500.0 => {
            fallback_y
        },
        Some(terrain_y) => terrain_y,
        None => fallback_y,
    };
    let drop_position = drop_position.with_height(height);
    GlobalPosition(drop_position)
}

#[test]
fn a_drop_remembers_the_character_who_owns_it() {
    let mut app = App::new();
    app.init_resource::<EntityIdPool>()
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<SpawnDrop>()
        .add_systems(Update, create_drops);
    let mut player = Player::for_test("killer");
    player.character.id = 70;
    let killer = EntityReference(app.world_mut().spawn(player).id(), GameEntity { unique_id: 7, ref_id: 0 });
    let item = Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference: Box::leak(Box::new(crate::game::loot::fake_gold_item(1))),
        variance: None,
        type_data: silkroad_game_base::ItemTypeData::Gold { amount: 1 },
    };
    app.world_mut()
        .write_message(SpawnDrop::new(item, &Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)), Heading(0.)), Some(killer)));
    app.update();
    let drop = app.world_mut().query::<&Drop>().single(app.world()).unwrap();
    assert!(drop.owner == Some(killer) && drop.owner_character == Some(70));
}

#[test]
fn temple_coins_become_public_after_protection_without_releasing_other_drops() {
    let mut app = App::new();
    app.init_resource::<Time>().add_systems(Update, tick_drop);
    let owner = EntityReference(
        app.world_mut().spawn_empty().id(),
        GameEntity {
            unique_id: 10,
            ref_id: 0,
        },
    );
    for code in ["ITEM_ETC_SD_TOKEN_03", "ITEM_ETC_SD_TOKEN_04", "ITEM_ETC_OTHER"] {
        let mut reference = crate::game::loot::fake_gold_item(1);
        reference.common.id = code.into();
        let item = Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: Box::leak(Box::new(reference)),
            variance: None,
            type_data: silkroad_game_base::ItemTypeData::Consumable { amount: 1 },
        };
        app.world_mut().spawn((
            Drop {
                item,
                owner: Some(owner),
                owner_character: Some(70),
                shared_party: Some(2),
                quest_id: None,
                trader: None,
                claimed: false,
            },
            Despawn::despawn_after_seconds(90),
        ));
    }
    for seconds in [29, 1] {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(seconds));
        app.update();
        for drop in app.world_mut().query::<&Drop>().iter(app.world()) {
            let protected = seconds == 29 || drop.item.reference.common.id == "ITEM_ETC_OTHER";
            assert_eq!(drop.owner.is_some(), protected);
            assert_eq!(drop.owner_character.is_some(), protected);
            assert_eq!(drop.shared_party.is_some(), protected);
        }
    }
}
