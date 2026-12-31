//! Guild mercenaries. A scroll (704C) of the guild master calls one. It follows
//! and fights the monster that its master fights, until its time is over.
//! See docs/systems/mercenaries.md for what is known and what is a local choice.
use crate::agent::component::{Agent, MovementState};
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::{AgentStateQueue, Dead};
use crate::chat::guild::Queue;
use crate::comp::exp::Leveled;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::config::GameConfig;
use crate::event::{DamageHitInstance, DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::ext::{ActionIdCounter, EntityIdPool};
use crate::game::arena::Contestant;
use crate::game::companions::{swing_pause, NO_VEHICLE_IN_DUNGEON};
use crate::game::fortress::guards::Guard;
use crate::game::free_pvp::FreePvp;
use crate::game::inventory::INVALID_ITEM;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::world::monster_data::is_town;
use bevy::prelude::*;
use serde::Deserialize;
use silkroad_data::skilldata::RefSkillData;
use silkroad_definitions::TypeId;
use silkroad_game_base::{AttackSkill, Inventory, Item, MainInventorySlot, Race, SpawningState};
use silkroad_protocol::companions::{CompanionChange, CompanionUpdate, DismissMercenaries, DismissMercenariesReply};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::mounts::RidingInfo;
use silkroad_protocol::world::PvpCape;
use std::collections::HashMap;
use std::time::Duration;

/// ITEM_ETC_GUILD_*_SOLDIER*_SCROLL. Column 119 names the mercenary of level 1.
const SCROLL: TypeId = TypeId(3, 3, 12, 1);
const BUSY: u16 = 0x181e;
/// The texts of the client for these scrolls (00CDE110).
const TOO_MANY: u16 = 0x18a8;
const WITH_CAPE: u16 = 0x18c8;
const OTHER_KIND: u16 = 0x18c9;
const NO_RIGHT: u16 = 0x18cb;
const OTHER_RACE: u16 = 0x18d2;
/// The character data has each kind for the levels 1 to 140.
const LEVELS: u8 = 140;
/// Local choices, the same as for attack pets.
const FIGHT_RANGE: f32 = 500.;
const SPARE_RANGE: f32 = 15.;
/// Local choice: how far behind its master the first one walks, and each one more.
const BEHIND: f32 = 20.;

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct MercenaryConfig {
    /// Local choice: how many one guild master can have at a time.
    most: u8,
    /// Inferred from the 20 in column 118 of the scrolls.
    minutes: u16,
}

impl Default for MercenaryConfig {
    fn default() -> Self {
        Self { most: 2, minutes: 20 }
    }
}

pub(super) fn install(app: &mut App) {
    let enabled = |settings: Res<GameConfig>| settings.systems.guild_mercenaries;
    app.init_resource::<Troops>()
        .add_message::<PlayerInputEvent<DismissMercenaries>>()
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<DamageReceiveEvent>()
        .add_systems(Update, (dismiss, call, lead).chain().after(super::inventory::handle_item_use_input).run_if(enabled));
}

/// On the body of a mercenary.
#[derive(Component, Clone, Copy)]
pub(crate) struct Mercenary {
    pub(crate) owner: EntityReference,
}

struct Soldier {
    until: Duration,
    body: Option<(Entity, GameEntity)>,
    /// The next blow.
    ready: Duration,
}

struct Troop {
    /// `COS_GUILD_CH_SOLDIER1`
    family: String,
    level: u8,
    soldiers: Vec<Soldier>,
    /// Who the bodies follow. A new login is somebody else.
    owner: Option<EntityReference>,
    prey: Option<Entity>,
}

/// By character, so that a lost connection does not cost the mercenaries.
#[derive(Resource, Default)]
struct Troops(HashMap<u32, Troop>);

struct Model {
    ref_id: u32,
    hp: u32,
    speeds: Agent,
}

fn shipped(family: &str, level: u8) -> Option<Model> {
    use silkroad_data::DataEntry;
    let code = format!("{family}_{:03}", level.clamp(1, LEVELS));
    let model = crate::world::WorldData::characters().find_code(&code)?;
    Some(Model { ref_id: model.ref_id(), hp: model.hp, speeds: Agent::from_character_data(model) })
}

fn weapon(body: GameEntity) -> Option<&'static RefSkillData> {
    super::attack::Attack::find_attack_for_monster(body)
}

