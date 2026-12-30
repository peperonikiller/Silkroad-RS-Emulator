//! Areas for servers whose highest level is above 110. See docs/systems/jupiter.md and
//! docs/systems/arabia.md.

/// The highest level from which on the links into an area are in service, and its names in RefRegion.txt.
/// Links 207 to 208, and 5, 175 and 176 to 238, are the only ways in.
const SERVICE: [(u8, &[&str]); 2] = [
    (111, &["JUPITER_FIELD", "JUPITER_A", "JUPITER_B"]),
    (121, &["ARABIA_TOWN", "ARABIA_FIELD_01", "ARABIA_FIELD_02", "ARABIA_FIELD_03", "ARABIA_FIELD_02_BOSS", "ARABIA_DUNGEON"]),
];

/// GATE_JUPITER_FIELD_TO_EU, where travellers arrive.
const JUPITER: u16 = 208;

/// ENTER_LIMIT_CONDITION_LEVEL_MINIMUM_NUM of GROUP_JUPITER_FIELD in gameworldconfigdata.txt.
/// The text of the gate in Constantinople names it too.
const JUPITER_LOWEST: u8 = 106;

/// The lowest level for the way to this gate, if the link itself has none.
pub(crate) fn lowest_level(target: u16) -> u8 {
    if target == JUPITER { JUPITER_LOWEST } else { 1 }
}

/// Areas that nobody could enter with this highest level. They stay unloaded, whatever
/// `configs/cluster/region_bind_assoc.toml` says, so their quests are not offered either.
pub(crate) fn areas_above(max_level: u8) -> impl Iterator<Item = &'static str> {
    SERVICE.iter().filter(move |(level, _)| max_level < *level).flat_map(|(_, areas)| areas.iter().copied())
}

#[test]
fn an_area_is_only_loaded_where_somebody_can_enter_it() {
    let closed = |level| areas_above(level).collect::<Vec<_>>();
    assert_eq!(closed(110).len(), 9);
    for level in [111, 120] {
        assert!(closed(level).len() == 6 && closed(level).iter().all(|area| area.starts_with("ARABIA_")), "{level}");
    }
    assert!(closed(121).is_empty() && closed(140).is_empty());
}
