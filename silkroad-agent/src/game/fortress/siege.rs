//! Catapults and battering rams. A scroll (704C) puts an engineer of the attackers
//! on one. For the client it is a horse (30C8, 3015, B0CB and 70C5 with order 1)
//! with one more order: 70C5 with order 2 attacks a structure (00880030).
use super::structures::{Kind, Structure};
use super::war::Wars;
use super::{catalog, structures, Fortresses};
use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::agent::state::Moving;
use crate::agent::system::hit_count;
use crate::chat::guild::{Directory, Queue};
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::ext::{ActionIdCounter, EntityIdPool};
use crate::game::companions::swing_pause;
use crate::game::contest::Contests;
use crate::game::disguise;
use crate::game::inventory::INVALID_ITEM;
use crate::game::jobs::side_of;
use crate::game::mounts::{halt, Rides};
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use cgmath::{InnerSpace, MetricSpace, Vector2};
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::TypeId;
use silkroad_game_base::{GlobalPosition, Inventory, Item, MainInventorySlot, SpawningState};
use silkroad_protocol::combat::PerformActionError;
use silkroad_protocol::fortress::codes;
use silkroad_protocol::guild_war::role::ENGINEER;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::mounts::{CompanionRequest, CompanionResponse, COMPANION_ATTACK};
use silkroad_protocol::movement::{MovementTarget, PlayerMovementRequest};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// The same type as a riding scroll. Column 119 names the vehicle.
const SCROLL: TypeId = TypeId(3, 3, 3, 2);
const BUSY: u16 = 0x181e;
const LEVEL_TOO_LOW: u16 = 0x1810;
/// "You cannot summon more than one" (00CDE110).
const ONE_VEHICLE: u16 = 0x185c;
/// Skill errors for B0C5 (00D998C0), category 30.
const WRONG_TARGET: u16 = 0x3006;
const TOO_FAR: u16 = 0x3007;
/// Local choice: added to the range of the skill, as for every other blow.
const SPARE_RANGE: f32 = 20.;
/// Local choice: how long a vehicle may stand before it reaches its target.
const PATIENCE: Duration = Duration::from_secs(2);

/// What each vehicle can hit: columns of its skill and the texts of the scrolls.
const VEHICLES: [(&str, Kind); 2] =
    [("COS_T_FORTRESS_CATAPULT", Kind::Tower), ("COS_T_FORTRESS_BATTERING_RAM", Kind::Gate)];

struct Engine {
    ref_id: u32,
    hp: u32,
    speeds: Agent,
    skill: &'static RefSkillData,
}

#[cfg(not(test))]
fn engine(code: &str) -> Option<Engine> {
    shipped(code)
}

fn shipped(code: &str) -> Option<Engine> {
    use crate::world::WorldData;
    use silkroad_data::DataEntry;
    let model = WorldData::characters().find_code(code)?;
    // Column 83, which the client reads for the order to attack.
    let skill = WorldData::skills().find_id(*model.skills.first()?)?;
    Some(Engine { ref_id: model.ref_id(), hp: model.hp, speeds: Agent::from_character_data(model), skill })
}

/// Most tests have no game data. These are the values of the shipped files.
#[cfg(test)]
fn engine(code: &str) -> Option<Engine> {
    use crate::game::status::tests::dummy_skill;
    use silkroad_data::skilldata::{SkillTimings, SkillType::Action};
    use std::sync::OnceLock;
    static SKILLS: [OnceLock<RefSkillData>; 2] = [const { OnceLock::new() }; 2];
    let at = VEHICLES.iter().position(|one| one.0 == code)?;
    let (ref_id, hp, run, skill, range, (phys, min, max), [cast, swing, wait]) = [
        (33738, 506_494, 50., 32903, 400, (92, 6777, 7812), [1227, 4000, 6000]),
        (33739, 886_365, 40., 32904, 40, (109, 11295, 13020), [827, 1666, 3000]),
    ][at];
    let skill = SKILLS[at].get_or_init(|| {
        let timings = SkillTimings { preparation_time: 0, cast_time: cast, duration: swing as i32, cooldown: wait, next_delay: 0 };
        let params = vec![SkillParam::Attack { kind: 6, phys, min, max, mag: 100 }];
        RefSkillData { ref_id: skill, range, timings, ..dummy_skill(Action, params) }
    });
    Some(Engine { ref_id, hp, speeds: Agent::new(run / 2., run, 100.), skill })
}

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item, &'static str)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot).filter(|item| item.reference.common.type_id == SCROLL)?;
    let name = item.reference.linked_skill.as_deref()?;
    Some((slot, item, VEHICLES.iter().find(|one| one.0 == name)?.0))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

