//! Jupiter, for servers whose highest level is above 110. See docs/systems/jupiter.md.

/// The lowest level of link 207 to 208, the only way into the field.
const LOWEST: u8 = 111;

/// Areas that nobody could enter with this highest level. They stay unloaded, whatever
/// `configs/cluster/region_bind_assoc.toml` says, so their quests are not offered either.
pub(crate) fn areas_above(max_level: u8) -> &'static [&'static str] {
    if max_level < LOWEST { &["JUPITER_FIELD"] } else { &[] }
}

#[test]
fn the_field_is_only_loaded_where_somebody_can_enter_it() {
    assert_eq!((areas_above(110), areas_above(111), areas_above(140)), (&["JUPITER_FIELD"][..], &[][..], &[][..]));
}
