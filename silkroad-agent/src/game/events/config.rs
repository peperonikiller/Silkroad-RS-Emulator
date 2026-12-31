//! `[game.events]`: when each event runs and what it gives. See
//! docs/systems/balloon-event.md and prize-draw.md.
use super::rewards::{check_stack, Reward, Rewards};
use super::schedule::Schedule;
use serde::Deserialize;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::DataMap;
use silkroad_protocol::balloon::TOP_LEVEL;
use silkroad_protocol::prize_draw::{PrizeCost, PrizeKind, PrizeOffer, ANY_GENDER, ANY_RACE};
use std::collections::HashSet;

/// Bounds against typing errors.
const MAX_DAILY_LIMIT: u32 = 1000;
const MAX_OFFERS: usize = 50;

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct EventsConfig {
    pub(crate) balloon: BalloonConfig,
    pub(crate) prize_draw: PrizeDrawConfig,
    pub(crate) weekend_gifts: WeekendGiftsConfig,
    pub(crate) christmas_socks: ChristmasSocksConfig,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct ChristmasSocksConfig {
    pub(crate) schedule: Schedule,
    pub(crate) gifts: Rewards,
}

impl ChristmasSocksConfig {
    pub(super) fn open(&self, now: chrono::NaiveDateTime) -> bool {
        !self.gifts.is_empty() && self.schedule.current(now).is_some()
    }

    fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        if self.schedule.is_empty() && self.gifts.is_empty() {
            return Ok(());
        }
        if self.schedule.is_empty() || !self.schedule.has_date_bounds() {
            return Err("each window requires first-date and last-date".into());
        }
        let code = super::christmas::SOCK;
        check_stack(items, code, 1)?;
        if !items.find_code(code).is_some_and(|item| item.common.ref_id == 3657) {
            return Err("expected red socks with item ID 3657".into());
        }
        self.gifts.check(items)?;
        if self.gifts.0.iter().any(|gift| gift.item.as_deref() == Some(code)) {
            return Err("a gift cannot return the sock".into());
        }
        let total = self.gifts.0.iter().map(|gift| gift.chance).sum::<f64>();
        if (total - 1.0).abs() > 1e-9 {
            return Err("gift chances must add up to 1".into());
        }
        Ok(())
    }
}

/// When Event So-Ok gives three of these scrolls, once a day to each account. The defaults are
/// the days and hours in the client's texts of the quests 420 to 423.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct WeekendGiftsConfig {
    pub(crate) return_scrolls: Schedule,
    pub(crate) speed_scrolls: Schedule,
    pub(crate) skill_scrolls: Schedule,
    pub(crate) experience_scrolls: Schedule,
}

impl Default for WeekendGiftsConfig {
    fn default() -> Self {
        let hour = |from, to| Schedule::on(&["friday", "saturday", "sunday"], from, to);
        Self {
            return_scrolls: hour("11:00", "12:00"),
            speed_scrolls: hour("15:00", "16:00"),
            skill_scrolls: hour("19:00", "20:00"),
            experience_scrolls: hour("23:00", "24:00"),
        }
    }
}

/// The owner wants this event without any setup, so its defaults are complete.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct BalloonConfig {
    pub(crate) schedule: Schedule,
    /// Finished balloons per character and day, burst ones included.
    pub(crate) daily_limit: u32,
    /// Chance that a pump raises the balloon from level 1 to 2, 2 to 3 and so on.
    pub(crate) chances: Vec<f64>,
    pub(crate) hourly_claims: u32,
    pub(crate) rubber_chance: f64,
    pub(crate) level_gap: u8,
    pub(crate) season: u32,
    /// Rainbow points. Lower balloons receive successive fifths.
    pub(crate) points: u8,
    /// One list for each level, starting at 1.
    pub(crate) rewards: Vec<Rewards>,
}

