//! Combat pets have a targetable position. Their owning scroll remains the
//! authority for HP and persistence. Only the companion system replicates them.
use super::{
    store,
    world::{apart, Active, Companions},
    Kind, PetKeeper,
};
use crate::agent::system::hit_pet;
use crate::comp::{monster::Monster, net::Client, player::Player, pos::Position};
use crate::event::DamageReceiveEvent;
use crate::config::GameConfig;
use crate::ext::DbPool;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use bevy::{ecs::system::SystemParam, prelude::*};
use crate::comp::{GameEntity, Health};
use silkroad_protocol::combat::{
    DamageKind, DamageValue, PerEntityDamage, SkillPartDamage,
};
use silkroad_protocol::world::{AliveState, EntityBarUpdateSource, EntityBarsUpdate, EntityUpdateState};

#[derive(Component)]
pub(crate) struct CombatPet(pub Entity);

/// Do not add Player, Monster or a second damage receiver. The ordinary AI
/// follows this position and only monster strikes can hit this body.
pub(super) fn bodies(
    mut commands: Commands,
    companions: Res<Companions>,
    owners: Query<(&PetKeeper, &Position), (With<Player>, Without<CombatPet>)>,
    mut bodies: Query<(Entity, &CombatPet, &GameEntity, &mut Position, &mut Health)>,
) {
    let mut present = std::collections::HashMap::new();
    for (&(owner, kind), active) in &companions.0 {
        if !kind.fights() || active.ending || active.lost || active.hidden || active.farewell
            || !active.viewers.contains(&owner) { continue; }
        let Ok((keeper, pos)) = owners.get(owner) else { continue };
        let Some(pet) = keeper.get(active.pet) else { continue };
        if pet.hp == 0 || pet.hunger == 0 || pet.expired() || pos.copy_number() != active.position.copy_number()
            || crate::world::monster_data::is_town(active.position.location().region()) { continue; }
        present.insert((owner, active.object.unique_id), (active, pet));
    }
    for (entity, body, id, mut pos, mut hp) in &mut bodies {
        if let Some((active, pet)) = present.remove(&(body.0, id.unique_id)) {
            *pos = active.position;
            hp.current_health = pet.hp;
            hp.max_health = pet.full_hp();
        } else {
            commands.entity(entity).try_despawn();
        }
    }
    for ((owner, _), (active, pet)) in present {
        commands.spawn((CombatPet(owner), active.object, active.position,
            Health { current_health: pet.hp, max_health: pet.full_hp(), change: None }));
    }
}

#[derive(SystemParam)]
pub(crate) struct PetDefence<'w, 's> {
    pub(in crate::game) bodies: Query<'w, 's, (&'static CombatPet, &'static GameEntity, &'static Position)>,
    active: Option<ResMut<'w, Companions>>,
    keepers: Query<'w, 's, &'static mut PetKeeper>,
    monsters: Query<'w, 's, (&'static Monster, &'static Position)>,
    clients: Query<'w, 's, &'static Client>,
    writes: Option<ResMut<'w, ProgressionWrites>>,
    tasks: Option<Res<'w, TaskCreator>>,
    pool: Option<Res<'w, DbPool>>,
    settings: Option<Res<'w, GameConfig>>,
}

impl PetDefence<'_, '_> {
    /// Fellow pets fight players like their masters. Attack pets never do.
    pub(in crate::game) fn may_strike_players(&self, owner: Entity, uid: u32) -> bool {
        self.active.as_deref().is_some_and(|pets| pets.is_fellow(owner, uid))
    }

    pub(in crate::game) fn charge_in_range(&self, owner: Entity, from: &Position, end: silkroad_game_base::GlobalLocation) -> bool {
        self.active.as_deref().is_none_or(|pets| pets.tether_limit(owner, from, end).is_none())
    }

    pub(in crate::game) fn push_in_range(&self, owner: Entity, from: &Position, end: silkroad_game_base::GlobalLocation) -> bool {
        !self.settings.as_deref().is_some_and(|game| game.disabled_regions.contains(&end.region().id()))
            && !crate::world::monster_data::is_town(end.region())
            && self.charge_in_range(owner, from, end)
    }