#[cfg(not(test))]
use crate::agent::system::companion_hits as strike;
#[cfg(not(test))]
use {shipped as model, weapon as arms};
/// Most tests have no game data.
#[cfg(test)]
use tests::{arms, model, strike};

fn scroll_at(bag: &Inventory, raw: u8) -> Option<(MainInventorySlot, Item, &'static str)> {
    let slot = bag.slot_from_raw(raw).ok().filter(|slot| matches!(slot, MainInventorySlot::Bag(_)))?;
    let item = *bag.get_item_at(slot).filter(|item| item.reference.common.type_id == SCROLL)?;
    let (family, _) = item.reference.linked_skill.as_deref()?.rsplit_once('_')?;
    Some((slot, item, family))
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    scroll_at(bag, request.slot).is_some()
}

/// "It is only possible to summon the mercenary of the same race as the guild master."
fn race_of(family: &str) -> Option<Race> {
    match family.strip_prefix("COS_GUILD_")?.split('_').next()? {
        "CH" => Some(Race::Chinese),
        "EU" => Some(Race::European),
        _ => None,
    }
}

fn wears_cape(pvp: Option<&FreePvp>) -> bool {
    pvp.is_some_and(|pvp| !matches!(pvp.cape(), PvpCape::None))
}

/// Local choice: they stay out of dungeons, copies of a map and arenas.
fn is_open(position: &Position, contestant: bool) -> bool {
    !contestant && position.copy_number() == 0 && !position.location().region().is_dungeon()
}

type Master = (
    &'static Client,
    &'static Player,
    &'static mut PlayerInventory,
    &'static Health,
    &'static Position,
    &'static ActiveStatusEffects,
    &'static Leveled,
    Option<&'static FreePvp>,
    Has<Contestant>,
);

fn call(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut masters: Query<Master, Without<Recovery>>,
    mut troops: ResMut<Troops>,
    ranks: Res<Queue>,
    settings: Res<GameConfig>,
    time: Res<Time>,
) {
    let (now, rules) = (time.elapsed(), &settings.guild_mercenaries);
    for event in requests.read() {
        let Ok((client, player, mut bag, health, position, status, level, pvp, contestant)) = masters.get_mut(event.player)
        else {
            continue;
        };
        let Some((slot, _, family)) = scroll_at(&bag, event.input.slot) else { continue };
        let character = player.character.id;
        let level = level.current_level();
        let serving = troops.0.get(&character).filter(|troop| troop.soldiers.iter().any(|one| one.until > now));
        let refusal = if !event.input.is_for(SCROLL) {
            Some(INVALID_ITEM)
        } else if health.is_dead()
            || player.character.state != SpawningState::Finished
            || bag.busy()
            || status.is_action_blocked()
        {
            Some(BUSY)
        } else if !ranks.is_master(event.player) {
            Some(NO_RIGHT)
        } else if race_of(family) != Some(player.character.race) {
            Some(OTHER_RACE)
        } else if wears_cape(pvp) {
            Some(WITH_CAPE)
        } else if !is_open(position, contestant) {
            Some(NO_VEHICLE_IN_DUNGEON)
        } else if serving.is_some_and(|troop| troop.family != family) {
            Some(OTHER_KIND)
        } else if serving.map_or(0, |troop| troop.soldiers.len()) >= usize::from(rules.most) {
            Some(TOO_MANY)
        } else if model(family, level).is_none() || bag.take_from_slot(slot, 1).is_err() {
            Some(INVALID_ITEM)
        } else {
            None
        };
        if let Some(error_code) = refusal {
            tracing::info!(character, family, code = format_args!("{error_code:#x}"), "Refused a mercenary scroll");
            client.send(ItemUseResponse::Failure { error_code });
            continue;
        }
        let soldier = Soldier {
            until: now + Duration::from_secs(60 * u64::from(rules.minutes)), body: None, ready: Duration::ZERO,
        };
        // All of a troop have the level of the last call. The others keep their bodies.
        let troop = troops.0.entry(character).or_insert_with(|| Troop {
            family: family.to_owned(), level, soldiers: vec![], owner: None, prey: None,
        });
        if troop.soldiers.iter().all(|soldier| soldier.until <= now) {
            troop.family = family.to_owned();
        }
        troop.level = level;
        troop.soldiers.push(soldier);
        client.send(ItemUseResponse::Success {
            slot: event.input.slot,
            remaining_amount: bag.get_item_at(slot).map_or(0, |left| left.stack_size()),
            type_id: event.input.type_id,
        });
        tracing::info!(character, family, level, "Called a guild mercenary");
    }
}