impl Default for BalloonConfig {
    fn default() -> Self {
        let potions = |hp: &str, mp: &str, amount, chance| [Reward::item(hp, amount, chance), Reward::item(mp, amount, chance)];
        let level = |gold: Reward, more: &[Reward]| Rewards::new([&[gold], more].concat());
        let (hp3, mp3) = ("ITEM_ETC_HP_POTION_03", "ITEM_ETC_MP_POTION_03");
        let (hp4, mp4) = ("ITEM_ETC_HP_POTION_04", "ITEM_ETC_MP_POTION_04");
        let (hp5, mp5) = ("ITEM_ETC_HP_POTION_05", "ITEM_ETC_MP_POTION_05");
        let scrolls = |amount, chance| Reward::item("ITEM_ETC_SCROLL_RETURN_01", amount, chance);
        let with = |potions: [Reward; 2], scrolls: Reward| [&potions[..], &[scrolls]].concat();
        Self {
            schedule: Schedule::daily("00:00", "24:00"),
            hourly_claims: 100,
            level_gap: 9,
            rubber_chance: 0.10,
            season: 1,
            daily_limit: 10,
            chances: vec![0.9, 0.8, 0.7, 0.6, 0.5],
            points: 10,
            rewards: vec![
                Rewards::new(vec![Reward::gold(1_000, 1.0)]),
                level(Reward::gold(3_000, 0.5), &potions(hp3, mp3, 5, 0.25)),
                level(Reward::gold(6_000, 0.5), &potions(hp3, mp3, 10, 0.25)),
                level(Reward::gold(10_000, 0.4), &with(potions(hp4, mp4, 10, 0.2), scrolls(1, 0.2))),
                level(Reward::gold(20_000, 0.4), &with(potions(hp4, mp4, 20, 0.2), scrolls(2, 0.2))),
                level(Reward::gold(40_000, 0.4), &with(potions(hp5, mp5, 20, 0.2), scrolls(3, 0.2))),
            ],
        }
    }
}

/// Closed until the owner enters dates and offers.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct PrizeDrawConfig {
    pub(crate) schedule: Schedule,
    pub(crate) offers: Vec<OfferConfig>,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct OfferConfig {
    /// Stays the same between restarts, because the daily count uses it.
    pub(crate) id: u32,
    #[serde(default = "first_level")]
    pub(crate) min_level: u8,
    #[serde(default = "last_level")]
    pub(crate) max_level: u8,
    /// Entries per character and day.
    pub(crate) daily_limit: u32,
    /// The items that one entry takes, one to three kinds.
    pub(crate) costs: Vec<CostConfig>,
    /// `chance` is the chance to win.
    pub(crate) prize: Reward,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct CostConfig {
    pub(crate) item: String,
    pub(crate) amount: u16,
}

fn first_level() -> u8 {
    1
}

fn last_level() -> u8 {
    140
}

impl EventsConfig {
    /// Every wrong entry stops the start of the agent, also while the event is off.
    pub(crate) fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        self.balloon.check(items).map_err(|error| format!("game.events.balloon: {error}"))?;
        self.prize_draw.check(items).map_err(|error| format!("game.events.prize-draw: {error}"))?;
        self.christmas_socks.check(items).map_err(|error| format!("game.events.christmas-socks: {error}"))
    }
}

fn check_limit(limit: u32) -> Result<(), String> {
    if (1..=MAX_DAILY_LIMIT).contains(&limit) {
        return Ok(());
    }
    Err(format!("daily-limit {limit} is not between 1 and {MAX_DAILY_LIMIT}"))
}

impl BalloonConfig {
    fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        if self.daily_limit != i32::MAX as u32 { check_limit(self.daily_limit)?; }
        if self.hourly_claims == 0 || !(0.0..=1.0).contains(&self.rubber_chance) || self.points < 5 {
            return Err("expected positive hourly-claims, rubber-chance from 0 to 1 and at least 5 points".into());
        }
        let levels = usize::from(TOP_LEVEL);
        if self.chances.len() != levels - 1 {
            return Err(format!("chances needs {} numbers", levels - 1));
        }
        if self.chances.iter().any(|chance| !(0.0..=1.0).contains(chance)) {
            return Err("every chance must be from 0 to 1".into());
        }
        if self.rewards.len() != levels {
            return Err(format!("rewards needs {levels} lists, one for each level"));
        }
        for (index, rewards) in self.rewards.iter().enumerate() {
            rewards.check(items).map_err(|error| format!("rewards of level {}: {error}", index + 1))?;
        }
        Ok(())
    }

    pub(crate) fn planned(&self) -> bool {
        !self.schedule.is_empty() && self.rewards.iter().any(|rewards| !rewards.is_empty())
    }
}

