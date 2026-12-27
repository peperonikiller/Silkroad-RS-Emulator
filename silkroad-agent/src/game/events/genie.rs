//! Homeless Genie consumes a polished lamp, never a Dirty Lamp or a Magic POP card.
use super::rewards::Items;
use crate::game::{inventory::checkout::Draft, magic_pop};
use rand::RngExt;
use silkroad_data::DataEntry;
use silkroad_game_base::{MainInventorySlot, Race};

pub(super) const LAMPS: [u32; 3] = [41440, 41385, 41401];
pub(super) fn degree(level: u8) -> Option<u8> {
    Some(match level {
        71..=80 => 8,
        81..=90 => 9,
        91..=100 => 10,
        101..=110 => 11,
        111..=120 => 12,
        121..=125 => 13,
        126..=140 => 14,
        _ => return None,
    })
}

fn pool(items: Items, degree: u8, race: Race, female: bool, gear: bool) -> Vec<u32> {
    let tribe = if race == Race::Chinese { "ITEM_CH_" } else { "ITEM_EU_" };
    let tier = format!("_{degree:02}");
    let mut result = Vec::new();
    for item in items.iter().filter(|i| i.common.service) {
        let code = item.code();
        if gear {
            let Some(part) = code.strip_prefix(tribe) else { continue };
            if !part.ends_with("_RARE")
                || !part.contains(&format!("{tier}_"))
                || part.contains("_SET_")
                || part.starts_with(if female { "M_" } else { "W_" })
                || !matches!(
                    part.split('_').next(),
                    Some(
                        "M" | "W"
                            | "SWORD"
                            | "BLADE"
                            | "SPEAR"
                            | "TBLADE"
                            | "BOW"
                            | "SHIELD"
                            | "AXE"
                            | "DAGGER"
                            | "CROSSBOW"
                            | "DARKSTAFF"
                            | "HARP"
                            | "STAFF"
                            | "TSTAFF"
                            | "TSWORD"
                            | "RING"
                            | "EARRING"
                            | "NECKLACE"
                    )
                )
            {
                continue;
            }
        } else if !(code.starts_with("ITEM_ETC_ARCHEMY_ATTRSTONE_") || code.starts_with("ITEM_ETC_ARCHEMY_MAGICSTONE_"))
            || !code.ends_with(&tier)
        {
            continue;
        }
        result.push(item.ref_id());
    }
    result
}

pub(super) fn next_lamp(draft: &Draft) -> Option<(u8, u32)> {
    LAMPS.into_iter().find_map(|id| {
        draft
            .inventory
            .items()
            .filter(|(slot, item)| {
                matches!(slot, MainInventorySlot::Bag(_)) && item.reference.ref_id() == id && item.stack_size() == 1
            })
            .map(|(slot, _)| (slot.as_raw(), id))
            .min()
    })
}

pub(super) fn redeem(
    draft: &mut Draft,
    items: Items,
    level: u8,
    race: Race,
    female: bool,
    expected: u32,
    roll: u8,
) -> Option<()> {
    let degree = degree(level)?;
    let (slot, kind) = next_lamp(draft)?;
    if kind != expected {
        return None;
    }
    // Local odds. The reward tables in the packs end at the polished lamp.
    let prizes = pool(items, degree, race, female, roll == 0);
    if prizes.is_empty() {
        return None;
    }
    let item = magic_pop::unit(items, prizes[rand::rng().random_range(0..prizes.len())])?;
    magic_pop::replace(draft, slot, item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{comp::gold::GoldPouch, game::spend_item::bag};
    #[test]
    #[ignore = "requires SILKROAD_MEDIA_PK2"]
    fn genie_all_rewards_and_currency() {
        let items = crate::world::packed_test_items();
        for race in [Race::Chinese, Race::European] {
            for female in [true, false] {
                for level in [71, 81, 91, 101, 111, 121, 126, 140] {
                    let d = degree(level).unwrap();
                    for rare in [false, true] {
                        let options = pool(items, d, race, female, rare);
                        assert!(!options.is_empty(), "{d} {female} {rare}");
                        for id in options {
                            assert!(magic_pop::unit(items, id).is_some(), "prize {id}");
                        }
                    }
                }
            }
        }
        let live = bag(&[
            (17, magic_pop::unit(items, 41401).unwrap()),
            (18, magic_pop::unit(items, 41385).unwrap()),
            (19, magic_pop::unit(items, 41440).unwrap()),
        ]);
        let mut draft = Draft::new(&live, GoldPouch::new(0));
        assert!(redeem(&mut draft, items, 70, Race::Chinese, true, 41440, 0).is_none());
        assert!(redeem(&mut draft, items, 71, Race::Chinese, true, 41401, 0).is_none());
        for (kind, roll) in [(41440, 0), (41385, 1), (41401, 99)] {
            redeem(&mut draft, items, 71, Race::Chinese, true, kind, roll).unwrap();
        }
        assert_eq!(next_lamp(&draft), None);
        assert_eq!(draft.inventory.items().count(), 3);
        assert_eq!(live.items().count(), 3);
    }
}
