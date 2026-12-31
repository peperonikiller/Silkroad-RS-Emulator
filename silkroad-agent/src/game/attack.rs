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
use silkroad_protocol::inventory::{InventoryOperationResponseData, InventoryOperationResult};

pub struct Attack;

#[path = "monster_support.rs"]
pub(crate) mod monster_support;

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

    /// The off-hand is empty or holds too little of the right ammunition.
    /// A shield or other ammunition there stays where the player put it.
    pub(crate) fn wants_reload(self, bag: &PlayerInventory) -> bool {
        self.ammo.is_some_and(|(kind, count)| {
            bag.get_equipment_item(EquipmentSlot::SecondaryWeapon)
                .is_none_or(|item| item.reference.common.type_id == kind && item.stack_size() < count)
        })
    }

    /// Put the next stack from the bag into the off-hand with an ordinary move.
    /// The item that was `used` comes first, then the lowest slot. A rest that is
    /// too small for this attack changes places with the new stack.
    pub(crate) fn reload(self, bag: &mut PlayerInventory, used: Option<&Item>) -> Option<InventoryOperationResult> {
        let (kind, count) = self.ammo?;
        if !self.wants_reload(bag) || bag.busy() || bag.exchange_held || bag.market_held {
            return None;
        }
        let hand = MainInventorySlot::Equipment(EquipmentSlot::SecondaryWeapon);
        let empty = bag.get_item_at(hand).is_none();
        let (source, amount) = bag
            .items()
            // 00D986B0 knows the raw slots 17 to 119 as bag cells.
            .filter(|(slot, item)| {
                matches!(slot, MainInventorySlot::Bag(_)) && slot.as_raw() <= 119
                    && item.reference.common.type_id == kind
            })
            .filter(|(_, item)| item.stack_size() >= if empty { 1 } else { count })
            .min_by_key(|(slot, item)| {
                let other = used.is_none_or(|used| used.reference.common.ref_id != item.reference.common.ref_id);
                (item.stack_size() < count, other, slot.as_raw())
            })
            .map(|(slot, item)| (slot, item.stack_size()))?;
        bag.move_item(source, hand, amount).ok()?;
        Some(InventoryOperationResult::Success(InventoryOperationResponseData::move_item(
            source.as_raw(),
            hand.as_raw(),
            amount,
        )))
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

    /// The plain blow of a monster, the first in its list.
    pub(crate) fn find_attack_for_monster(monster: GameEntity) -> Option<&'static RefSkillData> {
        Self::attacks_of_monster(monster).next()
    }

    /// The next blow of a monster, with the chances of `usage_chance`.
    pub(crate) fn roll_attack_for_monster(
        monster: GameEntity,
        mut ready: impl FnMut(&RefSkillData) -> bool,
        support: Option<&ActiveStatusEffects>,
    ) -> Option<&'static RefSkillData> {
        // Pandora (26873) has a single attack with chance 0 and uses it all the same.
        let no_chances = !Self::attacks_of_monster(monster).any(|skill| skill.usage_chance > 0);
        let blows: Vec<_> = Self::skills_of_monster(monster).filter(|skill| {
            (skill.usage_chance > 0 || no_chances && Self::damaging(skill)) && ready(skill) && (Self::damaging(skill)
                || support.is_some_and(|status| monster_support::available(skill, status)))
        }).collect();
        let total = blows.iter().map(|skill| u32::from(skill.usage_chance)).sum();
        let roll = if total > 0 { rand::random_range(0..total) } else { 0 };
        choose_blow(&blows, roll)
    }

    fn attacks_of_monster(monster: GameEntity) -> impl Iterator<Item = &'static RefSkillData> {
        Self::skills_of_monster(monster).filter(|skill| Self::damaging(skill))
    }

    fn damaging(skill: &RefSkillData) -> bool {
        skill.directed_damage().is_some() || skill.params.iter().any(|p| matches!(p, SkillParam::Attack { .. }))
    }

    fn skills_of_monster(monster: GameEntity) -> impl Iterator<Item = &'static RefSkillData> {
        let skills = WorldData::characters().find_id(monster.ref_id).map_or(&[][..], |def| &def.skills);
        skills.iter().filter_map(|id| WorldData::skills().find_id(*id))
    }
}

/// Takes the blow at `roll`, a number below the sum of all chances. Each blow has as many numbers
/// as its chance, so one with chance 0 never comes. Without any chance it is the first.
fn choose_blow<'a>(blows: &[&'a RefSkillData], mut roll: u32) -> Option<&'a RefSkillData> {
    for skill in blows {
        let chance = u32::from(skill.usage_chance);
        if roll < chance {
            return Some(skill);
        }
        roll -= chance;
    }
    blows.first().copied()
}

#[test]
fn a_monster_uses_all_its_blows_with_their_chances() {
    let blow = |ref_id, usage_chance| {
        let mut skill = crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, vec![]);
        (skill.ref_id, skill.usage_chance) = (ref_id, usage_chance);
        skill
    };
    let skills = [blow(1, 80), blow(2, 0), blow(3, 20)];
    let blows: Vec<_> = skills.iter().collect();
    let mut seen = [0; 4];
    for roll in 0..100 {
        seen[choose_blow(&blows, roll).unwrap().ref_id as usize] += 1;
    }
    assert_eq!(seen, [0, 80, 0, 20]);
    let quiet = [blow(1, 0), blow(2, 0)];
    assert_eq!(choose_blow(&quiet.iter().collect::<Vec<_>>(), 0).unwrap().ref_id, 1);
    assert!(choose_blow(&[], 0).is_none());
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
