//! Equipment checks for player inventory moves. Validate both destinations
//! before mutating either slot or adding to the persistence change stream.
use crate::comp::mastery::MasteryKnowledge;
use silkroad_data::{common::RefOrigin, itemdata::RefBiologicalType};
use silkroad_definitions::inventory::EquipmentSlot;
use silkroad_definitions::type_id::{
    ObjectClothingType, ObjectConsumable, ObjectConsumableAmmo, ObjectEquippable, ObjectItem, ObjectRace, ObjectType,
    ObjectWeaponType,
};
use silkroad_game_base::{
    item_type_matches_equipment_slot, item_type_matches_race, Inventory, Item, MainInventorySlot, Race,
};
use silkroad_protocol::inventory::{AdditionalMove, InventoryOperationError as Error, InventoryOperationResponseData};

#[derive(Clone, Copy)]
pub(super) struct Wearer<'a> {
    pub level: u8,
    pub race: Race,
    pub female: Option<bool>,
    masteries: Option<&'a MasteryKnowledge>,
}

impl<'a> Wearer<'a> {
    pub(super) fn from_model(level: u8, race: Race, model: &str, masteries: Option<&'a MasteryKnowledge>) -> Self {
        let female = if model.contains("_WOMAN_") {
            Some(true)
        } else if model.contains("_MAN_") {
            Some(false)
        } else {
            None
        };
        Self {
            level,
            race,
            female,
            masteries,
        }
    }

    fn accepts(self, item: &Item, slot: EquipmentSlot) -> Result<ObjectType, Error> {
        let kind = item_kind(item).ok_or(Error::EquipItemErr)?;
        if slot == super::devil::SLOT && !super::devil::active(item) {
            return Err(Error::EquipItemErr);
        }
        if !item_type_matches_equipment_slot(slot, kind) {
            return Err(Error::EquipItemErr);
        }
        // The type of avatar clothes does not name a race, their data does.
        let foreign = matches!(kind, ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Avatar(_))))
            && match item.reference.common.country {
                RefOrigin::Chinese => self.race != Race::Chinese,
                RefOrigin::European => self.race != Race::European,
                RefOrigin::General => false,
            };
        if foreign || !item_type_matches_race(self.race, kind) {
            return Err(Error::DifferentRegion);
        }
        let level_of = |id| self.masteries.and_then(|known| known.level_of(id)).unwrap_or(0);
        if !item.reference.equip_requirements.met_by(self.level, level_of) {
            return Err(Error::TooLowLevel);
        }
        match item.reference.biological_type {
            RefBiologicalType::Male if self.female != Some(false) => return Err(Error::DifferentSex),
            RefBiologicalType::Female if self.female != Some(true) => return Err(Error::DifferentSex),
            _ => {},
        }
        if item.broken() {
            return Err(Error::BrokenEquipment);
        }
        Ok(kind)
    }
}

fn item_kind(item: &Item) -> Option<ObjectType> {
    ObjectType::from_type_id(&item.reference.common.type_id)
}

// Shields can be worn alone. Ammunition always needs its matching weapon.
fn compatible(weapon: Option<ObjectType>, secondary: ObjectType) -> bool {
    if weapon.is_none() {
        return matches!(secondary, ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Shield(_))));
    }
    let Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Weapon(kind)))) = weapon else {
        return false;
    };
    use ObjectWeaponType::*;
    match secondary {
        ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Shield(ObjectRace::Chinese))) => {
            matches!(kind, Sword | Blade)
        },
        ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Shield(ObjectRace::European))) => {
            matches!(kind, OneHandSword | WarlockStaff | ClericRod)
        },
        ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Ammo(ObjectConsumableAmmo::Arrows))) => kind == Bow,
        ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Ammo(ObjectConsumableAmmo::Bolts))) => {
            kind == Crossbow
        },
        _ => false,
    }
}

fn cloth(kind: ObjectClothingType) -> bool {
    matches!(kind, ObjectClothingType::Garment | ObjectClothingType::Robe)
}

