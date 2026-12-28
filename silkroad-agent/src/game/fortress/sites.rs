//! What people do to structures with an item (704C): the attackers put up camps,
//! the defenders put up barricades and repair.
use super::catalog;
use super::structures::{places, Camp, Kind, Place, Structure, StructureBundle, DEFENDERS};
use super::war::{told_inside, Visitor, Wars};
use super::Fortresses;
use crate::chat::guild::{Directory, Queue};
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{GameEntity, Health};
use crate::config::GameConfig;
use crate::ext::EntityIdPool;
use crate::game::inventory::INVALID_ITEM;
use crate::game::jobs::side_of;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, Update};
use bevy::prelude::*;
use cgmath::MetricSpace;
use silkroad_definitions::TypeId;
use silkroad_game_base::{Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::fortress::{building_site, codes, repaired};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarsUpdate};
use std::collections::HashMap;
use std::time::Duration;

/// ITEM_FORT_MANUAL_*. Their parameters in itemdata.txt, as the client prints
/// them (00C83E06 to 00C843B9): the structure, 1 for inside, 1 for a war, the
/// reuse time, and the roles that may use them.
const MANUAL: TypeId = TypeId(3, 3, 3, 8);
/// ITEM_FORT_REPAIR_KIT_*, with a skill in place of the structure.
const KIT: TypeId = TypeId(3, 3, 1, 10);
/// The reuse group of the kits in column 125.
const KITS: u32 = 0xf2;
const BUSY: u16 = 0x181e;
/// The client offers the places within 195 units of itself (00900303).
const REACH: f32 = 220.;
/// Column 94 of the kits is 150. The rest is for the way of the client.
const KIT_REACH: f32 = 175.;
/// Time for the clients to show how it breaks down. Local choice.
const RUIN: Duration = Duration::from_secs(5);
/// `dura` and `puls` of SKILL_FORT_REPAIR_KIT_01 to _03.
const PULSE: Duration = Duration::from_secs(3);
const PULSES: u8 = 4;

#[derive(Clone, Copy)]
enum Tool {
    Manual(Kind),
    /// The percentage of each pulse (`heal`).
    Kit(u32),
}

fn tool_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item, Tool)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    let tool = match (item.reference.common.type_id, item.reference.linked_skill.as_deref()?) {
        (MANUAL, "STRUCTURE_HEADQUARTERS_01") => Tool::Manual(Kind::Camp),
        (MANUAL, "STRUCTURE_BARRICADE_01") => Tool::Manual(Kind::Barricade),
        (KIT, "SKILL_FORT_REPAIR_KIT_01") => Tool::Kit(1),
        (KIT, "SKILL_FORT_REPAIR_KIT_02") => Tool::Kit(2),
        (KIT, "SKILL_FORT_REPAIR_KIT_03") => Tool::Kit(3),
        _ => return None,
    };
    Some((slot, item, tool))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    tool_at(bag, request.slot).is_some()
}

/// On a structure that somebody repairs.
#[derive(Component)]
pub(super) struct Repair {
    percent: u32,
    left: u8,
    next: Duration,
}

type Builder = (
    &'static Client,
    &'static Player,
    &'static mut PlayerInventory,
    &'static Health,
    &'static Position,
    &'static ActiveStatusEffects,
);

type Building = (Entity, &'static GameEntity, &'static Structure, &'static Position, &'static Health, Has<Repair>);

