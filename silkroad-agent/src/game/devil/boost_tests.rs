use super::*;
use crate::comp::{inventory::PlayerInventory, status::ActiveStatusEffects};
use crate::game::alchemy::stones::BlueBonuses;
use crate::game::devil::{self, SLOT, TAG};
use crate::world::packed_test_items;
use bevy::prelude::*;
use silkroad_game_base::{ItemTypeData, MainInventorySlot};
use silkroad_protocol::inventory::RentInfo;

const HOURS: u32 = 10_800;

fn cell(raw: u8) -> MainInventorySlot {
    MainInventorySlot::from_raw(raw).unwrap()
}

fn spirit(id: u32, upgrade_level: u8, awake_until: Option<u64>) -> Item {
    Item {
        reference: packed_test_items().find_id(id).unwrap(),
        type_data: ItemTypeData::Equipment { upgrade_level, durability: None },
        variance: awake_until.map(|end| TAG | end),
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
    }
}

/// Slot 17 has the spirit, slot 18 an extension and slot 19 two scrolls.
fn bag(item: Item) -> Inventory {
    let mut inv = devil::tests::setup();
    let mut scroll = *inv.get_item_at(cell(18)).unwrap();
    scroll.reference = packed_test_items().find_id(39738).unwrap();
    scroll.type_data = ItemTypeData::Consumable { amount: 2 };
    inv.set_item(cell(17), item).unwrap();
    inv.set_item(cell(19), scroll).unwrap();
    inv
}

