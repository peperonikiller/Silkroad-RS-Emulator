//! What the clients nearby receive when an outfit goes on or off. The official
//! client reads 3038 and 3039 without checking that it knows the character
//! (00A0C8AC), so nothing may name one between its despawn and its new spawn.
use super::tests::{career, outfit};
use super::*;
use crate::agent::component::Agent;
use crate::chat::{guild::Directory, guild_extras::Plates};
use crate::comp::net::Client;
use crate::comp::GameEntity;
use crate::game::companions::tests::{item, main_bag, place};
use crate::game::player_activity::{update_player_activity, PlayerActivity};
use crate::game::visibility::{player_visibility_update, visibility_update};
use crate::sync::{synchronize_updates, LastSynchronizedEquipment, SynchronizationCollector};
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::Item;
use silkroad_protocol::spawn::{
    EntityTypeSpawnData, GroupEntitySpawnData, GroupEntitySpawnEnd, GroupEntitySpawnStart, GroupSpawnDataContent,
};
use silkroad_protocol::world::{CharacterEquipmentRemove, CharacterEquipmentUpdate};
use skrillax_packet::Packet;
use skrillax_server::{Connection, DetachedPeer};

const ACTOR: u32 = 5001;
const OUTFIT_ITEM: u32 = 63;
const SWORD: u32 = 70;

#[derive(Debug, PartialEq)]
enum Seen {
    Appears { name: String, items: Vec<u32> },
    Disappears,
    PutsOn(u8, u32),
    TakesOff(u8, u32),
}

fn appears(name: &str, items: &[u32]) -> Seen {
    Seen::Appears { name: name.into(), items: items.to_vec() }
}

/// Everything about the actor, in the order of the connection.
fn seen(peer: &DetachedPeer) -> Vec<Seen> {
    let mut all = Vec::new();
    while let Some(packet) = peer.sent() {
        match packet.opcode() {
            GroupEntitySpawnStart::ID | GroupEntitySpawnEnd::ID => {},
            GroupEntitySpawnData::ID => {
                for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
                    match entry {
                        GroupSpawnDataContent::Spawn {
                            data: EntityTypeSpawnData::Character { unique_id: ACTOR, name, equipment, .. },
                        } => {
                            // The bag lists its slots in no particular order.
                            let mut items: Vec<_> = equipment.iter().map(|item| item.item_id).collect();
                            items.sort_unstable();
                            all.push(Seen::Appears { name, items });
                        },
                        GroupSpawnDataContent::Despawn { id: ACTOR } => all.push(Seen::Disappears),
                        _ => {},
                    }
                }
            },
            CharacterEquipmentUpdate::ID => {
                let packet = packet.into_packet::<CharacterEquipmentUpdate>().unwrap();
                assert_eq!(packet.entity, ACTOR);
                all.push(Seen::PutsOn(packet.slot, packet.item_id));
            },
            CharacterEquipmentRemove::ID => {
                let packet = packet.into_packet::<CharacterEquipmentRemove>().unwrap();
                assert_eq!(packet.entity, ACTOR);
                all.push(Seen::TakesOff(packet.slot, packet.item_id));
            },
            other => panic!("unexpected packet {other:04x}"),
        }
    }
    all
}

/// The systems of the server in their order.
fn town() -> App {
    let mut app = App::new();
    app.init_resource::<GameConfig>()
        .init_resource::<PlayerActivity>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<Plates>()
        .init_resource::<Directory>()
        .init_resource::<Parties>()
        .add_systems(Update, (update_player_activity, visibility_update).chain())
        .add_systems(
            PostUpdate,
            (show_changed_dress, player_visibility_update, crate::sync::collect_equipment_changes, synchronize_updates)
                .chain(),
        );
    app
}

fn join(app: &mut App, uid: u32, x: f32, items: &[(u8, Item)]) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let bag = main_bag(items);
    let known = LastSynchronizedEquipment::from_inventory(&bag);
    let player = (
        (Client(connection), Player::for_test("Real"), GameEntity { ref_id: 1907, unique_id: uid }, place(x)),
        (Agent::default(), Visibility::with_radius(500.0), career(Some("Al")), bag, known),
    );
    (app.world_mut().spawn(player).id(), peer)
}

fn wear(app: &mut App, actor: Entity, items: &[(u8, Item)]) {
    *app.world_mut().get_mut::<PlayerInventory>(actor).unwrap() = main_bag(items);
}

fn sword() -> (u8, Item) {
    (6, item(SWORD, TypeId(3, 1, 6, 2), 1))
}

