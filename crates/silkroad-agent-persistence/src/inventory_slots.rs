//! Public character records and both clients use the 1.696 equipment layout.
//! Only persisted character_items rows retain the older layout (special at 12).
//! Bag positions, hotbar numbers and storage chest positions do not rotate.

pub(crate) const fn client_slot(slot: u8) -> u8 {
    match slot {
        8..=11 => slot + 1,
        12 => 8,
        _ => slot,
    }
}

/// Convert an inventory position to a character_items.slot before a database write.
pub const fn storage_slot(slot: u8) -> u8 {
    match slot {
        9..=12 => slot - 1,
        8 => 12,
        _ => slot,
    }
}

#[test]
fn equipment_positions_round_trip() {
    // Special, earring, necklace, left ring, right ring.
    assert_eq!([8, 9, 10, 11, 12].map(storage_slot), [12, 8, 9, 10, 11]);
    assert_eq!([8, 9, 10, 11, 12].map(client_slot), [9, 10, 11, 12, 8]);
    for slot in 0..=255 {
        assert_eq!(storage_slot(client_slot(slot)), slot);
        assert_eq!(client_slot(storage_slot(slot)), slot);
        if !(8..=12).contains(&slot) {
            assert_eq!(storage_slot(slot), slot);
        }
    }
}
