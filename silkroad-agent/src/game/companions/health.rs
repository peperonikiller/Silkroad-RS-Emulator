//! Health of attack pets: the monster a pet fights can turn to it and hurt it.
//! Items for its health, its states and its return from death.
//! Runs only with the `pet_extras` switch. Without it no pet is ever hurt.
use super::combat::{pause, SPARE_RANGE};
use super::commands::{Change, Effect, Pending};
use super::pet::{Kind, Pet, PetKeeper};
use super::store::{self, LastHealth};
use super::world::{flat, Active, Collector, Companions};
use super::*;
use crate::agent::goal::GoalTracker;
use crate::agent::state::{AgentState, AgentStateQueue, Dead, Idle, Moving, Transition};
use crate::agent::system::hits_on_companion;
use crate::comp::damage::DamageReceiver;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::{Monster, RandomStroll};
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::{ActionIdCounter, DbPool};
use crate::game::attack::Attack;
use crate::game::recovery::Recovery;
use crate::game::status::roll_and_apply_debuffs;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::monster_data::is_town;
use bevy::ecs::query::QueryData;
use silkroad_game_base::{AttackSkill, BadStatusType, InventoryChange, SpawningState};
use silkroad_protocol::combat::{
    ActionType, DamageContent, DamageKind, DamageValue, PerEntityDamage, PerformActionUpdate, SkillPartDamage,
};
use silkroad_protocol::world::{
    AliveState, EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate, EntityUpdateState,
};
use std::collections::HashSet;
use std::time::Duration;

/// Local choice: a dead pet lies there this long, then returns to its scroll.
pub(super) const CORPSE_TIME: Duration = Duration::from_secs(5);
/// Local choice: health is stored at most this often during a fight. Death,
/// dismissal, teleport and logout do not wait for it.
const SAVE_PAUSE: Duration = Duration::from_secs(5);
/// Local choice: the pause between two items of one kind, as for other items.
const CARE_PAUSE: Duration = Duration::from_secs(1);

const NOT_NOW: u16 = 0x187a;
const REUSE_DELAY: u16 = 0x185b;

/// The states that a cure item names, in the order of its parameters.
const CURABLE: [BadStatusType; 6] = [
    BadStatusType::Freezing,
    BadStatusType::Frostbite,
    BadStatusType::Burn,
    BadStatusType::ElectricShock,
    BadStatusType::Poison,
    BadStatusType::Zombie,
];

/// The monster fights a pet instead of the target of its goal.
#[derive(Component)]
pub(crate) struct FacingPet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Care {
    Heal(u32),
    /// The highest level of each curable state that ends.
    Cure([i32; 6]),
    /// The bag slot of the scroll.
    Revive(MainInventorySlot),
}

/// What an attack pet in the world suffers from.
pub(super) struct Body {
    status: ActiveStatusEffects,
    /// States and health that the clients know.
    shown_states: u32,
    shown_hp: u32,
    /// What the database holds once every queued write is done.
    stored: u32,
    since_save: Duration,
    next_strike: Duration,
    died: Option<Duration>,
}

impl Body {
    pub fn new(hp: u32) -> Self {
        Self {
            status: ActiveStatusEffects::default(),
            shown_states: 0,
            shown_hp: hp,
            stored: hp,
            since_save: Duration::ZERO,
            next_strike: Duration::ZERO,
            died: None,
        }
    }

    pub fn stunned(&self) -> bool {
        self.status.bad_status.is_action_blocked()
    }

    pub fn rooted(&self) -> bool {
        self.status.bad_status.is_movement_blocked()
    }

    pub fn stored_as(&mut self, hp: u32) {
        self.stored = hp;
    }

    /// The window of the owner opens with this health and without states.
    pub fn shown_again(&mut self, hp: u32) {
        (self.shown_hp, self.shown_states) = (hp, 0);
    }

