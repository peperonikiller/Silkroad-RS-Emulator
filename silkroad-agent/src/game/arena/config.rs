//! `[game.arena]`. Everything has a default, so the arenas work without it.
use chrono::{Duration, NaiveDateTime, NaiveTime};
use serde::Deserialize;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct Reward {
    /// Code of the item, for example `ITEM_ETC_HP_POTION_03`.
    pub item: String,
    pub amount: u16,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct ArenaConfig {
    /// Daily opening, by the clock of the machine.
    pub from: String,
    pub to: String,
    pub min_level: u8,
    /// Finished matches a day that bring a character a reward.
    pub daily_rewards: u16,
    pub win_rewards: Vec<Reward>,
    /// For a draw and for the losing side.
    pub other_rewards: Vec<Reward>,
    /// How long the battle arena takes registrations before each match.
    pub registration_minutes: u64,
    pub battle_minutes: u64,
    /// Longest time of one round in the survival arena.
    pub round_minutes: u64,
    /// Members that a party needs for the battle arena.
    pub party_size: usize,
    /// How long the survival arena waits for a full match before it takes
    /// a smaller one.
    pub fill_seconds: u64,
}

impl Default for ArenaConfig {
    fn default() -> Self {
        let list = |potions, scrolls| {
            let mut list = vec![reward("ITEM_ETC_HP_POTION_03", potions), reward("ITEM_ETC_MP_POTION_03", potions)];
            if scrolls > 0 {
                list.push(reward("ITEM_ETC_SCROLL_RETURN_02", scrolls));
            }
            list
        };
        Self {
            from: "19:00".to_owned(),
            to: "22:00".to_owned(),
            min_level: 20,
            daily_rewards: 5,
            win_rewards: list(20, 2),
            other_rewards: list(10, 0),
            registration_minutes: 10,
            battle_minutes: 10,
            round_minutes: 5,
            party_size: 4,
            fill_seconds: 120,
        }
    }
}

fn reward(item: &str, amount: u16) -> Reward {
    Reward { item: item.to_owned(), amount }
}

impl ArenaConfig {
    /// When the opening that contains `now` ends, or `None` while closed. This
    /// is the only place that knows about opening times. An unreadable or empty
    /// window never opens.
    pub(super) fn open_until(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        let time = |text: &str| NaiveTime::parse_from_str(text, "%H:%M").ok();
        let (from, to) = (time(&self.from)?, time(&self.to)?);
        [now.date().pred_opt()?, now.date()].into_iter().find_map(|day| {
            let (start, mut end) = (day.and_time(from), day.and_time(to));
            if end < start {
                end += Duration::days(1);
            }
            (start <= now && now < end).then_some(end)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arenas_open_every_evening() {
        let at = |text: &str| NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap();
        let mut config = ArenaConfig::default();
        assert_eq!(config.open_until(at("2026-12-23 18:59:59")), None);
        assert_eq!(config.open_until(at("2026-12-23 19:00:00")), Some(at("2026-12-23 22:00:00")));
        assert_eq!(config.open_until(at("2026-12-23 22:00:00")), None);
        (config.from, config.to) = ("22:00".into(), "01:00".into());
        assert_eq!(config.open_until(at("2026-12-24 00:30:00")), Some(at("2026-12-24 01:00:00")));
        assert_eq!(config.open_until(at("2026-12-24 01:00:00")), None);
        for bad in ["", "25:00", "seven", "22:00"] {
            config.to = bad.into();
            assert_eq!(config.open_until(at("2026-12-23 22:00:00")), None, "{bad}");
        }
    }

    #[test]
    fn a_partial_section_keeps_the_other_defaults() {
        let read = |text| {
            config::Config::builder()
                .add_source(config::File::from_str(text, config::FileFormat::Toml))
                .build()
                .unwrap()
                .try_deserialize::<ArenaConfig>()
        };
        let config = read("daily-rewards = 1\nwin-rewards = [{ item = \"A\", amount = 2 }]").unwrap();
        assert_eq!((config.daily_rewards, config.from.as_str()), (1, "19:00"));
        assert_eq!(config.win_rewards, [reward("A", 2)]);
        assert!(read("dayly-rewards = 1").is_err());
    }
}
