//! Reward lists from the configuration. A list names gold and stackable items
//! with a chance for each. At most one entry of a list is given.
//!
//! ```toml
//! rewards = [
//!     { gold = 5000, chance = 0.5 },
//!     { item = "ITEM_ETC_HP_POTION_03", amount = 10, chance = 0.25 },
//! ]
//! ```
//!
//! The rest, a quarter of the draws here, gives nothing.
use crate::game::alchemy::processing::{deposit, output, ProcessError};
use crate::game::chest::build_item_content_data;
use crate::game::inventory::checkout::Draft;
use rand::{Rng, RngExt};
use serde::Deserialize;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::DataMap;
use silkroad_definitions::TypeId;
use silkroad_protocol::inventory::InventoryOperationResult;

/// A bound against typing errors.
const MAX_GOLD: u64 = 1_000_000_000;

pub(crate) type Items = &'static DataMap<RefItemData>;

/// Either gold or a stack of one item.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Reward {
    #[serde(default)]
    pub(crate) gold: u64,
    #[serde(default)]
    pub(crate) item: Option<String>,
    #[serde(default = "one")]
    pub(crate) amount: u16,
    /// From above 0 to 1.
    #[serde(default = "always")]
    pub(crate) chance: f64,
}

fn one() -> u16 {
    1
}

fn always() -> f64 {
    1.0
}

impl Reward {
    pub(crate) fn gold(gold: u64, chance: f64) -> Self {
        Self { gold, item: None, amount: 1, chance }
    }

    pub(crate) fn item(code: &str, amount: u16, chance: f64) -> Self {
        Self { gold: 0, item: Some(code.into()), amount, chance }
    }

    fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        if !(self.chance > 0.0 && self.chance <= 1.0) {
            return Err(format!("the chance {} is not above 0 and at most 1", self.chance));
        }
        match &self.item {
            Some(_) if self.gold > 0 => Err("an entry gives either gold or an item".into()),
            Some(code) => check_stack(items, code, self.amount),
            None if self.gold == 0 || self.gold > MAX_GOLD => {
                Err(format!("an entry needs an item or 1 to {MAX_GOLD} gold"))
            },
            None => Ok(()),
        }
    }

    /// Add the reward to a planned change of the bag and gold. The items are
    /// shown to the player after the change is stored.
    pub(in crate::game) fn give(&self, draft: &mut Draft, items: Items) -> Result<(), ProcessError> {
        let Some(code) = &self.item else {
            let gold = draft.gold.amount().checked_add(self.gold).ok_or(ProcessError::Invalid)?;
            // The database stores a signed number.
            if gold > i64::MAX as u64 {
                return Err(ProcessError::Invalid);
            }
            draft.gold.gain(self.gold);
            return Ok(());
        };
        let mut touched = Vec::new();
        deposit(&mut draft.inventory, output(items, code)?, self.amount.into(), &mut touched)?;
        for raw in touched {
            let slot = draft.inventory.slot_from_raw(raw).map_err(|_| ProcessError::Invalid)?;
            let item = draft.inventory.get_item_at(slot).ok_or(ProcessError::Invalid)?;
            draft.debits.push(InventoryOperationResult::success_gain_item(raw, build_item_content_data(item)));
        }
        Ok(())
    }
}

/// The item exists, fits in one bag slot and is no equipment, pet or avatar.
pub(crate) fn check_stack(items: &DataMap<RefItemData>, code: &str, amount: u16) -> Result<(), String> {
    let item = items.find_code(code).ok_or_else(|| format!("{code} does not exist"))?;
    if !item.common.service {
        return Err(format!("{code} is not in service"));
    }
    if !matches!(item.common.type_id, TypeId(3, 3, ..)) {
        return Err(format!("{code} is not a stackable item. Equipment, avatars and pets cannot be given"));
    }
    if amount == 0 || amount > item.max_stack_size {
        return Err(format!("the amount {amount} of {code} is not between 1 and {}", item.max_stack_size));
    }
    Ok(())
}

/// A list of which a draw gives at most one entry.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(transparent)]
pub(crate) struct Rewards(Vec<Reward>);

impl Rewards {
    pub(crate) fn new(rewards: Vec<Reward>) -> Self {
        Self(rewards)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Call this when the agent starts.
    pub(crate) fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        for reward in &self.0 {
            reward.check(items)?;
        }
        let total: f64 = self.0.iter().map(|reward| reward.chance).sum();
        // Decimal chances such as 0.1 are not exact.
        if total > 1.0 + 1e-9 {
            return Err(format!("the chances add up to {total}, which is more than 1"));
        }
        Ok(())
    }

    pub(crate) fn draw(&self, rng: &mut impl Rng) -> Option<&Reward> {
        self.pick(rng.random())
    }

    /// `roll` is at least 0 and less than 1.
    fn pick(&self, mut roll: f64) -> Option<&Reward> {
        self.0.iter().find(|reward| {
            roll -= reward.chance;
            roll < 0.0
        })
    }