    fn curable(&self, points: &[i32; 6]) -> Vec<BadStatusType> {
        let states = &self.status.bad_status;
        // Levels are listed in the order of the bits.
        let bits = (0..u32::BITS).filter(|bit| states.bitmask_u32() & (1 << bit) != 0);
        let levels: Vec<_> = bits.zip(states.active_levels()).collect();
        let level = |kind: BadStatusType| levels.iter().find(|(bit, _)| 1 << bit == kind.bit()).map(|(_, level)| *level);
        CURABLE
            .into_iter()
            .zip(points)
            .filter(|&(kind, &points)| level(kind).is_some_and(|level| i32::from(level) <= points))
            .map(|(kind, _)| kind)
            .collect()
    }

    #[cfg(test)]
    pub fn stored(&self) -> u32 {
        self.stored
    }

    #[cfg(test)]
    pub fn status(&mut self) -> &mut silkroad_game_base::BadStatusState {
        &mut self.status.bad_status
    }
}

/// Param5 marks the kits and the revival item of fellow pets (00885220). For a
/// cure item that column is one of the six states.
pub(super) fn is_care(reference: &RefItemData) -> bool {
    match reference.common.type_id {
        TypeId(3, 3, 1, 4 | 6) => reference.extra_params[0] != 1,
        TypeId(3, 3, 2, 7) => true,
        _ => false,
    }
}

/// Check the use of such an item. The bag slot and the pet of the result are
/// stored together.
pub(super) fn plan(
    inventory: &PlayerInventory,
    keeper: &mut PetKeeper,
    companions: &Companions,
    (owner, level, now): (Entity, u8, Duration),
    request: &ItemUseRequest,
) -> Result<(Vec<InventoryChange>, Pet, Effect), u16> {
    let (slot, item) = item_in_bag(inventory, request.slot).ok_or(INVALID_ITEM)?;
    let reference = item.reference;
    if !reference.common.service || reference.common.type_id.to_packed_le_bytes() != request.type_id {
        return Err(INVALID_ITEM);
    }
    if reference.required_level.is_some_and(|needed| level < needed.get()) {
        return Err(LEVEL_TOO_LOW);
    }
    if keeper.next_care.get(&request.type_id).is_some_and(|&next| now < next) {
        return Err(REUSE_DELAY);
    }
    let (pet, care) = if reference.common.type_id == TypeId(3, 3, 1, 6) {
        let &[target] = request.extra.as_slice() else { return Err(INVALID_ITEM) };
        let (scroll, target) = item_in_bag(inventory, target).ok_or(INVALID_ITEM)?;
        let pet = keeper.of_scroll(&target).ok().flatten().filter(|pet| pet.kind == Kind::Attack);
        let mut pet = pet.ok_or(INVALID_ITEM)?.clone();
        // The body has to be gone first.
        if !pet.is_dead() || companions.active(owner, Kind::Attack) == Some(pet.id) {
            return Err(NOT_NOW);
        }
        // Local choice: the item data names no amount, so the pet is healthy.
        pet.hp = pet.full_hp();
        (pet, Care::Revive(scroll))
    } else {
        // The world ID of the pet (00885220).
        let uid = request.extra.as_slice().try_into().map(u32::from_le_bytes).map_err(|_| INVALID_ITEM)?;
        let active = companions.shown_active(owner, uid).ok_or(INVALID_ITEM)?;
        let mut pet = keeper.get(active.pet).filter(|pet| pet.kind != Kind::Pickup).ok_or(INVALID_ITEM)?.clone();
        if active.hp == 0 {
            return Err(NOT_NOW);
        }
        let care = if reference.common.type_id == TypeId(3, 3, 1, 4) {
            let [points, percent, ..] = reference.params.map(|value| value.clamp(0, i32::MAX as isize) as u64);
            let gain = points + u64::from(pet.full_hp()) * percent.min(100) / 100;
            let gain = u32::try_from(gain).ok().filter(|&gain| gain > 0).ok_or(INVALID_ITEM)?;
            if active.hp >= pet.full_hp() {
                return Err(NOT_NOW);
            }
            pet.hp = active.hp.saturating_add_signed(active.body.status.bad_status.resolve_hp_potion_delta(gain));
            pet.hp = pet.hp.min(pet.full_hp());
            Care::Heal(gain)
        } else {
            let mut points = reference.params.iter().chain(&reference.extra_params).map(|&value| value as i32);
            let points = std::array::from_fn(|_| points.next().unwrap_or(0));
            if active.body.curable(&points).is_empty() {
                return Err(NOT_NOW);
            }
            Care::Cure(points)
        };
        (pet, care)
    };
    let mut bag = inventory.merchant_preview();
    bag.take_from_slot(slot, 1).map_err(|_| INVALID_ITEM)?;
    let remaining = bag.get_item_at(slot).map_or(0, Item::stack_size);
    keeper.next_care.insert(request.type_id, now + CARE_PAUSE);
    let effect = Effect::Care { slot: request.slot, remaining, type_id: request.type_id, care };
    Ok((bag.take_final_slots(), pet, effect))
}

