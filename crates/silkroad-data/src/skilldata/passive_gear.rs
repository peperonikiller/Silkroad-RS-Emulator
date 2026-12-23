use super::{ObjectEquippable, ObjectWeaponType, RefSkillData, SkillParam};
use silkroad_definitions::{
    inventory::EquipmentSlot,
    type_id::{ObjectClothingPart, TypeId},
};

/// Precomputed once per passive rank, shared by the agent and skill window.
/// A gear match only describes eligibility. The agent calculates the bonuses.
#[derive(Default)]
pub struct PassiveGear {
    items: Vec<ObjectEquippable>,
    essential: bool,
}

impl PassiveGear {
    pub fn for_skill(skill: &RefSkillData) -> Self {
        let mut gear = Self::default();
        for p in &skill.params {
            match p {
                SkillParam::RequiredItem(item) => gear.items.push(*item),
                SkillParam::Extension { tag, .. } if tag == "reqn" => gear.essential = true,
                _ => {},
            }
        }
        // 1.696 checks explicit reqi rows first. The weapon columns are
        // alternatives for ranks without an explicit list.
        if gear.items.is_empty() {
            gear.essential = false;
            for &weapon in skill.weapon_requirements.iter().flatten() {
                if weapon != ObjectWeaponType::None {
                    gear.items.push(ObjectEquippable::Weapon(weapon));
                }
            }
        }
        gear
    }

    pub fn items(&self) -> &[ObjectEquippable] {
        &self.items
    }

    pub fn essential(&self) -> bool {
        self.essential
    }

    /// Supply only intact equipment, never items in the backpack.
    pub fn matches(&self, equipped: impl Fn(EquipmentSlot) -> Option<TypeId>) -> bool {
        use EquipmentSlot::*;
        let matches_item = |item: &ObjectEquippable| {
            let (class, kind) = item.type_value();
            match *item {
                ObjectEquippable::Weapon(_) => equipped(Weapon) == Some(TypeId(3, 1, class, kind)),
                ObjectEquippable::Shield(_) => equipped(SecondaryWeapon) == Some(TypeId(3, 1, class, kind)),
                ObjectEquippable::Clothing(_, part) => {
                    // Local rule for wildcard robe/light armor conditions.
                    // Require at least one usable piece and no other armor class.
                    let mut found = false;
                    for slot in [HeadArmor, ChestArmor, ShoulderArmor, WristArmor, LegArmor, FootArmor] {
                        if let Some(TypeId(3, 1, worn, piece)) = equipped(slot) {
                            if worn != class {
                                return false;
                            }
                            found |= part == ObjectClothingPart::Any || piece == kind;
                        }
                    }
                    found
                },
                _ => false,
            }
        };
        if self.essential {
            self.items.iter().all(matches_item)
        } else {
            self.items.is_empty() || self.items.iter().any(matches_item)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_definitions::type_id::{ObjectClothingType, ObjectRace};

    #[test]
    fn passive_equipment_invalid_rows_do_not_become_unrestricted() {
        let row = vec!["0"; 69].join("\t");
        let key = u32::from_be_bytes(*b"reqi");
        assert!(row[..100].parse::<RefSkillData>().is_err());
        for tail in ["6", "6\t271", "4\tinvalid", "9\t8"] {
            assert!(format!("{row}\t{key}\t{tail}").parse::<RefSkillData>().is_err());
        }
        let valid = format!("{row}\t{key}\t6\t7").parse::<RefSkillData>().unwrap();
        let gear = PassiveGear::for_skill(&valid);
        assert!(!gear.matches(|_| None));
        assert!(gear.matches(|_| Some(TypeId(3, 1, 6, 7))));
    }

    #[test]
    fn passive_equipment_secondary_slot_requires_shield_not_ammo() {
        let gear = PassiveGear {
            items: vec![ObjectEquippable::Shield(ObjectRace::Chinese)],
            essential: false,
        };
        assert!(!gear.matches(|_| None));
        assert!(!gear.matches(|_| Some(TypeId(3, 3, 4, 1))));
        assert!(!gear.matches(|_| Some(TypeId(3, 1, 4, 2))));
        assert!(gear.matches(|slot| (slot == EquipmentSlot::SecondaryWeapon).then_some(TypeId(3, 1, 4, 1))));
    }

    #[test]
    fn passive_equipment_alternatives_and_essential_items() {
        use EquipmentSlot::*;
        let mut gear = PassiveGear {
            items: vec![
                ObjectEquippable::Weapon(ObjectWeaponType::Sword),
                ObjectEquippable::Weapon(ObjectWeaponType::Blade),
            ],
            essential: false,
        };
        for kind in [2, 3] {
            assert!(gear.matches(|slot| (slot == Weapon).then_some(TypeId(3, 1, 6, kind))));
        }
        assert!(!gear.matches(|_| Some(TypeId(3, 1, 6, 6))));
        gear.items = vec![
            ObjectEquippable::Weapon(ObjectWeaponType::ClericRod),
            ObjectEquippable::Clothing(ObjectClothingType::Robe, ObjectClothingPart::Any),
        ];
        gear.essential = true;
        let rod = Some(TypeId(3, 1, 6, 15));
        let robe = Some(TypeId(3, 1, 9, 3));
        for (weapon, chest, feet, expected) in [
            (rod, None, None, false),
            (None, robe, None, false),
            (rod, robe, None, true),
            (rod, robe, Some(TypeId(3, 1, 10, 6)), false),
        ] {
            assert_eq!(
                gear.matches(|slot| match slot {
                    ChestArmor => chest,
                    FootArmor => feet,
                    Weapon => weapon,
                    _ => None,
                }),
                expected
            );
        }
    }
}
