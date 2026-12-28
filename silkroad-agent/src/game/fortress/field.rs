//! What people use in the war besides camps, barricades and repairs: flags that
//! help their side, tablets that call a monster, and the vibration bomb (704C).
use super::guards::{footing, place, Guard};
use super::structures::Structure;
use super::war::Wars;
use super::{catalog, Fortresses};
use crate::chat::guild::{Directory, Queue};
use crate::comp::damage::Invincible;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{Despawn, EntityReference, GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::ext::{ActionIdCounter, EntityIdPool, Navmesh};
use crate::game::flowers::Flower;
use crate::game::free_pvp::Fighters;
use crate::game::instance::Warded;
use crate::game::inventory::INVALID_ITEM;
use crate::game::jobs::side_of;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use cgmath::{MetricSpace, Vector3};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::{Region, TypeId};
use silkroad_game_base::{Heading, Inventory, Item, LocalPosition, MainInventorySlot, SpawningState};
use silkroad_protocol::fortress::{codes, guard_post, repaired};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use std::time::Duration;

/// ITEM_FORT_TABLET_*, ITEM_FORT_*_FLAG and ITEM_FORT_SHOCK_BOMB. Behind the
/// first two 704C has the place of the user as for a guard scroll (008887B7 and
/// 008884A7), behind the bomb the object it is thrown at (00888AAE).
const TABLET: TypeId = TypeId(3, 3, 3, 6);
const FLAG: TypeId = TypeId(3, 3, 3, 9);
const BOMB: TypeId = TypeId(3, 3, 6, 2);
/// SKILL_FORT_SHOCK_BOMB
const SHOCK: u32 = 20506;
const BUSY: u16 = 0x181e;
const LEVEL_TOO_LOW: u16 = 0x1810;
/// The reuse groups in column 125. Each bomb is its own.
const TABLETS: u32 = 0xf0;
const FLAGS: u32 = 0xf1;
/// Column 94 of the items, and as much more as for a repair kit.
const REACH: f32 = 125.;
const THROW: f32 = 175.;
/// The time in the skills of the flags (column 14).
const FLAG_STAYS: Duration = Duration::from_secs(300);
/// Local choice: the text only says "temporarily".
const MONSTER_STAYS: Duration = Duration::from_secs(600);
/// The character data has each monster for the levels 1 to 140.
const LEVELS: u32 = 140;

/// Structure and skill of each flag.
const BANNERS: [(&str, u32, u32); 5] = [
    ("STRUCTURE_AGGRESSIVE_FLAG", 19560, 20516),
    ("STRUCTURE_DEFENSIVE_FLAG", 19561, 20517),
    ("STRUCTURE_HEALING_FLAG", 19562, 20518),
    ("STRUCTURE_AGGRESSIVE_FLAG_UP", 36185, 33092),
    ("STRUCTURE_DEFENSIVE_FLAG_UP", 36186, 33093),
];

/// The row for level 1, and whether it is an ordinary monster for the client
/// (type 1.2.1.1 and not 1.2.4.3).
const MONSTERS: [(&str, u32, bool); 10] = [
    ("MOB_FW_HANGA_001", 19375, false),
    ("MOB_FW_TAESE_001", 21183, true),
    ("MOB_FW_BIGSPIDER_001", 21323, false),
    ("MOB_FW_HAGIAZO_001", 21463, false),
    ("MOB_FW_DARKEAGLE_001", 21603, false),
    ("MOB_FW_WHITETIGER_001", 21743, false),
    ("MOB_FW_HYEONGCHEON_001", 21883, true),
    ("MOB_FW_MUJIGI_001", 22023, true),
    ("MOB_FW_KYKLOPES_001", 22163, false),
    ("MOB_FW_BATTLEGOLEM_001", 22303, true),
];

/// Mujigi of level 140. Its row alone has the type of a guard, unlike its other levels.
const ODD_MUJIGI: u32 = 22162;

fn is_beast(kind: bool, ref_id: u32) -> bool {
    kind && ref_id != ODD_MUJIGI
}

#[derive(Clone, Copy)]
enum Tool {
    Flag { ref_id: u32, skill: u32 },
    Tablet { first: u32, beast: bool },
    Bomb,
}

fn tool_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item, Tool)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot)?;
    let name = item.reference.linked_skill.as_deref()?;
    let tool = match item.reference.common.type_id {
        FLAG => BANNERS.iter().find(|one| one.0 == name).map(|&(_, ref_id, skill)| Tool::Flag { ref_id, skill })?,
        TABLET => MONSTERS.iter().find(|one| one.0 == name).map(|&(_, first, beast)| Tool::Tablet { first, beast })?,
        BOMB if name == "SKILL_FORT_SHOCK_BOMB" => Tool::Bomb,
        _ => return None,
    };
    Some((slot, item, tool))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    tool_at(bag, request.slot).is_some()
}