fn check_destination(
    inventory: &Inventory,
    slot: MainInventorySlot,
    incoming: Option<&Item>,
    wearer: Wearer,
) -> Result<(), Error> {
    let MainInventorySlot::Equipment(slot) = slot else {
        return Ok(());
    };
    let kind = incoming.map(|item| wearer.accepts(item, slot)).transpose()?;
    // A weapon never fits the off-hand and vice versa. If the other slot
    // changes in the same swap, its own slot check will reject that move.
    match (slot, kind) {
        (EquipmentSlot::Weapon, weapon) => {
            if let Some(secondary) = inventory.get_equipment_item(EquipmentSlot::SecondaryWeapon) {
                if !item_kind(secondary).is_some_and(|s| compatible(weapon, s)) {
                    return Err(Error::EquipItemErr);
                }
            }
        },
        (EquipmentSlot::SecondaryWeapon, Some(secondary)) => {
            let weapon = inventory.weapon().map(|item| item_kind(item).ok_or(Error::EquipItemErr)).transpose()?;
            if !compatible(weapon, secondary) {
                return Err(Error::EquipItemErr);
            }
        },
        (_, Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Clothing(incoming, _))))) => {
            for (other_slot, piece) in inventory.equipment_items() {
                if other_slot == slot {
                    continue;
                }
                if let Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Clothing(other, _)))) =
                    item_kind(piece)
                {
                    if cloth(other) != cloth(incoming) {
                        return Err(Error::IncompatibleArmor);
                    }
                }
            }
        },
        _ => {},
    }
    Ok(())
}

pub(super) fn move_player_item(
    inventory: &mut Inventory,
    wearer: Wearer,
    source: MainInventorySlot,
    target: MainInventorySlot,
    amount: u16,
) -> Result<u16, Error> {
    if source == target {
        return Err(Error::InvalidTarget);
    }
    let outgoing = inventory.get_item_at(source).ok_or(Error::InvalidTarget)?;
    let existing = inventory.get_item_at(target);
    check_destination(inventory, target, Some(outgoing), wearer)?;
    // An occupied off-hand swaps even identical ammunition stacks.
    // An empty bag destination still allows unloading an invalid pairing.
    check_destination(inventory, source, existing, wearer)?;
    let amount = match (source, target) {
        (MainInventorySlot::Bag(_), MainInventorySlot::Bag(_)) => amount,
        _ => amount.max(1),
    };
    inventory.move_item(source, target, amount).map_err(|_| Error::InvalidTarget)
}