impl PrizeDrawConfig {
    fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        if self.offers.len() > MAX_OFFERS {
            return Err(format!("there are more than {MAX_OFFERS} offers"));
        }
        let mut seen = HashSet::new();
        for offer in &self.offers {
            if !seen.insert(offer.id) {
                return Err(format!("offer {} exists twice", offer.id));
            }
            offer.check(items).map_err(|error| format!("offer {}: {error}", offer.id))?;
        }
        Ok(())
    }

    pub(crate) fn planned(&self) -> bool {
        !self.schedule.is_empty() && !self.offers.is_empty()
    }
}

impl OfferConfig {
    fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        // The first column of the client's own data is a signed number.
        if self.id == 0 || self.id > i32::MAX as u32 {
            return Err("the id must be above 0".into());
        }
        check_limit(self.daily_limit)?;
        if self.min_level == 0 || self.min_level > self.max_level {
            return Err("the levels are not a range".into());
        }
        if !(1..=3).contains(&self.costs.len()) {
            return Err("an entry costs one to three kinds of items".into());
        }
        let mut kinds = HashSet::new();
        for cost in &self.costs {
            check_stack(items, &cost.item, cost.amount)?;
            if !kinds.insert(&cost.item) {
                return Err(format!("{} is needed twice", cost.item));
            }
        }
        if self.prize.item.is_none() {
            return Err("the prize must be an item, because the window shows one".into());
        }
        Rewards::new(vec![self.prize.clone()]).check(items)
    }

    /// The offer as the client's window needs it.
    pub(crate) fn listed(&self, items: &DataMap<RefItemData>) -> Option<PrizeOffer> {
        let id = |code: &str| Some(items.find_code(code)?.common.ref_id);
        let mut costs = [PrizeCost::default(); 3];
        for (place, cost) in costs.iter_mut().zip(&self.costs) {
            *place = PrizeCost { item: id(&cost.item)?, amount: cost.amount.into() };
        }
        Some(PrizeOffer {
            id: self.id,
            kind: PrizeKind::Instant,
            min_level: self.min_level,
            max_level: self.max_level,
            race: ANY_RACE,
            gender: ANY_GENDER,
            unknown_1: 0,
            unknown_2: 0,
            unknown_3: 0,
            prize: id(self.prize.item.as_deref()?)?,
            prize_amount: self.prize.amount.into(),
            costs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::spend_item::ticket;
    use silkroad_data::DataEntry;

    fn load(text: &str) -> Result<EventsConfig, String> {
        config::Config::builder()
            .add_source(config::File::from_str(text, config::FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize()
            .map_err(|error| error.to_string())
    }

    fn items() -> DataMap<RefItemData> {
        let codes = [
            "ITEM_ETC_HP_POTION_03", "ITEM_ETC_MP_POTION_03", "ITEM_ETC_HP_POTION_04", "ITEM_ETC_MP_POTION_04",
            "ITEM_ETC_HP_POTION_05", "ITEM_ETC_MP_POTION_05", "ITEM_ETC_SCROLL_RETURN_01",
        ];
        let item = |(id, code): (usize, &&str)| {
            let mut item = ticket(id as u32 + 4, code, 1).reference.clone();
            item.max_stack_size = 50;
            item
        };
        DataMap::new(codes.iter().enumerate().map(item).collect())
    }

    #[test]
    fn socks_need_real_dates_and_a_guaranteed_gift() {
        let data = DataMap::new(vec![
            ticket(3657, super::super::christmas::SOCK, 1).reference.clone(),
            ticket(8, "POTION", 1).reference.clone(),
        ]);
        let check = |window: &str, gift: &str| {
            let text = format!("[christmas-socks]\nschedule = [{{ {window} }}]\ngifts = [{{ {gift} }}]");
            let config = load(&text)?.christmas_socks;
            config.check(&data)?;
            Ok::<_, String>(config)
        };
        let dates = r#"first-date = "2026-12-24", last-date = "2026-12-25""#;
        let potion = r#"item = "POTION", amount = 1"#;
        let config = check(dates, potion).unwrap();
        let open = |day| config.open(chrono::NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(0, 0, 0).unwrap());
        assert!(!open(23) && open(24) && open(25) && !open(26));
        assert!(check(r#"first-date = "2026-12-24""#, potion).is_err());
        assert!(check(dates, "gold = 10, chance = 0.5").is_err());
        assert!(check(dates, r#"item = "MISSING""#).is_err());
        assert!(check(dates, r#"item = "ITEM_ETC_E041225_RED_SOCKS""#).is_err());
    }

    #[test]
    fn only_the_balloon_event_runs_without_a_configuration() {
        let events = load("").unwrap();
        assert!(events.check(&items()).is_ok(), "{:?}", events.check(&items()));
        assert!(events.balloon.planned());
        assert!(!events.prize_draw.planned());
        // Dates without offers open nothing.
        assert!(!load("prize-draw.schedule = [{ from = \"10:00\", to = \"20:00\" }]").unwrap().prize_draw.planned());
        assert!(!load("balloon.schedule = []").unwrap().balloon.planned());
    }

    #[test]
    fn the_example_in_the_template_is_valid() {
        let template = include_str!("../../../../config-templates/agent_server.toml").replace('\r', "");
        let (_, example) = template.split_once("# [game.events]\n").unwrap();
        let (example, _) = example.split_once("# End of the events example.").unwrap();
        let text: String = example
            .lines()
            .filter_map(|line| line.strip_prefix("# "))
            .map(|line| format!("{}\n", line.replace("game.events.", "")))
            .collect();
        let events = load(&text).unwrap_or_else(|error| panic!("{error}\n{text}"));
        assert!(events.balloon.planned() && events.prize_draw.planned());
        events.check(&items()).unwrap();
    }

    /// Covers every list of the template, also those of the arenas.
    #[test]
    #[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
    fn packed_media_has_every_default_reward_and_none_is_rare() {
        let items = crate::world::packed_test_items();
        EventsConfig::default().check(items).unwrap();
        let template = include_str!("../../../../config-templates/agent_server.toml");
        let defaults = format!("{:?}", EventsConfig::default());
        let codes: HashSet<&str> = [template, &defaults]
            .into_iter()
            .flat_map(|text| text.split('"'))
            .filter(|word| word.starts_with("ITEM_"))
            .collect();
        assert!(codes.len() >= 8, "{codes:?}");
        for code in codes {
            let item = items.iter().find(|item| item.code() == code).unwrap_or_else(|| panic!("{code} does not exist"));
            let kind = item.common.type_id;
            assert_eq!((kind.0, kind.1), (3, 3), "{code} is not a consumable");
            assert_eq!(item.rarity, silkroad_data::itemdata::RefItemRarity::General, "{code}");
        }
    }

    #[test]
    fn wrong_entries_are_refused() {
        for wrong in [
            "balloon.daily-limit = 0",
            "balloon.chances = [0.5]",
            "balloon.chances = [0.5, 0.5, 0.5, 0.5, 1.5]",
            "balloon.rewards = [[{ gold = 5 }]]",
            "balloon.daily-limit = 5000",
        ] {
            assert!(load(wrong).unwrap().check(&items()).is_err(), "{wrong}");
        }
        assert!(load("ballon.points = 5").is_err());
        assert!(load("balloon.point = 5").is_err());

        let offer = |change: &str| {
            let mut fields = vec![
                ("id", "1"), ("daily-limit", "3"), ("costs", "[{ item = \"ITEM_ETC_HP_POTION_03\", amount = 5 }]"),
                ("prize", "{ item = \"ITEM_ETC_HP_POTION_05\", amount = 20, chance = 0.2 }"),
            ];
            if let Some((key, value)) = change.split_once('=') {
                fields.retain(|(name, _)| *name != key.trim());
                fields.push((key.trim(), value.trim()));
            }
            let fields: Vec<_> = fields.iter().map(|(key, value)| format!("{key} = {value}")).collect();
            load(&format!("prize-draw.offers = [{{ {} }}]", fields.join(", "))).and_then(|events| events.check(&items()))
        };
        assert_eq!(offer(""), Ok(()));
        for wrong in [
            "id = 0",
            "costs = []",
            "costs = [{ item = \"ITEM_ETC_HP_POTION_03\", amount = 51 }]",
            "costs = [{ item = \"ITEM_ETC_HP_POTION_03\", amount = 1 }, { item = \"ITEM_ETC_HP_POTION_03\", amount = 1 }]",
            "prize = { gold = 5 }",
            "min-level = 0",
            "max-level = 0",
        ] {
            assert!(offer(wrong).is_err(), "{wrong}");
        }
    }
}