#[cfg(not(test))]
fn skill(ref_id: u32) -> Option<&'static RefSkillData> {
    crate::world::WorldData::skills().find_id(ref_id)
}

/// Most tests have no game data. These are the values of the shipped skills.
#[cfg(test)]
fn skill(ref_id: u32) -> Option<&'static RefSkillData> {
    use crate::game::status::tests::dummy_skill;
    use silkroad_data::skilldata::SkillType::Action;
    use std::sync::OnceLock;
    static SKILLS: [OnceLock<RefSkillData>; 2] = [const { OnceLock::new() }; 2];
    let aura = SkillParam::AOE { origin: 3, area_type: 1, area_size: 200, unknown_type: 24, val1: 0, val2: 32 };
    let heal = SkillParam::Heal { hp_abs: 0, hp_percentage: 5, mp_abs: 0, mp_percentage: 5 };
    let blast = SkillParam::AOE { origin: 1, area_type: 2, area_size: 20, unknown_type: 8, val1: 0, val2: 24 };
    let (at, params) = match ref_id {
        20518 => (0, vec![SkillParam::Interval(5_000), heal, aura]),
        SHOCK => (1, vec![SkillParam::Knockback { chance: 50, distance: 30 }, blast]),
        _ => return None,
    };
    Some(SKILLS[at].get_or_init(|| RefSkillData { ref_id, ..dummy_skill(Action, params) }))
}

/// How far a bomb reaches around its target, and how many it hits.
fn blast(skill: &RefSkillData) -> Option<(f32, usize)> {
    skill.params.iter().find_map(|param| match *param {
        SkillParam::AOE { area_size, unknown_type, .. } => Some((area_size.into(), unknown_type.max(1).into())),
        _ => None,
    })
}

type User = (
    &'static Client,
    &'static Player,
    &'static GameEntity,
    &'static mut PlayerInventory,
    &'static Health,
    &'static Position,
    &'static ActiveStatusEffects,
    &'static Leveled,
);

type Foe = (Entity, &'static GameEntity, &'static Position, &'static Health, Option<&'static Player>);
type Reachable = (Or<(With<Player>, With<Guard>)>, Without<Recovery>, Without<Invincible>, Without<Warded>, Without<Structure>);

