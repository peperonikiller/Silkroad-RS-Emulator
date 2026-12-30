//! Jupiter, for servers whose highest level is above 110. See docs/systems/jupiter.md.

/// Link 207 to 208 is in service from this highest level on. It is the only way into the field.
const SERVICE: u8 = 111;

/// GATE_JUPITER_FIELD_TO_EU, where travellers arrive.
const ARRIVAL: u16 = 208;

/// ENTER_LIMIT_CONDITION_LEVEL_MINIMUM_NUM of GROUP_JUPITER_FIELD in gameworldconfigdata.txt.
/// The text of the gate in Constantinople names it too.
const LOWEST: u8 = 106;

/// The lowest level for the way to this gate. The link itself has none.
pub(crate) fn lowest_level(target: u16) -> u8 {
    if target == ARRIVAL { LOWEST } else { 1 }
}

/// Areas that nobody could enter with this highest level. They stay unloaded, whatever
/// `configs/cluster/region_bind_assoc.toml` says, so their quests are not offered either.
pub(crate) fn areas_above(max_level: u8) -> &'static [&'static str] {
    if max_level < SERVICE { &["JUPITER_FIELD", "JUPITER_A", "JUPITER_B"] } else { &[] }
}

#[test]
fn the_field_is_only_loaded_where_somebody_can_enter_it() {
    assert_eq!((areas_above(110), areas_above(111), areas_above(140)), (&["JUPITER_FIELD", "JUPITER_A", "JUPITER_B"][..], &[][..], &[][..]));
}