/// One change of clothes, as somebody nearby and the player's own client see it.
fn change(before: &[(u8, Item)], after: &[(u8, Item)]) -> [Vec<Seen>; 4] {
    let mut app = town();
    let (actor, own) = join(&mut app, ACTOR, 1000.0, before);
    let (_near, near) = join(&mut app, 5002, 1010.0, &[]);
    app.update();
    // An outfit worn at login makes the character come back once. Let that settle.
    app.update();
    seen(&near);
    wear(&mut app, actor, after);
    app.update();
    let first = seen(&near);
    app.update();
    let second = seen(&near);
    app.update();
    [first, second, seen(&near), seen(&own)]
}

#[test]
fn putting_the_outfit_on_names_nobody_between_despawn_and_spawn() {
    let [first, second, later, own] = change(&[sword()], &[sword(), (8, outfit(3))]);
    assert_eq!(first, [Seen::Disappears]);
    assert_eq!(second, [appears("*Al", &[OUTFIT_ITEM, SWORD])]);
    assert_eq!(later, []);
    assert_eq!(own, [Seen::PutsOn(8, OUTFIT_ITEM)], "the player's own client keeps its character");
}

#[test]
fn taking_the_outfit_off_names_nobody_between_despawn_and_spawn() {
    let [first, second, later, own] = change(&[sword(), (8, outfit(3))], &[sword()]);
    assert_eq!(first, [Seen::Disappears]);
    assert_eq!(second, [appears("Real", &[SWORD])]);
    assert_eq!(later, []);
    assert_eq!(own, [Seen::TakesOff(8, OUTFIT_ITEM)], "the player's own client keeps its character");
}

#[test]
fn a_watcher_who_arrives_with_the_change_gets_one_spawn_and_nothing_before_it() {
    let mut app = town();
    let (actor, _own) = join(&mut app, ACTOR, 1000.0, &[]);
    app.update();
    let (_late, late) = join(&mut app, 5002, 1010.0, &[]);
    wear(&mut app, actor, &[(8, outfit(3))]);
    app.update();
    assert_eq!(seen(&late), []);
    app.update();
    assert_eq!(seen(&late), [appears("*Al", &[OUTFIT_ITEM])]);
}

#[test]
fn whoever_arrives_later_reads_the_berserk_level() {
    let mut app = town();
    let (actor, _own) = join(&mut app, ACTOR, 1000.0, &[]);
    app.world_mut().entity_mut(actor).insert(crate::game::hwan::BerserkLevel(3));
    app.update();
    let (_late, late) = join(&mut app, 5002, 1010.0, &[]);
    app.update();
    let mut levels = Vec::new();
    while let Some(packet) = late.sent() {
        if packet.opcode() != GroupEntitySpawnData::ID {
            continue;
        }
        for entry in packet.into_packet::<GroupEntitySpawnData>().unwrap().content {
            if let GroupSpawnDataContent::Spawn {
                data: EntityTypeSpawnData::Character { unique_id: ACTOR, berserk_level, .. },
            } = entry
            {
                levels.push(berserk_level);
            }
        }
    }
    assert_eq!(levels, [3]);
}

/// A second player who comes near, or meets the first one after a teleport.
#[test]
fn whoever_arrives_later_reads_the_berserk_mode() {
    use silkroad_protocol::world::BodyState;
    let mut app = town();
    let (actor, _own) = join(&mut app, ACTOR, 1000.0, &[]);
    let mut status = crate::comp::status::ActiveStatusEffects::default();
    status.frenzy_until = Some(std::time::Duration::from_secs(60));
    app.world_mut().entity_mut(actor).insert(status);
    app.update();
    let (_late, late) = join(&mut app, 5002, 1010.0, &[]);
    app.update();
    let bodies: Vec<_> = crate::chat::fixture::received::<GroupEntitySpawnData>(&late).into_iter()
        .flat_map(|group| group.content)
        .filter_map(|entry| match entry {
            GroupSpawnDataContent::Spawn {
                data: EntityTypeSpawnData::Character { unique_id: ACTOR, entity_state, .. },
            } => Some(entity_state.body_state),
            _ => None,
        })
        .collect();
    assert_eq!(bodies, [BodyState::Berserk { enhanced: false }]);
}

#[test]
fn an_ordinary_change_still_reaches_the_watchers_but_not_of_a_hidden_player() {
    let mut app = town();
    let (actor, _own) = join(&mut app, ACTOR, 1000.0, &[sword()]);
    let (_near, near) = join(&mut app, 5002, 1010.0, &[]);
    app.update();
    seen(&near);
    wear(&mut app, actor, &[]);
    app.update();
    assert_eq!(seen(&near), [Seen::TakesOff(6, SWORD)]);
    // A game master who is hidden still sees everybody else.
    app.world_mut().entity_mut(actor).insert(crate::comp::visibility::Invisible::from_command());
    app.update();
    assert_eq!(seen(&near), [Seen::Disappears]);
    wear(&mut app, actor, &[sword()]);
    app.update();
    assert_eq!(seen(&near), []);
}