/// The fortress where this player may drive a siege vehicle now.
fn front(
    (player, character): (Entity, u32),
    position: &Position,
    (wars, fortresses): (&Wars, &Fortresses),
    (directory, ranks): (&Directory, &Queue),
    settings: &GameConfig,
) -> Result<u32, u16> {
    let fortress = catalog::at(position.location().region()).filter(|one| settings.fortress.takes_part(one.id));
    let fortress = fortress.filter(|_| position.copy_number() == 0).ok_or(codes::ITEM_OUTSIDE)?.id;
    if !wars.rages(fortress) {
        return Err(codes::ITEM_ONLY_IN_WAR);
    }
    let guild = directory.0.get(&player);
    let side = guild.and_then(|guild| fortresses.side(fortress, guild.0)).ok_or(codes::ITEM_NOT_IN_WAR)?;
    if side == structures::DEFENDERS {
        return Err(codes::ITEM_NOT_FOR_DEFENDERS);
    }
    if ranks.siege_role(player, character) & ENGINEER == 0 {
        return Err(codes::ITEM_NO_PERMISSION);
    }
    Ok(fortress)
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
    &'static GoalTracker,
);

pub(super) fn board(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut users: Query<User, Without<Recovery>>,
    mut rides: ResMut<Rides>,
    (wars, fortresses): (Res<Wars>, Res<Fortresses>),
    (directory, ranks): (Res<Directory>, Res<Queue>),
    settings: Res<GameConfig>,
    mut ids: ResMut<EntityIdPool>,
) {
    for event in requests.read() {
        let Ok((client, player, model, mut bag, health, position, status, level, goal)) = users.get_mut(event.player) else {
            continue;
        };
        let Some((slot, item, code)) = scroll_at(&bag, event.input.slot) else { continue };
        let character = player.character.id;
        let check = || -> Result<(u32, Engine), u16> {
            if !event.input.is_for(SCROLL) {
                return Err(INVALID_ITEM);
            }
            if health.is_dead()
                || player.character.state != SpawningState::Finished
                || bag.busy()
                || status.is_action_blocked()
                || goal.has_goal()
            {
                return Err(BUSY);
            }
            if disguise::is_monster(status) {
                return Err(disguise::ITEM_REFUSED);
            }
            if side_of(&bag).is_some() {
                return Err(codes::ITEM_JOB_UNIFORM);
            }
            if rides.mounted(event.player) {
                return Err(ONE_VEHICLE);
            }
            let war = (&*wars, &*fortresses);
            let fortress = front((event.player, character), position, war, (&directory, &ranks), &settings)?;
            if item.reference.required_level.is_some_and(|least| level.current_level() < least.get()) {
                return Err(LEVEL_TOO_LOW);
            }
            if wars.falling(fortress) {
                return Err(BUSY);
            }
            Ok((fortress, engine(code).ok_or(codes::ITEM_NOT_ALLOWED)?))
        };
        let done = check().and_then(|(fortress, engine)| {
            let unique_id = ids.request_id().ok_or(BUSY)?;
            if bag.take_from_slot(slot, 1).is_err() {
                let _ = ids.return_id(unique_id);
                return Err(INVALID_ITEM);
            }
            let object = GameEntity { unique_id, ref_id: engine.ref_id };
            rides.board_engine(event.player, *model, object, engine.hp, engine.speeds);
            tracing::info!(character, fortress, vehicle = engine.ref_id, "Called a siege vehicle");
            Ok(bag.get_item_at(slot).map_or(0, |left| left.stack_size()))
        });
        client.send(match done {
            Ok(remaining_amount) => {
                ItemUseResponse::Success { slot: event.input.slot, remaining_amount, type_id: event.input.type_id }
            },
            Err(error_code) => ItemUseResponse::Failure { error_code },
        });
    }
}