/// Plan the complete client receipt on a disposable inventory. A failed
/// second move (for instance, a full bag) discards the entire draft.
pub(super) fn plan_move(
    inventory: &mut Inventory,
    wearer: Wearer,
    source: MainInventorySlot,
    target: MainInventorySlot,
    amount: u16,
) -> Result<InventoryOperationResponseData, Error> {
    use MainInventorySlot::{Bag, Equipment};
    // The avatar window has operations of its own, see `avatars::change`.
    // So does the one for job equipment, see `jobs::gear::change`.
    if [source, target].into_iter().any(|slot| slot.is_job() || super::avatars::cell(slot).is_some()) {
        return Err(Error::InvalidTarget);
    }
    // A weapon change that stows the off-hand moves one weapon regardless
    // of the wire count. Validate the original request before either path.
    if amount > inventory.get_item_at(source).ok_or(Error::InvalidTarget)?.stack_size() {
        return Err(Error::InvalidTarget);
    }
    let offhand = Equipment(EquipmentSlot::SecondaryWeapon);
    let weapon_bag = match (source, target) {
        (Equipment(EquipmentSlot::Weapon), bag @ Bag(_)) | (bag @ Bag(_), Equipment(EquipmentSlot::Weapon)) => {
            Some(bag)
        },
        _ => None,
    };
    // An explicit attempt to equip the wrong shield/ammo still fails.
    // Only a main-hand change can put the old off-hand back in the bag.
    let mut stow = None;
    if let (Some(bag), Some(held)) = (weapon_bag, inventory.get_item_at(offhand)) {
        let incoming = inventory
            .get_item_at(bag)
            .map(|item| wearer.accepts(item, EquipmentSlot::Weapon))
            .transpose()?;
        let kind = item_kind(held).ok_or(Error::EquipItemErr)?;
        if !item_type_matches_equipment_slot(EquipmentSlot::SecondaryWeapon, kind) {
            return Err(Error::EquipItemErr);
        }
        if !compatible(incoming, kind) {
            stow = Some(held.stack_size());
        }
    }
    let mut additional = Vec::new();
    let moved = if let Some(count) = stow {
        // The only equipment destination in this pair was checked above.
        // Keep the original rows (including rolls) and move them in wire order.
        inventory
            .move_item(source, target, 1)
            .map_err(|_| Error::InvalidTarget)?;
        // Native 00D986B0 recognizes only positions 17 through 119 as bag cells.
        let free = inventory
            .empty_slot()
            .filter(|s| s.as_raw() <= 119)
            .ok_or(Error::InventoryFull)?;
        inventory
            .move_item(offhand, free, count)
            .map_err(|_| Error::InvalidTarget)?;
        additional.push(AdditionalMove::Slots {
            source: offhand.as_raw(),
            target: free.as_raw(),
            amount: count,
        });
        1
    } else {
        move_player_item(inventory, wearer, source, target, amount)?
    };
    Ok(InventoryOperationResponseData::UpdateSlots {
        source_slot: source.as_raw(),
        target_slot: target.as_raw(),
        amount: moved,
        additional,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::inventory::PlayerInventory;
    use crate::comp::player::StatPoints;
    use crate::game::combat_stats::compute_player_combat_stats;
    use silkroad_game_base::{ChangeTracked, ItemTypeData, Stats};

    #[test]
    fn equipment_source_count_is_checked_before_moving_in_either_direction() {
        let mut sword = crate::game::spend_item::ticket(71, "TEST_SWORD", 1);
        let mut reference = sword.reference.clone();
        reference.common.type_id = silkroad_definitions::TypeId(3, 1, 6, 2);
        reference.max_stack_size = 1;
        sword.reference = Box::leak(Box::new(reference));
        sword.type_data = ItemTypeData::Equipment {
            upgrade_level: 0,
            durability: None,
        };
        let who = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
        let mut inv = Inventory::new(18);
        inv.set_item(slot(17), sword).unwrap();
        for (from, to, valid) in [(17, 6, 0), (6, 17, 1)] {
            let _ = inv.changes();
            for count in [2, u16::MAX] {
                assert!(matches!(
                    plan_move(&mut inv, who, slot(from), slot(to), count),
                    Err(Error::InvalidTarget)
                ));
                assert!(inv.changes().is_empty());
                assert!(inv.get_item_at(slot(from)).is_some());
                assert!(inv.get_item_at(slot(to)).is_none());
            }
            assert!(matches!(
                plan_move(&mut inv, who, slot(from), slot(to), valid),
                Ok(InventoryOperationResponseData::UpdateSlots { amount: 1, .. })
            ));
            assert!(inv.get_item_at(slot(from)).is_none());
            assert!(inv.get_item_at(slot(to)).is_some());
        }
    }

    #[test]
    fn offhand_matrix_includes_both_regions() {
        use ObjectWeaponType::*;
        let arrow = ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Ammo(
            ObjectConsumableAmmo::Arrows,
        )));
        let bolt = ObjectType::Item(ObjectItem::Consumable(ObjectConsumable::Ammo(
            ObjectConsumableAmmo::Bolts,
        )));
        let shield = |race| ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Shield(race)));
        for kind in [
            Sword,
            Blade,
            Spear,
            Glavie,
            Bow,
            OneHandSword,
            TwoHandSword,
            Axe,
            WarlockStaff,
            Staff,
            Crossbow,
            Dagger,
            Harp,
            ClericRod,
        ] {
            let weapon = Some(ObjectType::Item(ObjectItem::Equippable(ObjectEquippable::Weapon(kind))));
            assert_eq!(compatible(weapon, arrow), kind == Bow);
            assert_eq!(compatible(weapon, bolt), kind == Crossbow);
            assert_eq!(
                compatible(weapon, shield(ObjectRace::Chinese)),
                matches!(kind, Sword | Blade)
            );
            assert_eq!(
                compatible(weapon, shield(ObjectRace::European)),
                matches!(kind, OneHandSword | WarlockStaff | ClericRod)
            );
        }
        assert!(compatible(Option::None, shield(ObjectRace::Chinese)));
        assert!(compatible(Option::None, shield(ObjectRace::European)));
        assert!(!compatible(Option::None, arrow));
        assert!(!compatible(Option::None, bolt));
    }

    fn slot(n: u8) -> MainInventorySlot {
        MainInventorySlot::from_raw(n).unwrap()
    }

    fn stats(inv: &PlayerInventory) -> (u32, u16, u16) {
        let points = StatPoints::new(Stats::new_preallocated(40, 40), 0);
        let values = compute_player_combat_stats(40, &points, Some(inv), None, None);
        (
            values.display_phy_atk_max(),
            values.display_phy_def(),
            values.display_mag_def(),
        )
    }

    fn rejected(inv: &mut PlayerInventory, who: Wearer, from: u8, to: u8, reason: Error) {
        let snapshot = |inv: &Inventory| {
            let mut rows: Vec<_> = inv
                .items()
                .map(|(s, i)| {
                    (
                        s.as_raw(),
                        i.reference.common.ref_id,
                        i.stack_size(),
                        i.variance,
                        i.upgrade_level(),
                        i.durability(),
                    )
                })
                .collect();
            rows.sort();
            rows
        };
        let before = (snapshot(inv), stats(inv));
        let _ = inv.changes();
        let err = move_player_item(inv, who, slot(from), slot(to), 1).unwrap_err();
        assert_eq!(
            std::mem::discriminant(&err),
            std::mem::discriminant(&reason),
            "{from} -> {to} produced {err:?}"
        );
        assert_eq!((snapshot(inv), stats(inv)), before);
        assert!(inv.changes().is_empty());
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_equipment_bonus_fields_match_1696() {
        let items = crate::world::packed_test_items();
        let at = |i| 31u64 << (5 * i);
        let close = |a: f32, b: f32| assert!((a - b).abs() < 0.0001, "{a} != {b}");
        let shield = items.find_id(251).unwrap();
        let block = shield.bonuses(at(3), 0);
        close(block.block, 20.);
        close(block.physical_defense, 2.);
        close(block.magical_defense, 3.2);
        let defense = shield.bonuses(at(4) | at(5), 0);
        close(defense.block, 10.);
        close(defense.physical_defense, 2.5);
        close(defense.magical_defense, 4.);
        let cloth = items.find_id(905).unwrap().bonuses(at(1) | at(3) | at(5), 0);
        close(cloth.physical_defense, 12.7);
        close(cloth.magical_defense, 22.2);
        close(cloth.physical_reinforce, 76.);
        close(cloth.magical_reinforce, 132.);
        close(cloth.parry, 16.);

        let sword = items.find_id(71).unwrap().bonuses(at(1) | at(4) | (16u64 << 30), 2);
        assert_eq!(sword.physical_attack, [21., 23.]);
        assert_eq!(sword.magical_attack, [38., 42.]);
        assert_eq!(sword.physical_attack_reinforce, [322., 366.]);
        close(sword.hit, 24.);
        close(sword.critical, 9.);

        // The low bits of a ring affect absorption. Both slots contribute independently.
        let ring = items.find_id(5742).unwrap();
        let points = StatPoints::new(Stats::new_preallocated(40, 40), 0);
        let compute = |inv: &PlayerInventory| compute_player_combat_stats(40, &points, Some(inv), None, None);
        let mut inv = PlayerInventory::for_test(30);
        for (position, variance) in [(11, at(0)), (12, at(1)), (7, at(3))] {
            let item = Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: if position == 7 { shield } else { ring },
                type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
                variance: Some(variance),
            };
            inv.put_item_at(slot(position), item).unwrap();
        }
        let stats = compute(&inv);
        close(stats.phy_abs, 2.7);
        close(stats.mag_abs, 2.7);
        close(stats.block_ratio, 20.);
        close(stats.phy_def, 40. * 0.190 + 2.);
        assert!(inv.set_durability(slot(7), 0));
        let broken = compute(&inv);
        close(broken.block_ratio, 0.);
        close(broken.phy_def, 40. * 0.190);
        inv.remove_from_slot(slot(11)).unwrap();
        let remaining = compute(&inv);
        close(remaining.phy_abs, 1.2);
        close(remaining.mag_abs, 1.5);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_european_armor_requires_one_listed_mastery_in_both_swap_directions() {
        let items = crate::world::packed_test_items();
        let mut inv = PlayerInventory::for_test(49);
        for (pos, id) in [(1, 11459), (17, 11588), (18, 11840), (19, 12092)] {
            let piece = Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: items.find_id(id).unwrap(),
                type_data: ItemTypeData::Equipment {
                    upgrade_level: 2,
                    durability: None,
                },
                variance: Some(27),
            };
            inv.put_item_at(slot(pos), piece).unwrap();
        }
        let base = Wearer::from_model(110, Race::European, "CHAR_EU_MAN_TEST", None);
        let equip = |inv: &mut Inventory, wearer, from, to| {
            move_player_item(inv, wearer, slot(from), slot(to), 1).unwrap();
        };
        // Untrained characters may take off and re-equip their level-zero starter armor.
        equip(&mut inv, base, 1, 20);
        equip(&mut inv, base, 20, 1);
        rejected(&mut inv, base, 17, 1, Error::TooLowLevel);
        let rogue = MasteryKnowledge::new(&[(513, 12), (515, 13)]);
        let trained = Wearer { masteries: Some(&rogue), ..base };
        rejected(&mut inv, trained, 17, 1, Error::TooLowLevel);
        rejected(&mut inv, trained, 1, 17, Error::TooLowLevel);
        equip(&mut inv, trained, 18, 1);
        rejected(&mut inv, trained, 19, 1, Error::TooLowLevel);
        let cleric = MasteryKnowledge::new(&[(518, 13)]);
        equip(&mut inv, Wearer { masteries: Some(&cleric), ..base }, 19, 1);
        assert_eq!(inv.get_item_at(slot(1)).unwrap().reference.common.ref_id, 12092);
        let warrior = MasteryKnowledge::new(&[(513, 13)]);
        equip(&mut inv, Wearer { masteries: Some(&warrior), ..base }, 1, 17);
        assert_eq!(inv.get_item_at(slot(1)).unwrap().reference.common.ref_id, 11588);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn equipment_followups_preserve_gear_and_stow_full_ammunition() {
        let items = crate::world::packed_test_items();
        let piece = |id| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: items.find_id(id).unwrap(),
            type_data: if id == 62 {
                ItemTypeData::Consumable { amount: 20 }
            } else {
                ItemTypeData::Equipment {
                    upgrade_level: 3,
                    durability: None,
                }
            },
            variance: Some(27),
        };
        let who = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
        let fixture = |size| {
            let mut inv = Inventory::new(size);
            for (s, id) in [(6, 71), (7, 251), (17, 215)] {
                inv.set_item(slot(s), piece(id)).unwrap();
            }
            inv
        };
        let id = |inv: &Inventory, n| inv.get_item_at(slot(n)).map(|i| i.reference.common.ref_id);
        let rows = |reply| match reply {
            InventoryOperationResponseData::UpdateSlots { additional, .. } => additional,
            _ => panic!("expected move receipt"),
        };
        let live = fixture(18);
        assert!(matches!(
            plan_move(&mut live.preview(), who, slot(17), slot(6), 1),
            Err(Error::InventoryFull)
        ));
        assert_eq!([6, 7, 17].map(|n| id(&live, n)), [Some(71), Some(251), Some(215)]);
        let mut inv = fixture(21);
        inv.set_item(slot(18), piece(62)).unwrap();
        inv.set_item(slot(19), piece(107)).unwrap();
        // The bow would displace the shield. Reject before either can move.
        let _ = inv.changes();
        assert!(matches!(
            plan_move(&mut inv, who, slot(17), slot(6), 2),
            Err(Error::InvalidTarget)
        ));
        assert!(inv.changes().is_empty());
        assert_eq!([6, 7, 17, 20].map(|n| id(&inv, n)), [Some(71), Some(251), Some(215), None]);
        assert!(matches!(
            plan_move(&mut inv, who, slot(18), slot(7), 20),
            Err(Error::EquipItemErr)
        ));
        assert!(rows(plan_move(&mut inv, who, slot(19), slot(6), 1).unwrap()).is_empty());
        assert_eq!(id(&inv, 7), Some(251));
        assert_eq!(
            rows(plan_move(&mut inv, who, slot(17), slot(6), 1).unwrap()),
            [AdditionalMove::Slots {
                source: 7,
                target: 20,
                amount: 1
            }]
        );
        assert_eq!(
            [6, 7, 17, 20].map(|n| id(&inv, n)),
            [Some(215), None, Some(107), Some(251)]
        );
        assert!(rows(plan_move(&mut inv, who, slot(18), slot(7), 20).unwrap()).is_empty());
        assert_eq!(
            rows(plan_move(&mut inv, who, slot(6), slot(19), 1).unwrap()),
            [AdditionalMove::Slots {
                source: 7,
                target: 18,
                amount: 20
            }]
        );
        assert_eq!(
            [6, 7, 18, 19].map(|n| id(&inv, n)),
            [Some(71), None, Some(62), Some(215)]
        );
        assert_eq!(inv.get_item_at(slot(18)).unwrap().stack_size(), 20);

        let eu = Wearer::from_model(40, Race::European, "CHAR_EU_MAN_TEST", None);
        let mut inv = Inventory::new(20);
        for (s, id) in [(6, 10775), (7, 10738), (17, 10739)] {
            inv.set_item(slot(s), piece(id)).unwrap();
        }
        assert_eq!(
            rows(plan_move(&mut inv, eu, slot(17), slot(6), 1).unwrap()),
            [AdditionalMove::Slots {
                source: 7,
                target: 18,
                amount: 1
            }]
        );
        assert_eq!(
            [6, 7, 17, 18].map(|n| id(&inv, n)),
            [Some(10739), None, Some(10775), Some(10738)]
        );
        // Only the weapon needs a free slot. With the bag now full, equipping
        // a bow into the empty hand frees exactly one cell for the shield.
        let mut remove = fixture(19);
        assert!(rows(plan_move(&mut remove, who, slot(6), slot(18), 1).unwrap()).is_empty());
        assert_eq!([6, 7, 17, 18].map(|n| id(&remove, n)), [None, Some(251), Some(215), Some(71)]);
        assert!(remove.empty_slot().is_none());
        assert_eq!(
            rows(plan_move(&mut remove, who, slot(17), slot(6), 1).unwrap()),
            [AdditionalMove::Slots { source: 7, target: 17, amount: 1 }]
        );
        assert_eq!([6, 7, 17, 18].map(|n| id(&remove, n)), [Some(215), None, Some(251), Some(71)]);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_equipment_move_rules() {
        let items = crate::world::packed_test_items();
        let piece = |id| Item {
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
            reference: items.find_id(id).unwrap(),
            type_data: if matches!(id, 62 | 10376) {
                ItemTypeData::Consumable { amount: 20 }
            } else {
                ItemTypeData::Equipment {
                    upgrade_level: 3,
                    durability: None,
                }
            },
            variance: Some(27),
        };
        let mut inv = PlayerInventory::for_test(49);
        let who = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
        for (s, id) in [
            (6, 71),
            (7, 251),
            (17, 215),
            (18, 62),
            (19, 10376),
            (20, 10775),
            (21, 3646),
            (22, 3643),
            (23, 3638),
            (24, 3641),
            (25, 3637),
            (26, 5742),
            (27, 5742),
            (28, 5814),
            (29, 107),
            (30, 290),
        ] {
            inv.put_item_at(slot(s), piece(id)).unwrap();
        }
        rejected(&mut inv, who, 17, 6, Error::EquipItemErr);
        rejected(&mut inv, who, 6, 17, Error::EquipItemErr);
        rejected(&mut inv, who, 18, 7, Error::EquipItemErr);
        rejected(&mut inv, who, 7, 18, Error::EquipItemErr);
        rejected(&mut inv, who, 19, 7, Error::DifferentRegion);
        rejected(&mut inv, who, 20, 6, Error::DifferentRegion);
        rejected(&mut inv, who, 21, 1, Error::DifferentSex);
        rejected(&mut inv, Wearer { level: 1, ..who }, 30, 0, Error::TooLowLevel);
        rejected(&mut inv, who, 17, 17, Error::InvalidTarget);
        let swap = |inv: &mut Inventory, from, to| move_player_item(inv, who, slot(from), slot(to), 1).unwrap();
        swap(&mut inv, 7, 31);
        let sword = stats(&inv);
        swap(&mut inv, 6, 32);
        let empty = stats(&inv);
        assert!(sword.0 > empty.0);
        swap(&mut inv, 31, 7);
        let shield_only = stats(&inv);
        assert_eq!(shield_only.0, empty.0);
        assert!(shield_only.1 > empty.1 && shield_only.2 > empty.2);
        swap(&mut inv, 7, 31);
        swap(&mut inv, 32, 6);
        assert_eq!(sword, stats(&inv));
        assert!(inv.set_durability(slot(6), 0));
        assert_eq!(empty, stats(&inv));
        swap(&mut inv, 6, 29);
        rejected(&mut inv, who, 29, 6, Error::BrokenEquipment);
        rejected(&mut inv, who, 6, 29, Error::BrokenEquipment);
        swap(&mut inv, 17, 6);
        swap(&mut inv, 18, 7);
        rejected(&mut inv, who, 17, 6, Error::EquipItemErr);
        rejected(&mut inv, who, 31, 7, Error::EquipItemErr);
        swap(&mut inv, 22, 1);
        rejected(&mut inv, who, 23, 4, Error::IncompatibleArmor);
        swap(&mut inv, 25, 1);
        swap(&mut inv, 24, 4);
        rejected(&mut inv, who, 1, 25, Error::IncompatibleArmor);
        swap(&mut inv, 26, 11);
        swap(&mut inv, 27, 12);
        swap(&mut inv, 11, 12);
        swap(&mut inv, 28, 10);
        rejected(&mut inv, who, 10, 11, Error::EquipItemErr);
        let mut eu = PlayerInventory::for_test(49);
        let wearer = Wearer::from_model(40, Race::European, "CHAR_EU_WOMAN_TEST", None);
        for (s, id) in [
            (6, 10733),
            (17, 10376),
            (18, 10738),
            (19, 11468),
            (20, 11459),
            (21, 10734),
        ] {
            eu.put_item_at(slot(s), piece(id)).unwrap();
        }
        move_player_item(&mut eu, wearer, slot(17), slot(7), 20).unwrap();
        rejected(&mut eu, wearer, 18, 7, Error::EquipItemErr);
        move_player_item(&mut eu, wearer, slot(7), slot(17), 20).unwrap();
        move_player_item(&mut eu, wearer, slot(21), slot(6), 1).unwrap();
        move_player_item(&mut eu, wearer, slot(18), slot(7), 1).unwrap();
        move_player_item(&mut eu, wearer, slot(6), slot(22), 1).unwrap();
        assert_eq!(eu.get_item_at(slot(7)).unwrap().reference.common.ref_id, 10738);
        move_player_item(&mut eu, wearer, slot(7), slot(18), 1).unwrap();
        move_player_item(&mut eu, wearer, slot(18), slot(7), 1).unwrap();
        move_player_item(&mut eu, wearer, slot(19), slot(1), 1).unwrap();
        rejected(&mut eu, wearer, 1, 20, Error::DifferentSex);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn paired_ring_upgrades_survive_swaps_and_shield_removal() {
        let items = crate::world::packed_test_items();
        let who = Wearer::from_model(73, Race::European, "CHAR_EU_MAN_TEST", None);
        let mut inv = PlayerInventory::for_test(49);
        for (pos, id, upgrade_level) in [(6, 10775, 3), (18, 10738, 0), (19, 14501, 1), (20, 14501, 2)] {
            let item = Item {
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
                reference: items.find_id(id).unwrap(),
                type_data: ItemTypeData::Equipment { upgrade_level, durability: None },
                variance: Some(0),
            };
            inv.put_item_at(slot(pos), item).unwrap();
        }
        let points = StatPoints::new(Stats::new_preallocated(73, 73), 0);
        let compute = |inv: &PlayerInventory| compute_player_combat_stats(73, &points, Some(inv), None, None);
        let rings = |inv: &PlayerInventory| [11, 12].map(|s| inv.get_item_at(slot(s)).unwrap().upgrade_level());
        let swap = |inv: &mut Inventory, a, b| move_player_item(inv, who, slot(a), slot(b), 1).unwrap();
        let base = compute(&inv);
        swap(&mut inv, 19, 11);
        let one = compute(&inv);
        swap(&mut inv, 20, 12);
        let both = compute(&inv);
        assert!(one.phy_abs > base.phy_abs && both.phy_abs > one.phy_abs);
        assert!(one.mag_abs > base.mag_abs && both.mag_abs > one.mag_abs);
        assert_eq!(rings(&inv), [1, 2]);
        // The official client replaces the occupied right ring from the bag.
        swap(&mut inv, 11, 19);
        swap(&mut inv, 19, 12);
        assert_eq!(inv.get_item_at(slot(19)).unwrap().upgrade_level(), 2);
        swap(&mut inv, 19, 11);
        assert_eq!(rings(&inv), [2, 1]);
        rejected(&mut inv, who, 19, 11, Error::InvalidTarget);

        swap(&mut inv, 18, 7);
        let shield = compute(&inv);
        assert!(shield.block_ratio > base.block_ratio);
        assert!(shield.phy_def > both.phy_def && shield.mag_def > both.mag_def);
        // Rust also supports swapping directly between the two worn slots.
        swap(&mut inv, 12, 11);
        assert_eq!(rings(&inv), [1, 2]);
        swap(&mut inv, 11, 12);
        assert_eq!(rings(&inv), [2, 1]);
        swap(&mut inv, 7, 18);
        let after = compute(&inv);
        assert_eq!(rings(&inv), [2, 1]);
        assert_eq!((after.phy_abs, after.mag_abs), (both.phy_abs, both.mag_abs));
        assert_eq!(after.block_ratio, base.block_ratio);
        assert_eq!((after.phy_def, after.mag_def), (both.phy_def, both.mag_def));
        assert!(inv.get_item_at(slot(7)).is_none());
        rejected(&mut inv, who, 7, 18, Error::InvalidTarget);
        assert_eq!(inv.get_item_at(slot(18)).unwrap().reference.common.ref_id, 10738);
    }

    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn broken_protector_loses_defense_but_still_occupies_the_leg_slot() {
        let items = crate::world::packed_test_items();
        let who = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
        let mut inv = PlayerInventory::for_test(49);
        for (pos, id) in [(17, 3637), (18, 3641), (19, 3643)] {
            let item = Item {
                reference: items.find_id(id).unwrap(),
                type_data: ItemTypeData::Equipment { upgrade_level: 3, durability: None },
                variance: Some(0),
                magic: [0; 11],
                advanced: 0,
                sockets: [-1; 3],
            };
            inv.put_item_at(slot(pos), item).unwrap();
        }
        let swap = |inv: &mut Inventory, from, to| {
            move_player_item(inv, who, slot(from), slot(to), 1).unwrap();
        };
        swap(&mut inv, 17, 1);
        let armor_only = stats(&inv);
        swap(&mut inv, 18, 4);
        let mixed = stats(&inv);
        assert!(mixed.1 > armor_only.1 && mixed.2 > armor_only.2);

        // A broken piece stops contributing stats, but still rules out a garment.
        let legs = slot(4);
        let full = inv.get_item_at(legs).unwrap().max_durability();
        assert!(inv.set_durability(legs, 0));
        assert_eq!(stats(&inv), armor_only);
        rejected(&mut inv, who, 19, 1, Error::IncompatibleArmor);
        rejected(&mut inv, who, 1, 19, Error::IncompatibleArmor);
        assert!(inv.set_durability(legs, full));
        assert_eq!(stats(&inv), mixed);

        assert!(inv.set_durability(legs, 0));
        swap(&mut inv, 4, 18);
        assert_eq!(stats(&inv), armor_only);
        rejected(&mut inv, who, 18, 4, Error::BrokenEquipment);
        swap(&mut inv, 19, 1);
        assert_eq!(inv.get_item_at(slot(1)).unwrap().reference.common.ref_id, 3643);
        assert_eq!(inv.get_item_at(slot(18)).unwrap().durability(), 0);
    }

    #[test]
    #[ignore = "requires local 1.696 Media.pk2"]
    fn job_suits_use_special_slot_and_only_apply_stored_bonuses_while_worn() {
        use crate::game::combat_stats::equipment_bonuses;
        use crate::world::{WorldData, BLOWFISH_KEY};
        let media = pk2_sync::sync::readonly::Pk2::open_readonly(
            std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), BLOWFISH_KEY,
        ).unwrap();
        WorldData::load_data_from(&media).unwrap();
        let who = Wearer::from_model(40, Race::Chinese, "CHAR_CH_MAN_TEST", None);
        for id in [35723, 35729] {
            let mut inv = PlayerInventory::for_test(32);
            let mut suit = Item {
                reference: WorldData::items().find_id(id).unwrap(),
                type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
                variance: Some(0), magic: [0; 11], advanced: 0, sockets: [-1; 3],
            };
            // Synthetic stored MATTR_TRADE_STR. The shop's plain suit has no magic.
            suit.magic[0] = (1u64 << 32) | 393;
            inv.set_item(slot(17), suit).unwrap();
            assert_eq!(equipment_bonuses(Some(&inv)).strength, 0);
            assert!(plan_move(&mut inv, who, slot(17), slot(1), 1).is_err());
            plan_move(&mut inv, who, slot(17), slot(8), 1).unwrap();
            assert_eq!(inv.get_item_at(slot(8)).unwrap().reference.common.ref_id, id);
            assert_eq!(equipment_bonuses(Some(&inv)).strength, 1);
            plan_move(&mut inv, who, slot(8), slot(17), 1).unwrap();
            assert_eq!(equipment_bonuses(Some(&inv)).strength, 0);
        }
    }
}
