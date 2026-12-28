//! The Dimensional Desert, an open field behind gate 357. See docs/systems/closed-places.md.
use silkroad_definitions::Region;

/// The lowest level of the links 357 and 358 and of the world INS_DIMENSIONAL_DESERT_FIELD.
const LOWEST: u8 = 91;

/// Area DIMENSIONAL_DESERT_FIELD of refregion.txt.
pub(crate) fn holds(region: Region) -> bool {
    !region.is_dungeon() && (235..=247).contains(&region.x()) && (88..=95).contains(&region.y())
}

/// Whether a monster of this level stands there. The packed places have seven groups of monsters on
/// the same spots, from level 49 to 140, and do not say which world each group is for. The world with
/// a gate begins at level 91. The groups below that fit INS_DIMENSIONAL_DESERT_FIELD_LOW, "LV 49~70",
/// which has no gate. Local choice: everything from 91 to the level limit of the server.
pub(crate) fn belongs(region: Region, level: u8, max_level: u8) -> bool {
    !holds(region) || (LOWEST..=max_level).contains(&level)
}

#[test]
fn only_the_monsters_of_the_open_levels_stand_in_the_desert() {
    let (desert, field) = (Region::from(24300u16), Region::from(25480u16));
    assert!(holds(desert) && !holds(field) && !holds(Region::from(0x801Au16)));
    let levels = |region, cap| (1..=140).filter(|&level| belongs(region, level, cap)).collect::<Vec<u8>>();
    assert_eq!(levels(desert, 110), (91..=110).collect::<Vec<_>>());
    assert_eq!(levels(desert, 100), (91..=100).collect::<Vec<_>>());
    assert!(levels(desert, 90).is_empty());
    assert_eq!(levels(field, 90).len(), 140);
}
