use crate::comp::drop::{Drop, DropBundle};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{Despawn, EntityReference, GameEntity};
use crate::ext::{EntityIdPool, Navmesh};
use bevy::prelude::*;

use rand::RngExt;
use silkroad_data::DataEntry;
use silkroad_game_base::{GlobalLocation, GlobalPosition, Heading, Item, Vector2Ext};
use silkroad_protocol::inventory::GroundItemUnlocked;

// Remember the source even after ownership protection expires.
#[derive(Component)]
pub(crate) struct MonsterGold;

/// Keep the public name even if the owner leaves sight or reconnects.
/// This is a label only. Quest ownership still uses the character ID.
#[derive(Component)]
pub(crate) struct QuestOwnerName(pub String);

/// A drop that belonged to somebody at first and is free for everybody now.
/// Announcements still have to know that no player laid it down.
#[derive(Component)]
pub(crate) struct Released;

/// The client's guide says that the priority of the owner disappears as time
/// passes. No file names the time. SRO Codex gives 30 seconds.
const PROTECTED_SECS: f32 = 30.0;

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
    mut drops: Query<(Entity, &mut Despawn, Option<&mut Drop>, Option<&GameEntity>)>,
    viewers: Query<(&Client, &Visibility)>,
) {
    for (entity, mut despawn, drop, object) in drops.iter_mut() {
        despawn.0.tick(time.delta());
        if despawn.0.is_finished() {
            cmd.entity(entity).despawn();
        } else if despawn.0.elapsed_secs() >= PROTECTED_SECS {
            if let Some(mut drop) = drop {
                if (drop.owner.is_some() || drop.shared_party.is_some())
                    && !drop.claimed
                    && drop.quest_id.is_none()
                {
                    cmd.entity(entity).insert(Released);
                    drop.owner = None;
                    drop.owner_character = None;
                    drop.shared_party = None;
                    // Their clients still show the owner from the spawn.
                    if let Some(object) = object {
                        let seen = EntityReference(entity, *object);
                        for (client, _) in viewers.iter().filter(|(_, view)| view.entities_in_radius.contains(&seen)) {
                            client.send(GroundItemUnlocked { unique_id: object.unique_id });
                        }
                    }
                }
            }
        }
    }
}

pub(crate) fn create_drops(
    mut reader: MessageReader<SpawnDrop>,
    navmesh: Res<Navmesh>,
    mut id_gen: ResMut<EntityIdPool>,
    players: Query<(&Player, super::jobs::Dress)>,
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

        let owner = spawn.owner.and_then(|owner| players.get(owner.0).ok());
        let mut dropped = cmd.spawn(DropBundle {
            drop: Drop {
                owner: spawn.owner,
                owner_character: owner.as_ref().map(|(player, _)| player.character.id),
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
        if let (Some(_), Some((player, dress))) = (spawn.quest_id, owner) {
            dropped.insert(QuestOwnerName(dress.public_name(&player.character.name)));
        }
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

    let mut reference = crate::game::loot::fake_gold_item(40197);
    reference.common.type_id = silkroad_definitions::TypeId(3, 3, 9, 0);
    reference.can_store = false;
    let claw = Item {
        reference: Box::leak(Box::new(reference)),
        type_data: silkroad_game_base::ItemTypeData::Consumable { amount: 1 },
        ..item
    };
    for owner in [Some(killer), None] {
        let at = Position::new(GlobalPosition(cgmath::Vector3::new(10_000., 0., 10_000.)), Heading(0.));
        app.world_mut().write_message(SpawnDrop { quest_id: Some(1247), ..SpawnDrop::new(claw, &at, owner) });
    }
    app.update();
    app.world_mut().despawn(killer.0);
    let (drop, name) = app.world_mut().query::<(&Drop, &QuestOwnerName)>().single(app.world()).unwrap();
    assert_eq!(drop.owner_character, Some(70));
    assert_eq!(name.0, "killer");
    assert!(drop.trader.is_none());
}

#[test]
fn loot_becomes_public_after_protection_except_for_quests() {
    let mut app = App::new();
    app.init_resource::<Time>().add_systems(Update, tick_drop);
    let owner = EntityReference(
        app.world_mut().spawn_empty().id(),
        GameEntity {
            unique_id: 10,
            ref_id: 0,
        },
    );
    // A player who sees the items, and one who is somewhere else.
    let [near, far] = [1, 2].map(|id| crate::chat::fixture::join(&mut app, id, "viewer"));
    let mut view = Visibility::with_radius(500.);
    app.world_mut().entity_mut(far.0).insert(Visibility::with_radius(500.));
    for (unique_id, code, quest_id) in
        [(21, "ITEM_ETC_SD_TOKEN_03", None), (22, "ITEM_ETC_OTHER", None), (23, "ITEM_ETC_OTHER", Some(4))]
    {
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
        let object = GameEntity { unique_id, ref_id: 1 };
        let dropped = app.world_mut().spawn((
            object,
            Drop {
                item,
                owner: Some(owner),
                owner_character: Some(70),
                shared_party: Some(2),
                quest_id,
                trader: None,
                claimed: false,
            },
            Despawn::despawn_after_seconds(90),
        )).id();
        view.entities_in_radius.insert(EntityReference(dropped, object));
    }
    app.world_mut().entity_mut(near.0).insert(view);
    let mut told = vec![];
    for seconds in [29, 1, 1] {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(seconds));
        app.update();
        for (drop, released) in app.world_mut().query::<(&Drop, Has<Released>)>().iter(app.world()) {
            let protected = seconds == 29 || drop.quest_id.is_some();
            assert_eq!(released, !protected);
            assert_eq!(drop.owner.is_some(), protected);
            assert_eq!(drop.owner_character.is_some(), protected);
            assert_eq!(drop.shared_party.is_some(), protected);
        }
        let mut unlocked = crate::chat::fixture::received::<GroundItemUnlocked>(&near.1);
        unlocked.sort_by_key(|message| message.unique_id);
        told.push(unlocked.iter().map(|message| message.unique_id).collect::<Vec<_>>());
        assert!(crate::chat::fixture::received::<GroundItemUnlocked>(&far.1).is_empty());
    }
    assert_eq!(told, [vec![], vec![21, 22], vec![]]);
}
