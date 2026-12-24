//! What an attack pet suffers from after a hit: poison, stun and other states,
//! and the items that end them. `defence` deals the hits and stores the health.
//! Runs only with the `pet_extras` switch. Without it a hit leaves no state.
use super::defence::show_health;
use super::pet::{Kind, Pet};
use super::store;
use super::world::{Active, Collector, Companions};
use super::*;
use crate::comp::net::Client;
use crate::comp::status::ActiveStatusEffects;
use crate::ext::DbPool;
use crate::game::recovery::Recovery;
use crate::game::status::roll_and_apply_debuffs;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use silkroad_data::skilldata::RefSkillData;
use silkroad_game_base::{BadStatusType, SpawningState};
use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate};

/// The states that a cure item names, in the order of its parameters.
const CURABLE: [BadStatusType; 6] = [
    BadStatusType::Freezing,
    BadStatusType::Frostbite,
    BadStatusType::Burn,
    BadStatusType::ElectricShock,
    BadStatusType::Poison,
    BadStatusType::Zombie,
];

/// What a paid item does to the companion in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Care {
    /// The highest level of each curable state that ends.
    Cure([i32; 6]),
    /// Health for a transport, which has none outside of the world.
    Mend(u32),
}

#[derive(Default)]
pub(super) struct Body {
    status: ActiveStatusEffects,
    /// The states that the clients know.
    shown_states: u32,
}

impl Body {
    pub fn stunned(&self) -> bool {
        self.status.bad_status.is_action_blocked()
    }

    pub fn rooted(&self) -> bool {
        self.status.bad_status.is_movement_blocked()
    }

    /// The window of the owner opens without states.
    pub fn shown_again(&mut self) {
        self.shown_states = 0;
    }

    /// The states of a monster's skill, after a hit that the pet survived.
    pub fn suffer_from(&mut self, skill: &RefSkillData, attacker: u32) {
        self.status.bad_status.on_damage_received();
        roll_and_apply_debuffs(skill, None, attacker, &mut self.status);
    }

    /// A zombie state turns the gain into harm.
    pub fn healed(&self, hp: u32, gain: u32) -> u32 {
        hp.saturating_add_signed(self.status.bad_status.resolve_hp_potion_delta(gain))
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
    pub fn status(&mut self) -> &mut silkroad_game_base::BadStatusState {
        &mut self.status.bad_status
    }
}

/// A cure for an attack pet or a kit for a transport. None if it would do nothing.
pub(super) fn plan(active: &Active, pet: &Pet, reference: &RefItemData) -> Option<Care> {
    match (pet.kind, reference.common.type_id) {
        (Kind::Attack, TypeId(3, 3, 2, 7)) => {
            let mut points = reference.params.iter().chain(&reference.extra_params).map(|&value| value as i32);
            let points = std::array::from_fn(|_| points.next().unwrap_or(0));
            (!active.body.curable(&points).is_empty()).then_some(Care::Cure(points))
        },
        (Kind::Transport, TypeId(3, 3, 1, 4)) => {
            let [points, percent, ..] = reference.params.map(|value| value.clamp(0, i32::MAX as isize) as u64);
            let gain = points + u64::from(pet.full_hp()) * percent.min(100) / 100;
            let gain = u32::try_from(gain).ok().filter(|&gain| gain > 0)?;
            (active.health(pet) < pet.full_hp()).then_some(Care::Mend(gain))
        },
        _ => None,
    }
}

impl Active {
    /// The item is paid.
    pub(super) fn treat(&mut self, care: Care) {
        match care {
            Care::Mend(gain) => self.raid.mend(gain),
            Care::Cure(points) => {
                for state in self.body.curable(&points) {
                    self.body.status.bad_status.cure(state);
                }
            },
        }
    }
}

/// States go on, hurt and end. While a change of the pet is on its way they
/// stand still, because the change holds the health that is stored next.
pub(super) fn suffer(
    mut companions: ResMut<Companions>,
    mut owners: Query<(Collector, Has<Recovery>)>,
    clients: Query<&Client, Without<Recovery>>,
    time: Res<Time>,
    (mut writes, tasks, pool): (ResMut<ProgressionWrites>, Res<TaskCreator>, Res<DbPool>),
) {
    for (&(entity, _), active) in companions.of_kind(Kind::Attack) {
        let Ok((mut owner, recovering)) = owners.get_mut(entity) else { continue };
        let present = !recovering
            && owner.player.character.state == SpawningState::Finished
            && !active.hidden
            && active.viewers.contains(&entity);
        if !present || active.ending {
            // States end with a teleport. They are not stored either.
            active.body.status.bad_status.clear_all();
            continue;
        }
        let Some(keeper) = owner.keeper.as_deref_mut().filter(|keeper| !keeper.locked) else { continue };
        let Some(pet) = keeper.get_mut(active.pet) else { continue };
        let before = pet.hp;
        let outcome = active.body.status.bad_status.tick(time.delta().as_millis() as u32);
        pet.hp = pet.hp.saturating_sub(outcome.dot_damage);
        if pet.hp == 0 {
            active.body.status.bad_status.clear_all();
        }
        if pet.hp != before {
            store::save(&mut writes, &tasks, &pool, owner.player, pet);
        }
        // A kit can kill a zombie. That change is stored already.
        if pet.hp != before || pet.hp == 0 {
            show_health(active, pet.hp, EntityBarUpdateSource::Damage, |viewer| clients.get(viewer).ok());
        }
        let states = &active.body.status.bad_status;
        let effects = states.bitmask_u32();
        if effects != active.body.shown_states {
            let (unique_id, source) = (active.object.unique_id, EntityBarUpdateSource::Damage);
            let updates = EntityBarUpdates::status(effects, &states.active_levels());
            let message = EntityBarsUpdate { unique_id, source, updates };
            for client in active.viewers.iter().filter_map(|&viewer| clients.get(viewer).ok()) {
                client.send(message.clone());
            }
            active.body.shown_states = effects;
        }
    }
}