enum Job {
    Flag { ref_id: u32, skill: &'static RefSkillData, at: Position, side: u64 },
    Monster { ref_id: u32, beast: bool, at: Position, side: u64 },
    /// The first one is the target.
    Bomb { skill: &'static RefSkillData, victims: Vec<EntityReference> },
}

#[allow(clippy::too_many_arguments)]
pub(super) fn employ(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut users: Query<User, Without<Recovery>>,
    foes: Query<Foe, Reachable>,
    fighters: Fighters,
    (mut wars, fortresses): (ResMut<Wars>, Res<Fortresses>),
    (directory, ranks): (Res<Directory>, Res<Queue>),
    settings: Res<GameConfig>,
    (navmesh, time): (Res<Navmesh>, Res<Time>),
    (mut ids, actions): (ResMut<EntityIdPool>, Res<ActionIdCounter>),
    mut damage: MessageWriter<DamageReceiveEvent>,
    mut commands: Commands,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Ok((client, player, model, mut bag, health, position, status, level)) = users.get_mut(event.player) else {
            continue;
        };
        let Some((slot, item, tool)) = tool_at(&bag, event.input.slot) else { continue };
        let character = player.character.id;
        let guild = directory.0.get(&event.player);
        let level = level.current_level();
        let group = match tool {
            Tool::Flag { .. } => FLAGS,
            Tool::Tablet { .. } => TABLETS,
            Tool::Bomb => item.reference.common.ref_id,
        };
        let check = || -> Result<(u32, Job), u16> {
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
            let roles = u8::try_from(item.reference.extra_params[0]).unwrap_or_default();
            if roles != 0 && ranks.siege_role(event.player, character) & roles == 0 {
                return Err(codes::ITEM_NO_PERMISSION);
            }
            if item.reference.required_level.is_some_and(|least| level < least.get()) {
                return Err(LEVEL_TOO_LOW);
            }
            if wars.falling(fortress) || wars.reuse.get(&(character, group)).is_some_and(|end| *end > now) {
                return Err(BUSY);
            }
            let site = || {
                let (_, region, [x, y, z]) = guard_post(&event.input.extra).filter(|post| post.0 == fortress)?;
                let local = LocalPosition(Region::new(region), Vector3::new(x, y, z));
                let at = Position::new(local.to_global(), Heading(0.));
                let inside = catalog::at(at.location().region()).is_some_and(|one| one.id == fortress);
                let near = at.location().0.distance(position.location().0) <= REACH;
                let height = footing(&navmesh, position, &at).filter(|_| inside && near)?;
                Some(position.beside(at.location().with_y(height), Heading(0.)))
            };
            let job = match tool {
                Tool::Flag { ref_id, skill: effect } => Job::Flag {
                    ref_id,
                    skill: skill(effect).ok_or(codes::ITEM_NOT_ALLOWED)?,
                    at: site().ok_or(codes::ITEM_WRONG_PLACE)?,
                    side,
                },
                // Local choice as for the guards: the tablet names level 1.
                Tool::Tablet { first, beast } => {
                    let ref_id = first + u32::from(level).clamp(1, LEVELS) - 1;
                    let at = site().ok_or(codes::ITEM_WRONG_PLACE)?;
                    Job::Monster { ref_id, beast: is_beast(beast, ref_id), at, side }
                },
                Tool::Bomb => {
                    let skill = skill(SHOCK).ok_or(codes::ITEM_NOT_ALLOWED)?;
                    let (radius, limit) = blast(skill).ok_or(codes::ITEM_NOT_ALLOWED)?;
                    let hurts = |foe: &(Entity, &GameEntity, &Position, &Health, Option<&Player>)| {
                        !foe.3.is_dead()
                            && foe.4.is_none_or(|player| {
                                player.character.state == SpawningState::Finished && !player.character.gm
                            })
                            && fighters.allowed(event.player, foe.0)
                    };
                    let target = repaired(&event.input.extra).ok_or(codes::ITEM_WRONG_TARGET)?;
                    let (first, _, center, ..) = foes
                        .iter()
                        .find(|foe| foe.1.unique_id == target && hurts(foe))
                        .filter(|foe| foe.2.distance_to(position) <= THROW * THROW)
                        .ok_or(codes::ITEM_WRONG_TARGET)?;
                    let mut near: Vec<_> = foes
                        .iter()
                        .filter(|foe| foe.2.distance_to(center) <= radius * radius && hurts(foe))
                        .map(|foe| (foe.0 != first, foe.2.distance_to(center), EntityReference(foe.0, *foe.1)))
                        .collect();
                    near.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
                    Job::Bomb { skill, victims: near.into_iter().take(limit).map(|one| one.2).collect() }
                },
            };
            Ok((fortress, job))
        };
        let (fortress, job) = match check() {
            Ok(found) => found,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        let Some((guild, name)) = guild else { continue };
        let entity = match &job {
            Job::Flag { ref_id, at, side, .. } => {
                let flag = Guard::placed(fortress, (*guild, name.clone()), *side, false);
                place(flag, *ref_id, *at, false, &mut ids, &mut commands)
            },
            Job::Monster { ref_id, beast, at, side } => {
                let monster = Guard::placed(fortress, (*guild, name.clone()), *side, *beast);
                place(monster, *ref_id, *at, true, &mut ids, &mut commands)
            },
            Job::Bomb { .. } => Some(event.player),
        };
        let Some(entity) = entity else {
            client.send(ItemUseResponse::Failure { error_code: codes::ITEM_NOT_ALLOWED });
            continue;
        };
        if bag.take_from_slot(slot, 1).is_err() {
            if entity != event.player {
                commands.entity(entity).despawn();
            }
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
        tracing::info!(character, guild, fortress, item = item.reference.common.ref_id, "Used an item of the war");
        match job {
            Job::Flag { skill, side, .. } => {
                commands.entity(entity).insert((Flower::flag(skill, fortress, side), Despawn::from(FLAG_STAYS)));
            },
            Job::Monster { .. } => {
                commands.entity(entity).insert(Despawn::from(MONSTER_STAYS));
            },
            Job::Bomb { skill, victims } => {
                let instance = actions.next();
                let chance = skill.params.iter().find_map(|param| match *param {
                    SkillParam::Knockback { chance, .. } => Some(chance),
                    _ => None,
                });
                let Some(&primary) = victims.first() else { continue };
                // It takes no health. The others come first, because the hit on
                // the target sends the packet for all.
                for target in victims.into_iter().rev() {
                    damage.write(DamageReceiveEvent {
                        primary,
                        source: EntityReference(event.player, *model),
                        target,
                        attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance, prepared: false },
                        hits: vec![DamageHitInstance {
                            amount: 0,
                            is_crit: false,
                            is_blocked: false,
                            is_knockdown: false,
                            is_knockback: rand::random_range(0..100) < chance.unwrap_or(0),
                        }],
                        threat_pct: 100,
                    });
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::status::extract_skill_debuffs;
    use silkroad_game_base::BadStatusType;

    /// The items name what they place, and the skills and rows are the shipped ones.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_items_place_what_they_name() {
        use crate::world::WorldData;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        let items = crate::world::packed_test_items();
        let read = |id: u32| {
            let item = items.find_id(id).unwrap();
            (item.common.type_id, item.linked_skill.clone().unwrap(), item.params[3], item.extra_params[0])
        };
        for (id, banner) in [19232, 19605, 19606, 36178, 36179].into_iter().zip(BANNERS) {
            assert!(read(id) == (FLAG, banner.0.into(), 300_000, 3), "{id}");
            let shape = WorldData::characters().find_id(banner.1).unwrap();
            assert_eq!((shape.common.id.as_str(), shape.hp, shape.skills[0]), (banner.0, 17_000, banner.2));
            assert!(blast(WorldData::skills().find_id(banner.2).unwrap()).is_some());
        }
        let mut tablets: Vec<_> = std::iter::once(19228).chain(19585..=19593).map(read).collect();
        tablets.sort_by(|a, b| a.1.cmp(&b.1));
        let mut monsters = MONSTERS;
        monsters.sort_by_key(|one| one.0);
        for (tablet, monster) in tablets.into_iter().zip(monsters) {
            assert!(tablet == (TABLET, monster.0.into(), 1_200_000, 1), "{}", monster.0);
            for (id, level) in (monster.1..).zip(1..=LEVELS) {
                let shape = WorldData::characters().find_id(id).unwrap();
                assert_eq!(shape.common.id, format!("{}{level:03}", monster.0.trim_end_matches("001")));
                let kind = if is_beast(monster.2, id) { TypeId(1, 2, 1, 1) } else { TypeId(1, 2, 4, 3) };
                assert!(shape.common.type_id == kind, "{id}");
            }
        }
        assert!(read(19233) == (BOMB, "SKILL_FORT_SHOCK_BOMB".into(), 300_000, 0));
        let bomb = WorldData::skills().find_id(SHOCK).unwrap();
        assert_eq!(blast(bomb), Some((20., 8)));
        assert!(bomb.params.iter().any(|param| matches!(param, SkillParam::Knockback { chance: 50, .. })));
        assert!(extract_skill_debuffs(bomb).iter().any(|state| state.0 == BadStatusType::Stun));
    }
}
