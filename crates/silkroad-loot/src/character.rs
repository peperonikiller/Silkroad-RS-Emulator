//! Owner-only draws are never returned by the ground loot API.
use crate::{LootRandom, LootTables};
use serde::Deserialize;

pub const CHARACTER_ITEMS: [&str; 7] = [
    "ITEM_EVENT_REVERSE_RETURN_SCROLL",
    "ITEM_EVENT_GLOBAL_CHATTING",
    "ITEM_EVENT_ARCHEMY_REINFORCE_RATIO_100",
    "ITEM_EVENT_GACHA_CARD",
    "ITEM_EVENT_GACHA_CARD_PRE",
    "ITEM_MALL_TRADE_MAGICRUNE_SEAL",
    "ITEM_MALL_TRADE_STRENTHRUNE_SEAL",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CharacterGroup {
    pub(crate) name: String,
    pub(crate) items: Vec<(String, u32)>,
    pub(crate) targets: Vec<(String, u8, u8)>,
}

pub(crate) struct Draw {
    pub items: Vec<(&'static str, u32)>,
    pub min: u8,
    pub max: u8,
}

impl LootTables {
    /// Per credited kill. Each requested copy draws independently, with unused
    /// basis points producing no item. The caller must check the owner first.
    pub fn character_rewards(&self, monster: u32, rng: &mut impl LootRandom) -> Vec<&'static str> {
        let mut result = Vec::new();
        for draw in self.character.get(&monster).into_iter().flatten() {
            let count = if draw.min == draw.max { u32::from(draw.min) } else {
                rng.range(draw.min.into(), draw.max.into())
            };
            for _ in 0..count {
                let roll = rng.below(10_000);
                if let Some(&(code, _)) = draw.items.iter().find(|(_, end)| roll < u64::from(*end)) {
                    result.push(code);
                }
            }
        }
        result
    }
}
