use crate::comp::inventory::PlayerInventory;
use bevy::prelude::Entity;
use crate::comp::{status::ActiveStatusEffects, GameEntity, Health, Mana};
use crate::world::WorldData;
use silkroad_data::skilldata::{RefSkillData, SkillParam};
use silkroad_definitions::type_id::{
    ObjectConsumable, ObjectEquippable, ObjectItem, ObjectType, ObjectWeaponType, TypeId,
};
use silkroad_game_base::{AttackSkill, AttackSkillError, EquipmentSlot, Item, ItemTypeData, MainInventorySlot};
use silkroad_protocol::combat::PerformActionError as Error;

pub struct Attack;

/// A player, as the rule below sees one.
#[derive(Clone, Copy)]
pub(crate) struct Fighter {
    pub id: Entity,
    /// 0 without free PvP, otherwise the team of `FreePvpRequest`.
    pub team: u8,
    pub in_town: bool,
    /// Both are on different sides of one open contest. Set by `opposing`.
    pub opponent: bool,
    /// Taken to an arena. Free PvP counts for nothing there.
    pub contestant: bool,
}

/// This team fights everyone, also its own members (client 00A0D860).
const EVERYONE: u8 = 5;

/// Gate for every attack, hostile skill, debuff and area effect. `None` is
/// anything but a player. Players harm each other only while both have free
/// PvP on, or are opponents in an open contest, and both are outside towns. Members of one team are allies. Nobody
/// harms themself, not even in the team that fights its own members. For anybody
/// in an arena match only the match decides.
pub(crate) fn hostile_action_allowed(source: Option<Fighter>, target: Option<Fighter>) -> bool {
    let (Some(source), Some(target)) = (source, target) else { return true };
    source.id != target.id
        && ((!source.contestant
            && !target.contestant
            && source.team != 0
            && target.team != 0
            && (source.team != target.team || source.team == EVERYONE))
            || (source.opponent && target.opponent))
        && !source.in_town
        && !target.in_town
}

#[cfg(test)]
#[path = "attack_tests.rs"]
mod tests;