type Owner = (
    Entity,
    &'static Client,
    &'static GameEntity,
    &'static Player,
    &'static Position,
    &'static Health,
    Option<&'static FreePvp>,
    Has<Contestant>,
    Has<Recovery>,
);
type Prey = (&'static GameEntity, &'static Position, &'static Health, &'static Monster, Option<&'static ActiveStatusEffects>);

/// There is no soldier ID in 725A. Only the current master can dismiss the
/// visible troop. Expire its existing soldiers before processing new scrolls.
fn dismiss(
    mut requests: MessageReader<PlayerInputEvent<DismissMercenaries>>,
    owners: Query<Owner>,
    mut troops: ResMut<Troops>,
    ranks: Res<Queue>,
    time: Res<Time>,
) {
    let now = time.elapsed();
    for event in requests.read() {
        let Ok((entity, client, identity, player, _, _, _, _, travelling)) = owners.get(event.player) else { continue };
        let troop = troops.0.get_mut(&player.character.id).filter(|troop| {
            troop.owner == Some(EntityReference(entity, *identity))
                && troop.soldiers.iter().any(|s| s.body.is_some() && s.until > now)
        });
        let reply = if travelling || player.character.state != SpawningState::Finished || !ranks.is_master(entity) {
            DismissMercenariesReply::Failure(0x4407)
        } else if let Some(troop) = troop {
            for soldier in &mut troop.soldiers {
                soldier.until = now;
            }
            troop.prey = None;
            // lead sends 30C9 and despawns each expired body as usual.
            DismissMercenariesReply::Success
        } else {
            DismissMercenariesReply::Failure(0x4406)
        };
        client.send(reply);
    }
}

#[allow(clippy::too_many_arguments)]
fn lead(
    mut troops: ResMut<Troops>,
    owners: Query<Owner>,
    monsters: Query<Prey, (Without<Dead>, Without<Guard>)>,
    mut bodies: Query<(&Position, &mut GoalTracker), With<Mercenary>>,
    mut blows: ParamSet<(MessageReader<DamageReceiveEvent>, MessageWriter<DamageReceiveEvent>)>,
    ranks: Res<Queue>,
    settings: Res<GameConfig>,
    time: Res<Time>,
    (mut ids, actions): (ResMut<EntityIdPool>, Res<ActionIdCounter>),
    mut commands: Commands,
) {
    let now = time.elapsed();
    let stray = settings.max_follow_distance * settings.max_follow_distance;
    // Whom each player struck last, and who strikes them.
    let mut struck = HashMap::new();
    let mut attackers = HashMap::new();
    for blow in blows.p0().read() {
        if blow.attack.origin == DamageOrigin::Direct {
            struck.insert(blow.source.0, blow.target.0);
            attackers.insert(blow.target.0, blow.source.0);
        }
    }
    let mut dealt = Vec::new();
    troops.0.retain(|&character, troop| {
        let owner = owners.iter().find(|owner| owner.3.character.id == character);
        let known = owner.map(|owner| EntityReference(owner.0, *owner.2));
        // Neither a client that loads a map nor a new login knows the old bodies.
        let told = owner.filter(|owner| !owner.8 && known == troop.owner).map(|owner| owner.1);
        let send_away = |commands: &mut Commands, soldier: &mut Soldier| {
            let Some((entity, body)) = soldier.body.take() else { return };
            commands.entity(entity).try_despawn();
            if let Some(client) = told {
                client.send(CompanionUpdate { companion: body.unique_id, change: CompanionChange::Removed });
            }
        };
        // Whoever is no master any more has none. Without the master the time runs on.
        let dismissed = owner.is_some_and(|owner| owner.3.character.state == SpawningState::Finished && !owner.8
            && !ranks.is_master(owner.0));
        troop.soldiers.retain_mut(|soldier| {
            let stays = !dismissed && soldier.until > now;
            if !stays {
                send_away(&mut commands, soldier);
            }
            stays
        });
        let owner = owner.filter(|&(_, _, _, player, position, _, pvp, contestant, travels)| {
            !travels && player.character.state == SpawningState::Finished && !wears_cape(pvp) && is_open(position, contestant)
        });
        if owner.is_none() || known != troop.owner {
            troop.soldiers.iter_mut().for_each(|soldier| send_away(&mut commands, soldier));
            (troop.owner, troop.prey) = (known, None);
        }
        let Some((leader, client, object, _, captor, health, ..)) = owner else { return !troop.soldiers.is_empty() };
        if let Some(prey) = struck.get(&leader).filter(|&&prey| monsters.contains(prey)) {
            troop.prey = Some(*prey);
        } else if troop.prey.is_none() {
            troop.prey = attackers.get(&leader).copied();
        }
        let prey = troop.prey.and_then(|prey| Some((prey, monsters.get(prey).ok()?))).filter(|(_, (_, place, points, ..))| {
            !health.is_dead()
                && !points.is_dead()
                && place.distance_to(captor) <= FIGHT_RANGE * FIGHT_RANGE
                && ![*place, captor].iter().any(|one| is_town(one.location().region()))
        });
        troop.prey = prey.map(|(prey, _)| prey);
        for (place_in_line, soldier) in troop.soldiers.iter_mut().enumerate() {
            let behind = BEHIND * (place_in_line + 1) as f32;
            let Some((entity, body)) = soldier.body else {
                let Some((model, unique_id)) = model(&troop.family, troop.level).zip(ids.request_id()) else { continue };
                let body = GameEntity { unique_id, ref_id: model.ref_id };
                // The window comes before the spawn, as for a horse.
                client.send(RidingInfo::vehicle(unique_id, model.ref_id, model.hp, model.hp));
                let mut goal = GoalTracker::default();
                goal.switch_goal(AgentGoal::follow(leader, behind));
                let entity = commands.spawn((
                    body, *captor, model.speeds, AgentStateQueue::default(), MovementState::default_player(), goal,
                    Visibility::of_a_body(), Mercenary { owner: EntityReference(leader, *object) },
                ));
                soldier.body = Some((entity.id(), body));
                continue;
            };
            let Ok((place, mut goal)) = bodies.get_mut(entity) else { continue };
            if place.gap_to(captor) >= stray {
                // A new body, because the client has no way to move the old one there.
                send_away(&mut commands, soldier);
                continue;
            }
            let Some((prey, (target, there, _, monster, status))) = prey else {
                follow(&mut goal, leader, behind);
                continue;
            };
            let Some(skill) = arms(body) else { continue };
            let reach = AttackSkill::get_range_for_attack(skill, None) + SPARE_RANGE;
            if place.distance_to(there) > reach * reach {
                follow(&mut goal, prey, reach * 0.8);
                continue;
            }
            if now < soldier.ready {
                continue;
            }
            soldier.ready = now + swing_pause(skill);
            let (hits, threat_pct): (Vec<DamageHitInstance>, u64) = strike(&body, skill, target, monster, status);
            let target = EntityReference(prey, *target);
            dealt.push(DamageReceiveEvent {
                primary: target,
                source: EntityReference(leader, *object),
                target,
                attack: SkillDefinition {
                    origin: DamageOrigin::Companion(body.unique_id), skill, instance: actions.next(), prepared: false,
                },
                hits,
                threat_pct,
            });
        }
        !troop.soldiers.is_empty()
    });
    blows.p1().write_batch(dealt);
}

/// Only a new target changes the goal. Following ends by itself with a standstill.
fn follow(goal: &mut GoalTracker, whom: Entity, distance: f32) {
    if !goal.follows(whom) {
        goal.switch_goal(AgentGoal::follow(whom, distance));
    }
}

#[cfg(test)]
#[path = "mercenary_tests.rs"]
mod tests;