impl Active {
    /// The item is paid. The pet was hurt or died in the meantime, so the gain
    /// counts from its present health.
    pub(super) fn treat(&mut self, care: Care, full: u32) {
        if self.hp == 0 {
            return;
        }
        match care {
            Care::Heal(gain) => {
                self.hp = self.healed(gain, full);
            },
            Care::Cure(points) => {
                for state in self.body.curable(&points) {
                    self.body.status.bad_status.cure(state);
                }
            },
            Care::Revive(_) => {},
        }
    }

    /// A zombie state turns the gain into harm.
    fn healed(&self, gain: u32, full: u32) -> u32 {
        self.hp.saturating_add_signed(self.body.status.bad_status.resolve_hp_potion_delta(gain)).min(full)
    }

    fn tell(&self, clients: &Watchers, message: impl Fn() -> EntityBarsUpdate) {
        for (client, _) in self.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
            client.send(message());
        }
    }

    /// New health and states for everybody who sees the pet.
    fn show_health(&mut self, clients: &Watchers) {
        let unique_id = self.object.unique_id;
        if self.hp != self.body.shown_hp {
            let healed = self.hp > self.body.shown_hp;
            let source = if healed { EntityBarUpdateSource::Potion } else { EntityBarUpdateSource::Damage };
            self.tell(clients, || EntityBarsUpdate::hp(unique_id, source, self.hp));
            self.body.shown_hp = self.hp;
        }
        let states = &self.body.status.bad_status;
        let effects = states.bitmask_u32();
        if effects != self.body.shown_states {
            let source = EntityBarUpdateSource::Damage;
            let updates = || EntityBarUpdates::status(effects, &states.active_levels());
            self.tell(clients, || EntityBarsUpdate { unique_id, source, updates: updates() });
            self.body.shown_states = effects;
        }
    }

    /// The attack of a monster on this pet.
    fn struck_by(&mut self, attacker: &AttackerItem, reference: &EntityReference, instance: u32, clients: &Watchers) {
        let Some(skill) = Attack::find_attack_for_monster(*attacker.object) else { return };
        let hits = hits_on_companion(attacker.object, skill, attacker.monster, attacker.status, &self.object, &self.body.status);
        let mut landed = false;
        let damage: Vec<_> = hits
            .iter()
            .map(|hit| {
                if hit.is_blocked {
                    return SkillPartDamage::Block;
                }
                let kind = if hit.is_crit { DamageKind::Critical } else { DamageKind::Standard };
                let alive = self.hp > 0;
                let amount = if alive { hit.amount } else { 0 };
                landed |= alive;
                self.hp = self.hp.saturating_sub(amount);
                let value = DamageValue::new(kind, amount);
                if alive && self.hp == 0 { SkillPartDamage::KillingBlow(value) } else { SkillPartDamage::Default(value) }
            })
            .collect();
        if landed {
            self.body.status.bad_status.on_damage_received();
        }
        if landed && self.hp > 0 {
            roll_and_apply_debuffs(skill, None, attacker.object.unique_id, &mut self.body.status);
        }
        let target = self.object.unique_id;
        let damage_instances = damage.len().clamp(1, u8::MAX as usize) as u8;
        let content = DamageContent { damage_instances, entities: vec![PerEntityDamage { target, damage }] };
        let kind = ActionType::Attack { damage: content };
        let message = PerformActionUpdate::success(skill.ref_id, attacker.object.unique_id, target, instance, kind);
        for (client, view) in self.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
            // Both sides of the attack must be known.
            if view.entities_in_radius.contains(reference) {
                client.send(message.clone());
            }
        }
    }
}