/// What the driver of a vehicle is doing.
#[derive(Default)]
struct Crew {
    target: Option<Entity>,
    /// The next shot.
    ready: Duration,
    /// Since when it stands too far away.
    waits: Option<Duration>,
}

/// By character, so that a second scroll does not load faster.
#[derive(Resource, Default)]
pub(super) struct Crews(HashMap<u32, Crew>);

fn vehicle_of(ref_id: u32) -> Option<(Kind, Engine)> {
    VEHICLES.iter().find_map(|&(code, prey)| Some((prey, engine(code).filter(|engine| engine.ref_id == ref_id)?)))
}

/// What the client shows for a refused target.
fn code_of(error: PerformActionError) -> u16 {
    match error {
        PerformActionError::NotInWar => 0x3041,
        PerformActionError::OwnStructure => 0x303f,
        _ => WRONG_TARGET,
    }
}

/// Local choice: the damage of the skill as it stands in the files, without the
/// defence of the structure. How the two are combined is not known.
fn blow(skill: &RefSkillData) -> u32 {
    skill.params.iter().find_map(|param| match *param {
        SkillParam::Attack { phys, min, max, .. } => {
            Some((u64::from(rand::random_range(min..=max.max(min))) * u64::from(phys) / 100) as u32)
        },
        _ => None,
    }).unwrap_or_default()
}

type Driver = (
    &'static Client,
    &'static Player,
    &'static GameEntity,
    &'static Position,
    &'static Health,
    &'static ActiveStatusEffects,
    Option<&'static Contests>,
    Has<Moving>,
);

#[allow(clippy::too_many_arguments)]
pub(super) fn bombard(
    mut requests: MessageReader<PlayerInputEvent<CompanionRequest>>,
    (mut rides, mut crews): (ResMut<Rides>, ResMut<Crews>),
    drivers: Query<Driver, Without<Recovery>>,
    targets: Query<(Entity, &GameEntity, &Structure, &Position, &Health)>,
    (wars, fortresses): (Res<Wars>, Res<Fortresses>),
    (directory, ranks): (Res<Directory>, Res<Queue>),
    settings: Res<GameConfig>,
    (time, actions): (Res<Time>, Res<ActionIdCounter>),
    mut damage: MessageWriter<DamageReceiveEvent>,
    mut motion: MessageWriter<PlayerInputEvent<PlayerMovementRequest>>,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Some(object) = rides.engine(event.player).filter(|engine| engine.unique_id == event.input.vehicle) else { continue };
        let Ok((client, player, ..)) = drivers.get(event.player) else { continue };
        let crew = crews.0.entry(player.character.id).or_default();
        // Any other order ends the attack.
        (crew.target, crew.waits) = (None, None);
        if event.input.operation != COMPANION_ATTACK {
            continue;
        }
        let prey = vehicle_of(object.ref_id).map(|(prey, _)| prey);
        let wanted = event.input.attack();
        let target = targets.iter().find(|one| Some(one.1.unique_id) == wanted && Some(one.2.kind) == prey);
        match target {
            Some((target, ..)) => crew.target = Some(target),
            None => client.send(refusal(object, WRONG_TARGET)),
        }
    }

    let mut here_now = HashSet::new();
    for owner in rides.drivers() {
        // The riding system takes the vehicle away from whoever is not here.
        let (Ok((client, player, model, position, health, status, contests, moving)), Some(object)) =
            (drivers.get(owner), rides.engine(owner))
        else {
            continue;
        };
        let character = player.character.id;
        here_now.insert(character);
        let war = (&*wars, &*fortresses);
        if front((owner, character), position, war, (&directory, &ranks), &settings).is_err() {
            motion.write(halt(owner, position));
            rides.abandon_engine(owner);
            continue;
        }
        let Some(crew) = crews.0.get_mut(&character) else { continue };
        let Some(target) = crew.target else { continue };
        if health.is_dead() || status.is_action_blocked() {
            crew.target = None;
            continue;
        }
        let (Some((_, engine)), Ok((_, body, structure, place, points))) = (vehicle_of(object.ref_id), targets.get(target)) else {
            crew.target = None;
            continue;
        };
        if points.is_dead() || !structure.stands() {
            // It fell.
            crew.target = None;
            continue;
        }
        if let Err(error) = structure.attack(contests, None) {
            crew.target = None;
            client.send(refusal(object, code_of(error)));
            continue;
        }
        let aim = structure.aim(position, place).0;
        let here = position.location().0;
        let gap = here.distance(aim);
        let reach = f32::from(engine.skill.range) + SPARE_RANGE + structure.bulk();
        if gap > reach {
            match crew.waits {
                None => {
                    motion.write(PlayerInputEvent::new(owner, approach(position, here, aim, reach * 0.9)));
                    crew.waits = Some(now + PATIENCE);
                },
                Some(_) if moving => crew.waits = Some(now + PATIENCE),
                Some(end) if now >= end => {
                    // Something is in the way.
                    (crew.target, crew.waits) = (None, None);
                    client.send(refusal(object, TOO_FAR));
                },
                Some(_) => {},
            }
            continue;
        }
        if crew.waits.take().is_some() && moving {
            motion.write(halt(owner, position));
        }
        if now < crew.ready {
            continue;
        }
        crew.ready = now + swing_pause(engine.skill);
        let target = EntityReference(target, *body);
        let hit = || DamageHitInstance {
            amount: blow(engine.skill), is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
        };
        damage.write(DamageReceiveEvent {
            primary: target,
            source: EntityReference(owner, *model),
            target,
            attack: SkillDefinition {
                origin: DamageOrigin::Engine(object.unique_id), skill: engine.skill, instance: actions.next(), prepared: false,
            },
            hits: (0..hit_count(engine.skill)).map(|_| hit()).collect(),
            threat_pct: 100,
        });
    }
    crews.0.retain(|character, crew| {
        if !here_now.contains(character) {
            crew.target = None;
        }
        crew.target.is_some() || crew.ready > now
    });
}