/// The two weapon columns and repeated weapon reqi parameters each describe
/// alternatives. A shield requirement is independent of the main hand.
pub(crate) fn check_hands(skill: &RefSkillData, bag: &PlayerInventory) -> Result<(), Error> {
    let weapon = bag.weapon();
    let mut columns = skill
        .weapon_requirements
        .iter()
        .flatten()
        .copied()
        .filter(|w| *w != ObjectWeaponType::None)
        .peekable();
    let matches_weapon = |kind| {
        weapon.is_some_and(|w| {
            w.reference.common.type_id
                == ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Weapon(kind))).type_id()
        })
    };
    let mut required = columns.peek().is_some();
    if required && !columns.any(matches_weapon) {
        return Err(Error::InvalidWeapon);
    }
    // Unarmed basic attacks cannot turn into attacks with a newly equipped weapon.
    if skill.ref_id == 1 && weapon.is_some() {
        return Err(Error::InvalidWeapon);
    }
    let mut alternatives = skill
        .params
        .iter()
        .filter_map(|p| match p {
            SkillParam::RequiredItem(ObjectEquippable::Weapon(kind)) => Some(*kind),
            _ => None,
        })
        .peekable();
    if alternatives.peek().is_some() {
        required = true;
        if !alternatives.any(matches_weapon) {
            return Err(Error::InvalidWeapon);
        }
    }
    if required && weapon.is_some_and(Item::broken) {
        return Err(Error::WeaponBroken);
    }
    for p in &skill.params {
        if let SkillParam::RequiredItem(shield @ ObjectEquippable::Shield(_)) = *p {
            let kind = ObjectType::Item(ObjectItem::Equippable(shield)).type_id();
            let held = bag
                .get_equipment_item(EquipmentSlot::SecondaryWeapon)
                .filter(|item| item.reference.common.type_id == kind)
                .ok_or(Error::InvalidWeapon)?;
            if held.broken() {
                return Err(Error::WeaponBroken);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) struct Cost {
    hp: u32,
    mp: u32,
    ammo: Option<(TypeId, u16)>,
}

impl Cost {
    pub(crate) fn for_attack(skill: &RefSkillData, player: bool) -> Self {
        let ammo = if player {
            skill.params.iter().find_map(|p| match *p {
                SkillParam::ConsumeItem {
                    kind: kind @ ObjectConsumable::Ammo(_),
                    amount,
                } if amount > 0 => Some((
                    ObjectType::Item(ObjectItem::Consumable(kind)).type_id(),
                    u16::from(amount),
                )),
                _ => None,
            })
        } else {
            None
        };
        Self {
            hp: skill.consumed_hp,
            mp: skill.consumed_mp,
            ammo,
        }
    }

    /// The MP after everything that makes skills cheaper for this fighter.
    pub(crate) fn reduced(mut self, status: Option<&ActiveStatusEffects>, skill: &RefSkillData) -> Self {
        if let Some(status) = status {
            self.mp = super::toggles::mp_cost(status, skill, self.mp);
        }
        self
    }

    pub(crate) fn uses_ammo(self) -> bool {
        self.ammo.is_some()
    }

    pub(crate) fn check(self, hp: &Health, mp: Option<&Mana>, bag: Option<&PlayerInventory>) -> Result<(), Error> {
        if let Some((kind, count)) = self.ammo {
            let equipped = bag.and_then(|b| b.get_equipment_item(EquipmentSlot::SecondaryWeapon));
            if !equipped.is_some_and(|item| {
                item.reference.common.type_id == kind
                    && matches!(item.type_data, ItemTypeData::Consumable { amount } if amount >= count)
            }) {
                return Err(Error::InsufficientAmmunition);
            }
        }
        if hp.current_health <= self.hp {
            return Err(Error::InsufficientHP);
        }
        if mp.map_or(0, |m| m.current_mana) < self.mp {
            return Err(Error::InsufficientMP);
        }
        Ok(())
    }

    /// Recheck on release, then do the only fallible mutation before spending
    /// either vital. The reported count is the absolute total in slot seven.
    pub(crate) fn pay(
        self,
        hp: &mut Health,
        mp: Option<&mut Mana>,
        bag: Option<&mut PlayerInventory>,
    ) -> Result<Option<u16>, Error> {
        self.check(hp, mp.as_deref(), bag.as_deref())?;
        let remaining = if let Some((_, amount)) = self.ammo {
            let bag = bag.ok_or(Error::InsufficientAmmunition)?;
            let slot = MainInventorySlot::Equipment(EquipmentSlot::SecondaryWeapon);
            bag.take_from_slot(slot, amount)
                .map_err(|_| Error::InsufficientAmmunition)?;
            Some(bag.get_item_at(slot).map_or(0, Item::stack_size))
        } else {
            None
        };
        if self.mp > 0 {
            if let Some(mana) = mp {
                mana.spend(self.mp);
            }
        }
        if self.hp > 0 {
            hp.reduce(self.hp);
        }
        Ok(remaining)
    }
}

impl Attack {
    pub(crate) fn find_attack_for_player(
        inventory: &PlayerInventory,
    ) -> Result<&'static RefSkillData, AttackSkillError> {
        let weapon = inventory.get_equipment_item(EquipmentSlot::Weapon);
        AttackSkill::get_attack_skill(WorldData::skills(), weapon)
    }

    pub(crate) fn find_attack_for_monster(monster: GameEntity) -> Option<&'static RefSkillData> {
        WorldData::characters().find_id(monster.ref_id).and_then(|def| {
            def.skills
                .iter()
                .filter(|id| **id != 0)
                .filter_map(|id| WorldData::skills().find_id(*id))
                .find(|skill| {
                    skill.directed_damage().is_some()
                        || skill
                            .params
                            .iter()
                            .any(|p| matches!(p, silkroad_data::skilldata::SkillParam::Attack { .. }))
                })
        })
    }
}

#[test]
fn players_fight_only_as_free_pvp_opponents_outside_towns() {
    let mut world = bevy::prelude::World::new();
    let ids = [world.spawn_empty().id(), world.spawn_empty().id()];
    let at = |who: usize, team, in_town| Some(Fighter { id: ids[who], team, in_town, opponent: false, contestant: false });
    for player in [at(0, 0, false), at(0, 1, false), at(0, 5, true)] {
        assert!(hostile_action_allowed(player, None));
        assert!(hostile_action_allowed(None, player));
    }
    assert!(hostile_action_allowed(None, None));
    for a in 0..=5 {
        for b in 0..=5 {
            let expected = a != 0 && b != 0 && (a != b || a == 5);
            assert_eq!(hostile_action_allowed(at(0, a, false), at(1, b, false)), expected, "{a} {b}");
            for (here, there) in [(true, false), (false, true), (true, true)] {
                assert!(!hostile_action_allowed(at(0, a, here), at(1, b, there)), "{a} {b}");
            }
        }
        assert!(!hostile_action_allowed(at(0, a, false), at(0, a, false)), "{a} against themself");
    }
}

#[test]
fn contest_opponents_fight_outside_towns_only() {
    let mut world = bevy::prelude::World::new();
    let ids = [world.spawn_empty().id(), world.spawn_empty().id()];
    let at = |who: usize, in_town, opponent| Some(Fighter { id: ids[who], team: 0, in_town, opponent, contestant: false });
    assert!(hostile_action_allowed(at(0, false, true), at(1, false, true)));
    assert!(!hostile_action_allowed(at(0, false, true), at(1, false, false)));
    assert!(!hostile_action_allowed(at(0, true, true), at(1, false, true)));
    assert!(!hostile_action_allowed(at(0, false, true), at(1, true, true)));
    assert!(!hostile_action_allowed(at(0, false, true), at(0, false, true)));
}