type Watchers<'w, 's> = Query<'w, 's, (&'static Client, &'static Visibility), Without<Recovery>>;

#[derive(QueryData)]
#[query_data(mutable)]
pub(super) struct Attacker {
    object: &'static GameEntity,
    position: &'static Position,
    health: &'static Health,
    monster: &'static Monster,
    status: Option<&'static ActiveStatusEffects>,
    receiver: &'static DamageReceiver,
    goal: &'static GoalTracker,
    stroll: Option<&'static RandomStroll>,
    queue: &'static mut AgentStateQueue,
    idle: Has<Idle>,
    moving: Has<Moving>,
}

impl AttackerItem<'_, '_> {
    /// Whether the pet is the reason why this monster fights its owner, and
    /// stands close enough. Then the monster turns to the pet.
    fn turns_to(&self, active: &Active, prey: EntityReference, owner: Entity) -> bool {
        let dealt = active.fight.dealt.get(&prey.0).copied().unwrap_or(0);
        let reach = Attack::find_attack_for_monster(*self.object)
            .map(|skill| AttackSkill::get_range_for_attack(skill, None) + SPARE_RANGE);
        *self.object == prey.1
            && !self.health.is_dead()
            && self.stroll.is_none_or(|stroll| !stroll.returning)
            && self.goal.attack_target() == Some(owner)
            && dealt.saturating_mul(2) > self.receiver.total_damage_of(active.owner.unique_id)
            && !is_town(self.position.location().region())
            && !is_town(active.position.location().region())
            && reach.is_some_and(|reach| flat(self.position.position(), active.position.position()) <= reach)
    }
}

/// What to store for a pet whose owner leaves, or None if it is stored already.
pub(super) fn last_health(active: &Active, full: u32, pending: Option<&Change>) -> Option<LastHealth> {
    let Some(change) = pending else { return (active.body.stored != active.hp).then(|| active.hp.into()) };
    let treated = match change.effect {
        // A body stays a body, whatever is on its way.
        Effect::Care { care: Care::Heal(gain), .. } if active.hp > 0 => active.healed(gain, full),
        _ => active.hp,
    };
    Some(LastHealth::after(active.hp, change.landed.clone(), treated))
}

/// Runs after everything else in the frame, because the owner is gone in the
/// next one. No other system could store the health then.
pub(super) fn depart(
    mut leaving: MessageReader<ClientDisconnectedEvent>,
    mut companions: ResMut<Companions>,
    pending: Res<Pending>,
    owners: Query<(&Player, &PetKeeper)>,
    (mut writes, tasks, pool): (ResMut<ProgressionWrites>, Res<TaskCreator>, Res<DbPool>),
) {
    for event in leaving.read() {
        let (Some(active), Ok((player, keeper))) = (companions.get_mut(event.0, Kind::Attack), owners.get(event.0)) else {
            continue;
        };
        let full = keeper.get(active.pet).map_or(active.hp, Pet::full_hp);
        let mut waiting = pending.0.iter().filter(|change| change.player == event.0).peekable();
        // The answer to a change was lost, so the database alone knows the health.
        if waiting.peek().is_none() && keeper.locked && active.hp > 0 {
            continue;
        }
        let change = waiting.find(|change| change.pet.id == active.pet);
        if let Some(hp) = last_health(active, full, change) {
            store::save_hp(&mut writes, &tasks, &pool, player, active.pet, hp);
            active.body.stored = active.hp;
        }
    }
}