fn refusal(vehicle: GameEntity, reason: u16) -> CompanionResponse {
    CompanionResponse::Failure { operation: COMPANION_ATTACK, reason, vehicle: vehicle.unique_id, item: None }
}

/// The way to a point this far from the target.
fn approach(position: &Position, here: Vector2<f32>, aim: Vector2<f32>, distance: f32) -> PlayerMovementRequest {
    let goal = aim + (here - aim).normalize_to(distance);
    let place = GlobalPosition(cgmath::Vector3::new(goal.x, position.position().0.y, goal.y)).to_local();
    let whole = |value: f32| value.round() as i32;
    let kind = MovementTarget::targetlocation(place.0.id(), whole(place.1.x), whole(place.1.y), whole(place.1.z));
    PlayerMovementRequest { kind }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
    fn the_shipped_scrolls_call_the_vehicles_of_the_tests() {
        use crate::world::WorldData;
        let path = std::env::var_os("SILKROAD_MEDIA_PK2").unwrap();
        WorldData::load_data_from(&pk2_sync::sync::readonly::Pk2::open_readonly(path, "169841").unwrap()).unwrap();
        let items = crate::world::packed_test_items();
        for (id, (code, _)) in [33749, 33750].into_iter().zip(VEHICLES) {
            let item = items.find_id(id).unwrap();
            assert!(item.common.type_id == SCROLL && item.linked_skill.as_deref() == Some(code));
            assert_eq!(item.required_level.map(|level| level.get()), Some(75));
            let (real, dummy) = (shipped(code).unwrap(), engine(code).unwrap());
            assert_eq!((real.ref_id, real.hp, real.skill.ref_id), (dummy.ref_id, dummy.hp, dummy.skill.ref_id));
            assert_eq!((real.skill.range, swing_pause(real.skill)), (dummy.skill.range, swing_pause(dummy.skill)));
            assert_eq!(real.speeds.running_speed, dummy.speeds.running_speed);
            let damage = |skill: &RefSkillData| skill.params.iter().find_map(|param| match *param {
                SkillParam::Attack { phys, min, max, .. } => Some((phys, min, max)),
                _ => None,
            });
            assert_eq!(damage(real.skill), damage(dummy.skill));
        }
    }
}
