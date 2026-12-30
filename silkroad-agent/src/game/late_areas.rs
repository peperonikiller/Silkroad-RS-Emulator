//! Areas for servers whose highest level is above 110. See docs/systems/jupiter.md,
//! docs/systems/arabia.md and docs/systems/sky-temple.md.

/// The highest level from which on the links into an area are in service, and its names in RefRegion.txt.
/// Links 207 to 208, 5, 175 and 176 to 238, 348 to 349 and 350, and 353 and 359 to 351 are the only
/// ways in. The links to 351 say 125, but nobody below the lowest level of its world gets there.
const SERVICE: [(u8, &[&str]); 4] = [
    (111, &["JUPITER_FIELD", "JUPITER_A", "JUPITER_B"]),
    (121, &["ARABIA_TOWN", "ARABIA_FIELD_01", "ARABIA_FIELD_02", "ARABIA_FIELD_03", "ARABIA_FIELD_02_BOSS", "ARABIA_DUNGEON"]),
    (125, &["OTHER_SKYTEMPLE_A"]),
    (131, &["OTHER_SKYTEMPLE_B", "OTHER_SKYTEMPLE_C"]),
];

/// GATE_JUPITER_FIELD_TO_EU, where travellers arrive.
const JUPITER: u16 = 208;

/// ENTER_LIMIT_CONDITION_LEVEL_MINIMUM_NUM of GROUP_JUPITER_FIELD in gameworldconfigdata.txt.
/// The text of the gate in Constantinople names it too.
const JUPITER_LOWEST: u8 = 106;

/// GATE_OTHER_SKYTEMPLE_C and the same condition of its world. The links have 125.
const DESTRUCTION: u16 = 351;
const DESTRUCTION_LOWEST: u8 = 131;

/// The lowest level that the world behind this gate asks for, where the link asks for less.
pub(crate) fn lowest_level(target: u16) -> u8 {
    match target {
        JUPITER => JUPITER_LOWEST,
        DESTRUCTION => DESTRUCTION_LOWEST,
        _ => 1,
    }
}

/// Areas that nobody could enter with this highest level. They stay unloaded, whatever
/// `configs/cluster/region_bind_assoc.toml` says, so their quests are not offered either.
pub(crate) fn areas_above(max_level: u8) -> impl Iterator<Item = &'static str> {
    SERVICE.iter().filter(move |(level, _)| max_level < *level).flat_map(|(_, areas)| areas.iter().copied())
}

#[test]
fn an_area_is_only_loaded_where_somebody_can_enter_it() {
    let closed = |level| areas_above(level).collect::<Vec<_>>();
    assert_eq!(closed(110).len(), 12);
    for level in [111, 120] {
        assert!(closed(level).len() == 9 && !closed(level).iter().any(|area| area.starts_with("JUPITER_")), "{level}");
    }
    let temple = ["OTHER_SKYTEMPLE_A", "OTHER_SKYTEMPLE_B", "OTHER_SKYTEMPLE_C"];
    for level in [121, 124] {
        assert_eq!(closed(level), temple, "{level}");
    }
    for level in [125, 130] {
        assert_eq!(closed(level), temple[1..], "{level}");
    }
    assert!(closed(131).is_empty() && closed(140).is_empty());
}
