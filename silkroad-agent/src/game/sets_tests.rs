use super::*;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::StatPoints;
use crate::game::combat_stats::{compute_player_combat_stats, equipment_bonuses};
use crate::world::packed_test_items;
use silkroad_data::itemdata::RefItemData;
use silkroad_game_base::{BadStatusType, ItemTypeData, MainInventorySlot, Stats};

const GROUPS: &str = "1\t2\t2\tA2\t389\t1\t1\t0\txxx\n1\t3\t2\tA4\t389\t1\t2\t0\txxx\n\
                      1\t3\t2\tA4\t390\t1\t10\t0\txxx\n0\t4\t2\tOFF\t389\t1\t9\t0\txxx";

#[test]
fn steps_and_switched_off_rows_are_parsed() {
    let row = |service, id, groups| format!("{service}\t{id}\tCODE\tname\tSN\txxx\t0\t21\t{groups}\n");
    let sets = [
        row(1, 13, "2\t0\t3\t0\t0\t0\t0\t0\t0\t0"),
        row(1, 14, "0\t0\t0\t0\t0\t0\t0\t0\t0\t0"),
        row(0, 15, "2\t0\t3\t0\t0\t0\t0\t0\t0\t0"),
        row(1, 16, "4\t0\t0\t0\t0\t0\t0\t0\t0\t0"),
    ]
    .concat();
    let catalog = Catalog::parse(&sets, GROUPS);
    let effect = |reinforce, resist| Effect { reinforce, resist };
    assert_eq!(catalog.sets.len(), 1);
    assert_eq!(catalog.sets[&13], [(2, effect(1, 0)), (4, effect(2, 10))]);
}

fn load_client() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    load(&media).unwrap();
}

fn gear(reference: &'static RefItemData, upgrade_level: u8) -> Item {
    Item {
        reference,
        type_data: ItemTypeData::Equipment { upgrade_level, durability: None },
        variance: Some(0),
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    }
}

fn slot(raw: u8) -> MainInventorySlot {
    MainInventorySlot::from_raw(raw).unwrap()
}

/// Worn slots for the pieces of a set, one item code per slot.
fn outfit(set: u8) -> Vec<(u8, &'static RefItemData)> {
    let mut pieces: Vec<(u8, &'static RefItemData)> = Vec::new();
    for item in packed_test_items().iter().filter(|i| i.combat.set_id == set) {
        let silkroad_definitions::TypeId(3, 1, class, part) = item.common.type_id else {
            panic!("{} is not equipment", item.common.id);
        };
        let slots: &[u8] = match (class, part) {
            (1..=3 | 9..=11, 1..=6) => &[[0, 2, 1, 4, 3, 5][usize::from(part) - 1]],
            (5 | 12, 1) => &[9],
            (5 | 12, 2) => &[10],
            (5 | 12, 3) => &[11, 12],
            (6, _) => &[6],
            (4, _) => &[7],
            other => panic!("{} has kind {other:?}", item.common.id),
        };
        for &raw in slots {
            if !pieces.iter().any(|(used, _)| *used == raw) {
                pieces.push((raw, item));
            }
        }
    }
    pieces.sort_by_key(|(raw, _)| *raw);
    pieces
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn every_set_of_the_client_has_its_steps() {
    load_client();
    let expected = |set: u8, count: usize| -> (u8, u16) {
        match (set, count) {
            (13..=24, 2 | 3) => (1, 0),
            (13..=24, 4 | 5) => (1, 10),
            (13..=24, 6) => (2, 10),
            (26..=37, 2 | 3) => (1, 0),
            (26..=37, 4 | 5) => (2, 10),
            (26..=37, 6) => (4, 10),
            (25, 2 | 3) => (1, 0),
            (25, 4) | (38, 2 | 3) => (2, 0),
            (38, 4) => (4, 0),
            _ => (0, 0),
        }
    };
    let highest = packed_test_items().iter().map(|i| i.combat.set_id).max();
    assert_eq!(highest, Some(42));
    for set in 1..=42 {
        let pieces = outfit(set);
        let full = match set {
            1..=24 | 26..=37 => 6,
            25 | 38 => 4,
            _ => 1,
        };
        assert_eq!(pieces.len(), full, "set {set}");
        let mut inv = Inventory::new(32);
        for (count, &(raw, item)) in pieces.iter().enumerate() {
            assert_eq!(item.combat.set_id, set);
            inv.put_item_at(slot(raw), gear(item, 3)).unwrap();
            let worn = Worn::of(&inv);
            let (reinforce, resist) = expected(set, count + 1);
            assert_eq!(
                (worn.reinforce(&gear(item, 3)), worn.resist()),
                (reinforce, resist),
                "set {set} with {} pieces",
                count + 1
            );
        }
    }
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn set_changes_the_real_stats_while_it_is_complete() {
    load_client();
    let points = StatPoints::new(Stats::new_preallocated(101, 101), 0);
    let compute = |inv: &PlayerInventory| {
        let s = compute_player_combat_stats(101, &points, Some(inv), None, None);
        // The order of the pieces changes the last digits.
        [s.phy_def, s.mag_def, s.parry_rate].map(|value| (value * 10.).round() as i64)
    };
    let resist = |inv: &PlayerInventory| equipment_bonuses(Some(inv)).duration(BadStatusType::Stun, 10_000);
    let wear = |level: u8, pieces: &[(u8, &'static RefItemData)]| {
        let mut inv = PlayerInventory::for_test(49);
        for &(raw, item) in pieces {
            inv.put_item_at(slot(raw), gear(item, level)).unwrap();
        }
        inv
    };
    let pieces = outfit(26);
    // The same six pieces without a set, at the level that the set reaches.
    let plain: Vec<(u8, &'static RefItemData)> = pieces
        .iter()
        .map(|&(raw, item)| {
            let mut copy = item.clone();
            copy.combat.set_id = 0;
            (raw, &*Box::leak(Box::new(copy)))
        })
        .collect();
    let mut inv = wear(3, &pieces);
    assert_eq!(compute(&inv), compute(&wear(7, &plain)));
    assert_eq!(resist(&inv), 9_000);
    assert_eq!(resist(&wear(7, &plain)), 10_000);
    // The level of the items themselves never changes.
    assert!(inv.equipment_items().all(|(_, item)| item.upgrade_level() == 3));

    // A broken piece still counts for the others and gives nothing itself.
    let boots = slot(5);
    let full = inv.get_item_at(boots).unwrap().max_durability();
    assert!(inv.set_durability(boots, 0));
    assert_eq!(compute(&inv), compute(&wear(7, &plain[..5])));
    assert!(inv.set_durability(boots, full));
    assert_eq!(compute(&inv), compute(&wear(7, &plain)));

    // Taken off into the bag, three pieces are left without resistance.
    for (from, to) in [(5, 17), (4, 18), (3, 19)] {
        inv.move_item(slot(from), slot(to), 1).unwrap();
    }
    assert_eq!(compute(&inv), compute(&wear(4, &plain[..3])));
    assert_eq!(resist(&inv), 10_000);

    // A second set only helps its own pieces.
    let mut mixed = wear(0, &pieces);
    let rings = outfit(25);
    for &(raw, item) in &rings[..2] {
        mixed.put_item_at(slot(raw), gear(item, 0)).unwrap();
    }
    let worn = Worn::of(&mixed);
    assert_eq!(
        (worn.reinforce(&gear(pieces[0].1, 0)), worn.reinforce(&gear(rings[0].1, 0))),
        (4, 1)
    );
    assert_eq!(worn.reinforce(&gear(plain[0].1, 0)), 0);
}
