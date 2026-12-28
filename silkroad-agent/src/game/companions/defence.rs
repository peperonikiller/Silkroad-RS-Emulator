//! Companions have world IDs but are not player entities. Resolve a monster's
//! existing swing here so a pet never creates extra swings or player deaths.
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
use silkroad_game_base::AttackSkill;
use silkroad_protocol::combat::{
    ActionType, DamageContent, DamageKind, DamageValue, PerEntityDamage, PerformActionUpdate, SkillPartDamage,
};
use silkroad_protocol::world::{AliveState, EntityBarUpdateSource, EntityBarsUpdate, EntityUpdateState};

#[derive(SystemParam)]
pub(crate) struct PetDefence<'w, 's> {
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

    /// Local threat policy. A wolf trading blows with this monster can tank it.
    /// If it disengages or the bag is locked the original target takes the hit.
    pub fn retaliate(&mut self, event: &DamageReceiveEvent, owner: &Player) -> bool {
        let (Some(active), Some(writes), Some(tasks), Some(pool)) =
            (&mut self.active, &mut self.writes, &self.tasks, &self.pool)
        else {
            return false;
        };
        let entity = event.target.0;
        let Some(active) = active.fighter(entity) else {
            return false;
        };
        if active.ending
            || active.hidden
            || active.lost
            || !active.viewers.contains(&entity)
            || active.fight.prey != Some(event.source)
            || active.fight.engaged != Some(event.source)
            || event.hits.is_empty()
        {
            return false;
        }
        let Ok((monster, position)) = self.monsters.get(event.source.0) else {
            return false;
        };
        let skill = event.attack.skill;
        if apart(position, &active.position) > AttackSkill::get_range_for_attack(skill, None) + 15.0
        {
            return false;
        }
        let Ok(mut keeper) = self.keepers.get_mut(entity) else {
            return false;
        };
        if keeper.locked {
            return false;
        }
        let Some(pet) = keeper.get_mut(active.pet) else {
            return false;
        };
        if pet.hp == 0 || pet.hunger == 0 {
            return false;
        }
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
            pet.hp = pet.hp.saturating_sub(hit.amount);
            let value = DamageValue::new(kind, hit.amount);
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
            store::save(writes, tasks, pool, owner, pet);
            if pet.hp > 0 && self.settings.as_ref().is_some_and(|settings| settings.systems.pet_extras) {
                active.body.suffer_from(skill, event.source.1.unique_id);
            }
        }
        let action = ActionType::Attack {
            damage: DamageContent {
                damage_instances: damage.len() as u8,
                entities: vec![PerEntityDamage { target: uid, damage }],
            },
        };
        let packet = PerformActionUpdate::success(
            skill.ref_id,
            event.source.1.unique_id,
            uid,
            event.attack.instance,
            action,
        );
        for client in active
            .viewers
            .iter()
            .filter_map(|&viewer| self.clients.get(viewer).ok())
        {
            client.send(packet.clone());
        }
        show_health(active, pet.hp, EntityBarUpdateSource::Damage, |viewer| self.clients.get(viewer).ok());
        true
    }
}

impl PetDefence<'_, '_> {
    /// What is left of a hit after a fellow pet took its part for its master.
    pub fn share(&mut self, owner: Entity, player: &Player, amount: u32, magical: bool) -> u32 {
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
