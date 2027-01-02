//! Monster Summon Scrolls: one strong monster for each member of the party, for
//! five minutes. See docs/systems/monster-summon-scrolls.md.
use super::{
    disguise,
    fortress::war::Wars,
    inventory::{handle_item_use_input, INVALID_ITEM},
    party::Parties,
    recovery::Recovery,
};
use crate::comp::{
    exp::Leveled, inventory::PlayerInventory, monster::SpawnedBy, net::Client, player::Player, pos::Position,
    spawner::Spawner, status::ActiveStatusEffects, Health,
};
use crate::config::GameConfig;
use crate::event::SpawnMonster;
use crate::ext::Navmesh;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use cgmath::Vector2;
use rand::{seq::IndexedRandom, RngExt};
use silkroad_data::DataEntry;
use silkroad_definitions::{
    rarity::EntityRarityType,
    type_id::{ObjectEntity, ObjectMonster, ObjectNonPlayer, ObjectType},
    TypeId,
};
use silkroad_game_base::{GlobalLocation, Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use std::time::Duration;

const SCROLL: TypeId = TypeId(3, 3, 15, 2);
const BUSY: u16 = 0x181E;
const LEVEL_TOO_LOW: u16 = 0x1810;
const NOT_NOW: u16 = 0x187A;
const NOT_IN_A_WAR: u16 = 0x18EE;
/// "they will disappear after 5 minutes" (text of the scrolls)
pub(super) const STAYS: Duration = Duration::from_secs(300);
/// Local choice: how far from the player they appear, in tenths of a metre.
const DISTANCE: std::ops::Range<f32> = 40. ..90.;
/// More than this up or down is another level of the ground.
const STEP: f32 = 40.;

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item)> {
    let slot = bag.slot_from_raw(raw & 0x7F).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    (item.reference.common.type_id == SCROLL).then_some((slot, item))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

/// Of these monsters, by level and ID, the ones of the highest level that is not above the player.
/// For a player below all of them the weakest.
fn fitting(monsters: impl Iterator<Item = (u8, u32)> + Clone, level: u8) -> Vec<u32> {
    let best = monsters.clone().map(|one| one.0).filter(|&other| other <= level).max();
    let Some(best) = best.or_else(|| monsters.clone().map(|one| one.0).min()) else { return Vec::new() };
    let mut found: Vec<_> = monsters.filter(|one| one.0 == best).map(|one| one.1).collect();
    found.sort_unstable();
    found.dedup();
    found
}

/// An ordinary monster that stands in the open world.
fn candidate((spawner, place): (&Spawner, &Position)) -> Option<(u8, u32)> {
    let monster = spawner.reference;
    let ordinary = monster.rarity == EntityRarityType::Normal
        && matches!(
            ObjectType::from_type_id(&monster.common.type_id),
            Some(ObjectType::Entity(ObjectEntity::NonPlayer(ObjectNonPlayer::Monster(ObjectMonster::General))))
        );
    (ordinary && place.copy_number() == 0 && !place.location().region().is_dungeon())
        .then(|| (monster.level, monster.ref_id()))
}

/// A free spot beside the player, or the spot of the player.
fn spot(mesh: &Navmesh, settings: &GameConfig, center: &Position) -> GlobalLocation {
    let mut rng = rand::rng();
    (0..12)
        .find_map(|_| {
            let (angle, distance) = (rng.random_range(0.0..std::f32::consts::TAU), rng.random_range(DISTANCE));
            let place = GlobalLocation(center.location().0 + Vector2::new(angle.cos(), angle.sin()) * distance);
            let open = !settings.disabled_regions.contains(&place.region().id())
                && !crate::world::monster_data::is_town(place.region());
            let height = open.then(|| mesh.footing(center.position(), place)).flatten()?;
            ((height - center.position().0.y).abs() <= STEP).then_some(place)
        })
        .unwrap_or_else(|| center.location())
}

type User = (
    &'static Client,
    &'static Player,
    &'static mut PlayerInventory,
    &'static Health,
    &'static Position,
    &'static ActiveStatusEffects,
    &'static Leveled,
);

fn call(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut users: Query<User, Without<Recovery>>,
    nests: Query<(&Spawner, &Position)>,
    parties: Res<Parties>,
    wars: Option<Res<Wars>>,
    settings: Res<GameConfig>,
    mesh: Res<Navmesh>,
    mut spawns: MessageWriter<SpawnMonster>,
) {
    for event in requests.read() {
        let Ok((client, player, mut bag, health, position, status, level)) = users.get_mut(event.player) else { continue };
        let Some((slot, item)) = scroll_at(&bag, event.input.slot) else { continue };
        let region = position.location().region();
        let refused = if !event.input.is_for(SCROLL) {
            Some(INVALID_ITEM)
        } else if health.is_dead()
            || player.character.state != SpawningState::Finished
            || bag.busy()
            || status.is_action_blocked()
        {
            Some(BUSY)
        } else if item.reference.required_level.is_some_and(|least| level.current_level() < least.get()) {
            Some(LEVEL_TOO_LOW)
        } else if disguise::is_monster(status) {
            Some(disguise::ITEM_REFUSED)
        } else if wars.as_ref().is_some_and(|wars| wars.rages_at(position)) {
            Some(NOT_IN_A_WAR)
        } else if super::flowers::forbidden(region)
            || position.copy_number() != 0
            || settings.disabled_regions.contains(&region.id())
        {
            Some(NOT_NOW)
        } else {
            None
        };
        let kinds = fitting(nests.iter().filter_map(candidate), level.current_level());
        let refused = refused.or_else(|| kinds.is_empty().then_some(NOT_NOW));
        let refused = refused.or_else(|| bag.take_from_slot(slot, 1).is_err().then_some(INVALID_ITEM));
        if let Some(error_code) = refused {
            client.send(ItemUseResponse::Failure { error_code });
            continue;
        }
        client.send(ItemUseResponse::Success {
            slot: event.input.slot & 0x7F,
            remaining_amount: bag.get_item_at(slot).map_or(0, |left| left.stack_size()),
            type_id: event.input.type_id,
        });
        let amount = parties.members(event.player).map_or(1, |members| members.len().max(1));
        let mut rng = rand::rng();
        for _ in 0..amount {
            let Some(&ref_id) = kinds.choose(&mut rng) else { break };
            spawns.write(SpawnMonster {
                ref_id,
                location: spot(&mesh, &settings, position),
                beside: Some(*position),
                spawner: Some(SpawnedBy::Scroll),
                rarity: Some(EntityRarityType::Giant.into()),
            });
        }
        tracing::info!(
            character = player.character.id, item = item.reference.ref_id(), amount, "Called monsters with a scroll"
        );
    }
}

pub(super) fn install(app: &mut App) {
    app.add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<SpawnMonster>()
        .add_systems(Update, call.after(handle_item_use_input));
}

#[cfg(test)]
#[path = "summon_scroll_tests.rs"]
mod tests;