enum Job {
    Build(&'static Place, u64),
    Repair(Entity, u32),
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut builders: Query<Builder, Without<Recovery>>,
    people: Query<(&Client, &Visitor)>,
    mut wars: ResMut<Wars>,
    fortresses: Res<Fortresses>,
    (directory, ranks): (Res<Directory>, Res<Queue>),
    settings: Res<GameConfig>,
    buildings: Query<Building>,
    mut ids: ResMut<EntityIdPool>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    // What this tick does is seen by the queries only in the next one.
    let mut new: Vec<Structure> = Vec::new();
    let mut mended: Vec<Entity> = Vec::new();
    for event in requests.read() {
        let Ok((client, player, mut bag, health, position, status)) = builders.get_mut(event.player) else { continue };
        let Some((slot, item, tool)) = tool_at(&bag, event.input.slot) else { continue };
        let character = player.character.id;
        let guild = directory.0.get(&event.player);
        let group = if matches!(tool, Tool::Kit(_)) { KITS } else { item.reference.common.ref_id };
        let check = || -> Result<Job, u16> {
            if !event.input.is_for(item.reference.common.type_id) {
                return Err(INVALID_ITEM);
            }
            if health.is_dead()
                || player.character.state != SpawningState::Finished
                || bag.busy()
                || status.is_action_blocked()
            {
                return Err(BUSY);
            }
            if side_of(&bag).is_some() {
                return Err(codes::ITEM_JOB_UNIFORM);
            }
            let fortress = catalog::at(position.location().region()).filter(|one| settings.fortress.takes_part(one.id));
            let fortress = fortress.ok_or(codes::ITEM_OUTSIDE)?.id;
            if !wars.rages(fortress) {
                return Err(codes::ITEM_ONLY_IN_WAR);
            }
            let side = guild.and_then(|guild| fortresses.side(fortress, guild.0)).ok_or(codes::ITEM_NOT_IN_WAR)?;
            // Inferred for the barricade ("prevent intrusion of the foes in the castle")
            // and the kits, whose structures all belong to the defenders.
            match (tool, side == DEFENDERS) {
                (Tool::Manual(Kind::Camp), true) => return Err(codes::ITEM_NOT_FOR_DEFENDERS),
                (Tool::Manual(Kind::Camp), false) | (_, true) => {},
                (_, false) => return Err(codes::ITEM_NOT_FOR_ATTACKERS),
            }
            let roles = u8::try_from(item.reference.extra_params[0]).unwrap_or_default();
            if roles != 0 && ranks.siege_role(event.player, character) & roles == 0 {
                return Err(codes::ITEM_NO_PERMISSION);
            }
            if wars.falling(fortress) || wars.reuse.get(&(character, group)).is_some_and(|end| *end > now) {
                return Err(BUSY);
            }
            let kind = match tool {
                Tool::Manual(kind) => kind,
                Tool::Kit(percent) => {
                    let target = repaired(&event.input.extra).ok_or(codes::ITEM_WRONG_TARGET)?;
                    let (target, _, structure, at, points, repairs) = buildings
                        .iter()
                        .find(|(_, entity, ..)| entity.unique_id == target)
                        .ok_or(codes::ITEM_WRONG_TARGET)?;
                    let gap = position.location().0.distance(structure.aim(position, at).0) - structure.bulk();
                    if structure.fortress != fortress
                        || !matches!(structure.kind, Kind::Heart | Kind::Tower | Kind::Gate)
                        || !structure.stands()
                        || points.is_dead()
                        || points.current_health >= points.max_health
                        || gap > KIT_REACH
                    {
                        return Err(codes::ITEM_WRONG_TARGET);
                    }
                    if repairs || mended.contains(&target) {
                        return Err(BUSY);
                    }
                    return Ok(Job::Repair(target, percent));
                },
            };
            let site = building_site(&event.input.extra).filter(|site| site.0 == fortress).map(|site| site.1);
            let place = places(fortress)
                .find(|place| Some(place.id) == site && place.kind == kind)
                .filter(|place| place.stand().distance_to(position) <= REACH * REACH)
                .ok_or(codes::ITEM_WRONG_PLACE)?;
            let standing = || buildings.iter().map(|building| building.2).chain(&new).filter(|one| one.fortress == fortress);
            if standing().any(|one| one.id == place.id) {
                return Err(codes::ITEM_ALREADY_BUILT);
            }
            // Local choice: no file and no text says how many camps a guild may have.
            let owned = |one: &Structure| one.camp.as_ref().zip(guild).is_some_and(|(camp, guild)| camp.guild == guild.0);
            if kind == Kind::Camp && standing().any(|one| one.stands() && owned(one)) {
                return Err(codes::ITEM_NO_MORE_STRUCTURES);
            }
            Ok(Job::Build(place, side))
        };
        let job = match check() {
            Ok(job) => job,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        let points = match &job {
            Job::Build(place, _) => super::structures::health(place.ref_id),
            Job::Repair(..) => Some(0),
        };
        let (Some(points), Some((guild, name))) = (points, guild) else {
            client.send(ItemUseResponse::Failure { error_code: codes::ITEM_NOT_ALLOWED });
            continue;
        };
        if bag.take_from_slot(slot, 1).is_err() {
            client.send(ItemUseResponse::Failure { error_code: INVALID_ITEM });
            continue;
        }
        client.send(ItemUseResponse::Success {
            slot: event.input.slot,
            remaining_amount: bag.get_item_at(slot).map_or(0, |left| left.stack_size()),
            type_id: event.input.type_id,
        });
        let reuse = Duration::from_millis(item.reference.params[3].max(0) as u64);
        wars.reuse.insert((character, group), now + reuse);
        match job {
            Job::Repair(target, percent) => {
                tracing::info!(character, guild, ?target, percent, "Repairs a structure of the fortress");
                commands.entity(target).try_insert(Repair { percent, left: PULSES, next: now + PULSE });
                mended.push(target);
            },
            Job::Build(place, side) => {
                let unique_id = ids.request_id().expect("Should have ID available for structure");
                let mut bundle = StructureBundle::new(place, place.ref_id, unique_id, Health::new(points));
                if place.kind == Kind::Camp {
                    bundle.structure.camp = Some(Camp { guild: *guild, name: name.clone(), side });
                }
                tracing::info!(character, guild, place = place.id, "Built at the fortress");
                told_inside(&people, place.fortress, bundle.structure.news(unique_id));
                new.push(bundle.structure.clone());
                commands.spawn(bundle);
            },
        }
    }
}

pub(super) fn repair(
    mut buildings: Query<(Entity, &GameEntity, &Structure, &mut Health, &mut Repair)>,
    collector: Res<SynchronizationCollector>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    for (building, entity, structure, mut health, mut repair) in &mut buildings {
        if !structure.stands() || health.is_dead() || repair.left == 0 {
            commands.entity(building).try_remove::<Repair>();
            continue;
        }
        if now < repair.next {
            continue;
        }
        repair.next += PULSE;
        repair.left -= 1;
        let more = (u64::from(health.max_health) * u64::from(repair.percent) / 100) as u32;
        health.regenerate(more);
        let bar = EntityBarsUpdate::hp(entity.unique_id, EntityBarUpdateSource::Regen, health.current_health);
        collector.send_update(Update::update_all(building, bar));
    }
}

/// Takes away what people built and what fell. Then its place is free again.
pub(super) fn clear(
    buildings: Query<(Entity, &Structure)>,
    mut ruins: Local<HashMap<Entity, Duration>>,
    time: Res<Time>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    ruins.retain(|building, _| buildings.contains(*building));
    for (entity, _) in buildings.iter().filter(|(_, structure)| structure.kind.is_put_up() && !structure.stands()) {
        if now >= *ruins.entry(entity).or_insert(now + RUIN) {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_data::skilldata::SkillParam;

    /// The items name what they build, and the pulses are those of the skills.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_items_and_skills_fit() {
        let items = crate::world::packed_test_items();
        let item = |id: u32| items.find_id(id).unwrap();
        let read = |id: u32| {
            let item = item(id);
            (item.common.type_id.to_packed_le_bytes(), item.linked_skill.as_deref().unwrap(), item.params[1..].to_vec(), item.extra_params[0])
        };
        assert_eq!(read(19230), (MANUAL.to_packed_le_bytes(), "STRUCTURE_HEADQUARTERS_01", vec![1, 1, 1_800_000], 3));
        assert_eq!(read(19231), (MANUAL.to_packed_le_bytes(), "STRUCTURE_BARRICADE_01", vec![1, 1, 30_000], 7));
        for (id, skill, percent) in [(19234, 20507, 1), (19609, 20508, 2), (19610, 20509, 3)] {
            let (kind, name, rules, roles) = read(id);
            assert_eq!((kind, rules, roles), (KIT.to_packed_le_bytes(), vec![1, 1, 1_800_000], 3));
            let skill = crate::world::packed_test_skills().find_id(skill).unwrap();
            assert_eq!(skill.id, name);
            let heals = |param: &SkillParam| matches!(param, SkillParam::Heal { hp_percentage, .. } if *hp_percentage == percent);
            assert!(skill.params.iter().any(heals), "{name}");
        }
    }
}