fn request(target: &[u8]) -> ItemUseRequest {
    // The low four bits are flags of the item.
    let [first, a, b, c] = SCROLL.to_packed_le_bytes();
    ItemUseRequest { slot: 19, type_id: [first | 1, a, b, c], extra: target.to_vec() }
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn scroll_adds_levels_for_three_hours() {
    let time = devil::now();
    let mut inv = bag(spirit(24391, 3, Some(time + 1_000_000)));
    let before = ability(inv.get_item_at(cell(17)).unwrap()).unwrap().hp;
    let (used, update) = use_scroll(&mut inv, &request(&[17]), 110, time, |most| {
        assert_eq!(most, 7);
        5
    })
    .unwrap();
    assert!(matches!(used, ItemUseResponse::Success { slot: 19, remaining_amount: 1, .. }));
    // The bytes are checked next to the packet.
    assert_eq!(update.slot, 17);
    let lists = update.bindings.unwrap();
    assert_eq!(lists.timed.entries.iter().map(|e| (e.slot, e.packed)).collect::<Vec<_>>(), [(0, 10_800 << 32 | 5 << 16)]);
    // The word with the levels is no socket for the client.
    assert!(lists.sockets.entries.is_empty() && lists.advanced.entries.is_empty());
    let item = *inv.get_item_at(cell(17)).unwrap();
    // The own level stays. The abilities are those of +8.
    assert_eq!((item.upgrade_level(), level(&item)), (3, 8));
    assert!(ability(&item).unwrap().hp > before);
    assert_eq!(ability(&item).unwrap().hp, ability(&spirit(24391, 8, None)).unwrap().hp);
    assert_eq!(at(&item, time + 60), Some((5, HOURS - 60)));
    assert_eq!(at(&item, time + u64::from(HOURS)), None);
    assert!(binding_at(&item, time + u64::from(HOURS)).entries.is_empty());
    // The awakening time is a different one and does not change.
    assert!(matches!(devil::rent_at(&item, time), RentInfo::Second { meter_rate: 1_000_000, .. }));
    // An elixir may raise the own level meanwhile. The table ends at +10.
    let mut raised = item;
    raised.type_data = ItemTypeData::Equipment { upgrade_level: 7, durability: None };
    assert_eq!(level(&raised), 10);
    assert!(ability(&raised).is_some());
    // After the end the next scroll works again.
    let later = time + u64::from(HOURS);
    let (used, _) = use_scroll(&mut inv, &request(&[17]), 110, later, |_| 1).unwrap();
    assert!(matches!(used, ItemUseResponse::Success { remaining_amount: 0, .. }));
    assert_eq!(at(inv.get_item_at(cell(17)).unwrap(), later), Some((1, HOURS)));
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn refusals_change_nothing() {
    let time = devil::now();
    let awake = Some(time + 1_000_000);
    let mut boosted = spirit(24391, 0, awake);
    boosted.sockets[0] = stored(4, time as u32 + 5);
    let cases = [
        (spirit(24391, 0, None), vec![17], NOT_AWAKE),
        (spirit(24391, 0, Some(time)), vec![17], NOT_AWAKE),
        (spirit(24391, 10, awake), vec![17], FAILED),
        (boosted, vec![17], FAILED),
        (spirit(24393, 0, awake), vec![17], EVENT_SPIRIT),
        (spirit(24391, 0, awake), vec![], INVALID_ITEM),
        (spirit(24391, 0, awake), vec![17, 0], INVALID_ITEM),
        (spirit(24391, 0, awake), vec![18], INVALID_ITEM),
        (spirit(24391, 0, awake), vec![19], INVALID_ITEM),
        (spirit(24391, 0, awake), vec![40], INVALID_ITEM),
        (spirit(24391, 0, awake), vec![255], INVALID_ITEM),
    ];
    for (item, target, code) in cases {
        let mut inv = bag(item).preview();
        let result = use_scroll(&mut inv, &request(&target), 110, time, |_| panic!("rolled"));
        assert_eq!(result.err(), Some(code), "{target:?}");
        assert_eq!(inv.get_item_at(cell(19)).unwrap().stack_size(), 2);
        assert_eq!(inv.get_item_at(cell(17)).unwrap().sockets, item.sockets);
    }
    // A worn spirit and a request that names another kind of item.
    let mut inv = bag(spirit(24391, 0, awake));
    inv.set_item(MainInventorySlot::Equipment(SLOT), spirit(24391, 0, awake)).unwrap();
    assert_eq!(use_scroll(&mut inv, &request(&[SLOT as u8]), 110, time, |_| 1).err(), Some(INVALID_ITEM));
    let mut other = request(&[17]);
    other.type_id[3] = 16;
    assert_eq!(use_scroll(&mut inv, &other, 110, time, |_| 1).err(), Some(INVALID_ITEM));
    // A roll outside of the range cannot leave the table.
    use_scroll(&mut inv, &request(&[17]), 110, time, |_| 200).unwrap();
    assert_eq!(level(inv.get_item_at(cell(17)).unwrap()), 10);
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn every_spirit_has_all_levels_or_only_the_first() {
    devil::tests::setup();
    let data = CATALOG.get().unwrap();
    let mut fixed = Vec::new();
    for item in packed_test_items().iter().filter(|item| {
        item.common.type_id == devil::SPIRIT && item.common.id.contains("_NASRUN")
    }) {
        let id = item.common.ref_id;
        let row = |level| data.items.get(&(id, level)).map(|key| &data.abilities[key]);
        if row(0).is_none() {
            continue;
        }
        if row(1).is_none() {
            assert!((1..=HIGHEST).all(|level| row(level).is_none()), "{id}");
            fixed.push(id);
            continue;
        }
        for level in 0..HIGHEST {
            let (low, high) = (row(level).unwrap(), row(level + 1).unwrap());
            assert!(high.hp >= low.hp && high.mp >= low.mp && high.block >= low.block, "{id} {level}");
            // `expire` recognizes another level by HP and MP.
            assert!((high.hp, high.mp) != (low.hp, low.mp) || high.block == low.block, "{id} {level}");
        }
        assert!(row(HIGHEST + 1).is_none(), "{id}");
    }
    assert!(fixed.contains(&24393) && fixed.contains(&24394), "{fixed:?}");
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn bonuses_are_worked_out_again_when_the_time_is_over() {
    devil::tests::setup();
    let time = devil::now();
    let mut world = World::new();
    world.init_resource::<crate::sync::SynchronizationCollector>();
    let mut wear = |end: u64| {
        let mut item = spirit(24391, 0, Some(time + 1_000_000));
        item.sockets[0] = stored(10, end as u32);
        // Bonuses from the time when the ten levels counted.
        let mut equipment = BlueBonuses::default();
        assert!(devil::add_bonuses(&spirit(24391, 10, Some(time + 1_000_000)), &mut equipment));
        let mut inv = PlayerInventory::for_test(32);
        inv.set_item(MainInventorySlot::Equipment(SLOT), item).unwrap();
        world.spawn((inv, ActiveStatusEffects { equipment, ..default() })).id()
    };
    let (over, running) = (wear(time - 1), wear(time + 500));
    world.clear_trackers();
    let mut schedule = Schedule::default();
    schedule.add_systems(devil::expire);
    schedule.run(&mut world);
    let changed = |id: Entity| world.entity(id).get_ref::<PlayerInventory>().unwrap().is_changed();
    assert!(changed(over));
    assert!(!changed(running));
}