    /// Whether every entry would fit. Asked before a draw, so that a full bag
    /// says nothing about the result.
    pub(in crate::game) fn all_fit(&self, draft: &Draft, items: Items) -> Result<(), ProcessError> {
        for reward in &self.0 {
            let mut trial = Draft::new(&draft.inventory, draft.gold);
            reward.give(&mut trial, items)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::gold::GoldPouch;
    use crate::game::spend_item::{bag, ticket};

    fn items() -> Items {
        let mut sword = ticket(3, "SWORD", 1).reference.clone();
        sword.common.type_id = TypeId(3, 1, 6, 2);
        let mut retired = ticket(4, "RETIRED", 1).reference.clone();
        retired.common.service = false;
        let potion = ticket(8, "POTION", 1).reference.clone();
        Box::leak(Box::new(DataMap::new(vec![potion, sword, retired])))
    }

    fn list(text: &str) -> Result<Rewards, String> {
        #[derive(Deserialize)]
        struct Holder {
            rewards: Rewards,
        }
        config::Config::builder()
            .add_source(config::File::from_str(text, config::FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize::<Holder>()
            .map(|holder| holder.rewards)
            .map_err(|error| error.to_string())
    }

    #[test]
    fn a_list_is_read_from_the_configuration() {
        let read = list("rewards = [{ gold = 500, chance = 0.5 }, { item = \"POTION\", amount = 3, chance = 0.25 }, { item = \"POTION\", chance = 0.25 }]");
        let wanted = vec![Reward::gold(500, 0.5), Reward::item("POTION", 3, 0.25), Reward::item("POTION", 1, 0.25)];
        assert_eq!(read.unwrap(), Rewards::new(wanted));
        assert!(list("rewards = [{ golds = 5 }]").is_err(), "a misspelled name must not be ignored");
        assert!(list("rewards = []").unwrap().is_empty());
    }

    #[test]
    fn a_wrong_list_is_refused() {
        let check = |reward: Reward| Rewards::new(vec![reward]).check(items());
        assert!(check(Reward::item("POTION", 10, 1.0)).is_ok());
        assert!(check(Reward::gold(1, 0.01)).is_ok());
        for wrong in [
            Reward::item("POTION", 11, 1.0),
            Reward::item("POTION", 0, 1.0),
            Reward::item("NOTHING", 1, 1.0),
            Reward::item("SWORD", 1, 1.0),
            Reward::item("RETIRED", 1, 1.0),
            Reward::item("POTION", 1, 0.0),
            Reward::item("POTION", 1, -0.5),
            Reward::item("POTION", 1, 1.5),
            Reward::item("POTION", 1, f64::NAN),
            Reward::gold(0, 1.0),
            Reward::gold(MAX_GOLD + 1, 1.0),
            Reward { gold: 5, ..Reward::item("POTION", 1, 1.0) },
        ] {
            assert!(check(wrong.clone()).is_err(), "{wrong:?}");
        }
        let tenths = |count| Rewards::new(vec![Reward::gold(5, 0.1); count]).check(items());
        assert!(tenths(10).is_ok());
        assert!(tenths(11).is_err());
    }

    #[test]
    fn a_draw_gives_one_entry_or_nothing() {
        let rewards = Rewards::new(vec![Reward::gold(1, 0.5), Reward::gold(2, 0.25)]);
        let gold = |roll| rewards.pick(roll).map(|reward| reward.gold);
        assert_eq!([gold(0.0), gold(0.499), gold(0.5), gold(0.749), gold(0.75), gold(0.999)], [Some(1), Some(1), Some(2), Some(2), None, None]);
        assert_eq!(Rewards::default().pick(0.0), None);
    }

    #[test]
    fn a_reward_lands_in_the_plan_and_a_full_bag_refuses_it() {
        let live = bag(&[(20, ticket(8, "POTION", 9))]);
        let mut draft = Draft::new(&live, GoldPouch::new(100));
        Reward::gold(50, 1.0).give(&mut draft, items()).unwrap();
        assert_eq!(draft.gold.amount(), 150);
        Reward::item("POTION", 3, 1.0).give(&mut draft, items()).unwrap();
        let total: u16 = draft.inventory.items().map(|(_, item)| item.stack_size()).sum();
        assert_eq!((total, draft.debits.len()), (12, 2));
        assert_eq!(live.items().map(|(_, item)| item.stack_size()).sum::<u16>(), 9, "the live bag waits for the database");

        let full: Vec<_> = (17..45).map(|slot| (slot, ticket(8, "POTION", 10))).collect();
        let full = bag(&full);
        let rewards = Rewards::new(vec![Reward::gold(5, 0.5), Reward::item("POTION", 1, 0.5)]);
        assert_eq!(rewards.all_fit(&Draft::new(&full, GoldPouch::new(0)), items()), Err(ProcessError::Full));
        assert!(rewards.all_fit(&Draft::new(&live, GoldPouch::new(0)), items()).is_ok());
    }
}