pub(super) fn suffer(
    mut companions: ResMut<Companions>,
    mut owners: Query<(Collector, Has<Recovery>)>,
    mut monsters: Query<Attacker, (With<Monster>, Without<Dead>)>,
    facing: Query<Entity, With<FacingPet>>,
    clients: Watchers,
    (ids, time): (Res<ActionIdCounter>, Res<Time>),
    (mut writes, tasks, pool): (ResMut<ProgressionWrites>, Res<TaskCreator>, Res<DbPool>),
    mut commands: Commands,
) {
    let now = time.elapsed();
    let mut turned = HashSet::new();
    for (&(entity, _), active) in companions.of_kind(Kind::Attack) {
        let Ok((mut owner, recovering)) = owners.get_mut(entity) else { continue };
        let present = !recovering
            && owner.player.character.state == SpawningState::Finished
            && !active.hidden
            && active.viewers.contains(&entity);
        if !present {
            // States end with a teleport. They are not stored either.
            active.body.status.bad_status.clear_all();
        } else if active.hp > 0 && !active.ending {
            let outcome = active.body.status.bad_status.tick(time.delta().as_millis() as u32);
            active.hp = active.hp.saturating_sub(outcome.dot_damage);
            if let Some(prey) = active.fight.prey.filter(|_| active.hp > 0) {
                if let Ok(mut attacker) = monsters.get_mut(prey.0) {
                    if attacker.turns_to(active, prey, entity) {
                        turned.insert(prey.0);
                        if attacker.moving && !facing.contains(prey.0) {
                            attacker.queue.push(Transition::force(AgentState::Idle));
                        }
                        let stunned = attacker.status.is_some_and(ActiveStatusEffects::is_action_blocked);
                        if attacker.idle && !stunned && now >= active.body.next_strike {
                            if let Some(skill) = Attack::find_attack_for_monster(*attacker.object) {
                                active.body.next_strike = now + pause(skill);
                                active.struck_by(&attacker, &prey, ids.next(), &clients);
                            }
                        }
                    }
                }
            }
        }
        if present {
            if active.hp == 0 && active.body.died.is_none() {
                active.body.status.bad_status.clear_all();
                active.body.died = Some(now);
                active.show_health(&clients);
                (active.destination, active.fight) = (None, Default::default());
                for (client, _) in active.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
                    client.send(EntityUpdateState::life(active.object.unique_id, AliveState::Dead));
                }
            } else {
                active.show_health(&clients);
            }
        }
        let Some(keeper) = owner.keeper.as_deref_mut() else { continue };
        let gone = active.body.died.is_some_and(|died| now >= died + CORPSE_TIME);
        // A change that is on its way still refers to the pet in the world.
        active.ending |= present && gone && !keeper.locked;
        if !keeper.locked {
            if let Some(pet) = keeper.get_mut(active.pet) {
                pet.hp = active.hp;
            }
        }
        active.body.since_save += time.delta();
        if active.body.stored == active.hp {
            continue;
        }
        // The health from before a paid kit must not replace the healed one.
        if keeper.locked && active.hp > 0 {
            continue;
        }
        // The database must not call a wounded pet healthy, even after a crash.
        let healthy = keeper.get(active.pet).is_some_and(|pet| active.body.stored >= pet.full_hp());
        if healthy || active.hp == 0 || active.ending || !present || active.body.since_save >= SAVE_PAUSE {
            store::save_hp(&mut writes, &tasks, &pool, owner.player, active.pet, active.hp.into());
            (active.body.stored, active.body.since_save) = (active.hp, Duration::ZERO);
        }
    }
    for monster in turned.iter().filter(|&&monster| !facing.contains(monster)) {
        commands.entity(*monster).try_insert(FacingPet);
    }
    for monster in facing.iter().filter(|monster| !turned.contains(monster)) {
        commands.entity(monster).try_remove::<FacingPet>();
    }
}