    pub fn strike(&mut self, event: &DamageReceiveEvent, entity: Entity, owner: &Player) -> Option<PerEntityDamage> {
        let active = self.active.as_mut()?.fighter(entity)?;
        let (writes, tasks, pool) = (self.writes.as_mut()?, self.tasks.as_ref()?, self.pool.as_ref()?);
        if active.object != event.target.1 || active.ending || active.hidden || active.lost
            || active.farewell || !active.viewers.contains(&entity) || event.hits.is_empty() {
            return None;
        }
        let (monster, position) = self.monsters.get(event.source.0).ok()?;
        if position.copy_number() != active.position.copy_number() || !apart(position, &active.position).is_finite() {
            return None;
        }
        let skill = event.attack.skill;
        let mut keeper = self.keepers.get_mut(entity).ok()?;
        if keeper.locked { return None; }
        let pet = keeper.get_mut(active.pet)?;
        if pet.hp == 0 || pet.hunger == 0 { return None; }
        let percent = if event.target == event.primary { 100 } else {
            crate::agent::area::Area::from_params(&skill.params)?.multiplier
        };
        let previous = pet.hp;
        let uid = active.object.unique_id;
        let mut damage = Vec::new();
        for _ in &event.hits {
            let hit = match &pet.fellow {
                Some(_) => super::fellow::battle::suffered(&event.source.1, monster, skill, pet, active),
                None => hit_pet(&event.source.1, monster, skill, &active.object),
            };
            if hit.is_blocked {
                damage.push(SkillPartDamage::Block);
                continue;
            }
            let kind = if hit.is_crit {
                DamageKind::Critical
            } else {
                DamageKind::Standard
            };
            let amount = (u64::from(hit.amount) * u64::from(percent) / 100) as u32;
            pet.hp = pet.hp.saturating_sub(amount);
            let value = DamageValue::new(kind, amount);
            if pet.hp == 0 {
                damage.push(SkillPartDamage::KillingBlow(value));
                break;
            }
            damage.push(SkillPartDamage::Default(value));
        }
        if pet.hp != previous {
            if self.settings.as_ref().is_some_and(|cfg| cfg.fellow_local_rates) {
                super::fellow::gear::wear(uid, pet, false, self.clients.get(entity).ok());
            }
            super::fellow::growth::mourn(pet, self.settings.as_ref().map_or(0, |cfg| cfg.death_experience_loss));
            store::save(writes, tasks, pool, owner, pet);
            if pet.hp > 0 && self.settings.as_ref().is_some_and(|settings| settings.systems.pet_extras) {
                active.body.suffer_from(skill, event.source.1.unique_id);
            }
        }
        show_health(active, pet.hp, EntityBarUpdateSource::Damage, |viewer| self.clients.get(viewer).ok());
        Some(PerEntityDamage { target: uid, damage })
    }
}

impl PetDefence<'_, '_> {
    /// What is left of a hit after a fellow pet took its part for its master.
    pub fn share(&mut self, source: Entity, owner: Entity, player: &Player, amount: u32, magical: bool) -> u32 {
        // As for a player, only a monster costs experience.
        let cost = if self.monsters.contains(source) { self.settings.as_ref().map_or(0, |cfg| cfg.death_experience_loss) } else { 0 };
        let (Some(active), Some(writes), Some(tasks), Some(pool)) =
            (&mut self.active, &mut self.writes, &self.tasks, &self.pool)
        else {
            return amount;
        };
        let Some(active) = active.get_mut(owner, Kind::Fellow) else { return amount };
        let Ok(mut keeper) = self.keepers.get_mut(owner) else { return amount };
        if keeper.locked || active.ending || active.hidden || active.lost || !active.viewers.contains(&owner) {
            return amount;
        }
        let Some(pet) = keeper.get_mut(active.pet).filter(|pet| pet.hp > 0) else { return amount };
        let taken = active.fellow.guarded(amount, magical);
        if taken > 0 {
            pet.hp = pet.hp.saturating_sub(taken);
            super::fellow::growth::mourn(pet, cost);
            store::save(writes, tasks, pool, player, pet);
            show_health(active, pet.hp, EntityBarUpdateSource::Damage, |viewer| self.clients.get(viewer).ok());
        }
        amount - taken
    }
}

/// Health for everybody who sees the pet. Without any it dies here, whatever
/// the cause was: it leaves the world and its scroll waits for a revival item.
pub(super) fn show_health<'c>(
    active: &mut Active, hp: u32, source: EntityBarUpdateSource, client: impl Fn(Entity) -> Option<&'c Client>,
) {
    let uid = active.object.unique_id;
    active.ending |= hp == 0;
    for client in active.viewers.iter().filter_map(|&viewer| client(viewer)) {
        client.send(EntityBarsUpdate::hp(uid, source, hp));
        if hp == 0 {
            client.send(EntityUpdateState::life(uid, AliveState::Dead));
        }
    }
}
