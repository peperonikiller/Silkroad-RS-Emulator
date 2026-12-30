//! `[game.arena]`. Everything has a default, so the arenas work without it.
use crate::game::events::rewards::{Reward, Rewards};
use crate::game::events::schedule::Schedule;
use chrono::NaiveDateTime;
use serde::Deserialize;
use silkroad_data::itemdata::RefItemData;
use silkroad_data::DataMap;
use silkroad_protocol::battle_arena::ArenaType;

/// The daily limit counts under this name in `account_event_claims`.
pub(super) const CLAIM: &str = "arena";
/// "Capture the Flag" has a limit of its own.
pub(super) const CAPTURE_CLAIM: &str = "capture-the-flag";

/// How the teams of the battle arena are formed.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Teams {
    Random,
    Party,
    Guild,
    Job,
}

impl Teams {
    pub(super) fn kind(self) -> ArenaType {
        match self {
            Self::Random => ArenaType::Random,
            Self::Party => ArenaType::Party,
            Self::Guild => ArenaType::Guild,
            Self::Job => ArenaType::Job,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct ArenaConfig {
    /// Styria uses separate registration windows. An empty list keeps it closed.
    pub styria: Schedule,
    pub styria_client_rewards: bool,
    /// Regular battle and survival arena windows.
    pub schedule: Schedule,
    pub min_level: u8,
    /// Finished matches a day that bring the characters of one account a reward.
    pub daily_rewards: u32,
    /// Arena coins come with a reward, see `payout`.
    pub coins: bool,
    /// EXP for a match of the battle arena, see `payout`.
    pub experience: bool,
    /// One entry is drawn after each match.
    pub win_rewards: Rewards,
    /// For a draw and for the losing side.
    pub other_rewards: Rewards,
    /// The registrations of the battle arena take turns in this order.
    pub teams: Vec<Teams>,
    /// How long the battle arena takes registrations before each match.
    pub registration_minutes: u64,
    pub battle_minutes: u64,
    /// Longest time of one round in the survival arena.
    pub round_minutes: u64,
    /// Members that a party needs for the battle arena.
    pub party_size: usize,
    /// Members that a guild needs for the battle arena.
    pub guild_size: usize,
    /// How long the survival arena waits for a full match before it takes
    /// a smaller one.
    pub fill_seconds: u64,
}

impl Default for ArenaConfig {
    fn default() -> Self {
        let hp = |amount, chance| Reward::item("ITEM_ETC_HP_POTION_03", amount, chance);
        let mp = |amount, chance| Reward::item("ITEM_ETC_MP_POTION_03", amount, chance);
        let scrolls = Reward::item("ITEM_ETC_SCROLL_RETURN_02", 2, 0.2);
        Self {
            styria: Schedule::default(),
            styria_client_rewards: false,
            schedule: Schedule::daily("19:00", "22:00"),
            min_level: 20,
            daily_rewards: 5,
            coins: true,
            experience: true,
            win_rewards: Rewards::new(vec![Reward::gold(10_000, 0.3), hp(20, 0.25), mp(20, 0.25), scrolls]),
            other_rewards: Rewards::new(vec![Reward::gold(3_000, 0.4), hp(10, 0.3), mp(10, 0.3)]),
            teams: vec![Teams::Random, Teams::Party, Teams::Guild, Teams::Job],
            registration_minutes: 10,
            battle_minutes: 10,
            round_minutes: 5,
            party_size: 4,
            guild_size: 9,
            fill_seconds: 120,
        }
    }
}

impl ArenaConfig {
    /// When the opening that contains `now` ends, or `None` while closed.
    pub(super) fn open_until(&self, now: NaiveDateTime) -> Option<NaiveDateTime> {
        self.schedule.current(now).map(|opening| opening.end)
    }

    /// Call this when the agent starts.
    pub(crate) fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        if self.daily_rewards > 1000 {
            return Err(format!("daily-rewards is {}, which is more than 1000", self.daily_rewards));
        }
        for (name, list) in [("win-rewards", &self.win_rewards), ("other-rewards", &self.other_rewards)] {
            list.check(items).map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(())
    }
}

/// `[game.capture-the-flag]`
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct CaptureConfig {
    /// When players can register. The match begins when a window ends.
    pub schedule: Schedule,
    pub min_level: u8,
    /// The client shows a timer of 20 minutes, so it cannot be longer.
    pub match_minutes: u64,
    /// Fewer players call the match off.
    pub min_players: usize,
    /// Finished matches a day that bring the characters of one account a reward.
    pub daily_rewards: u32,
    pub win_rewards: Rewards,
    /// For a draw and for the losing side.
    pub other_rewards: Rewards,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        let ArenaConfig { win_rewards, other_rewards, .. } = ArenaConfig::default();
        Self {
            schedule: Schedule::repeating(120, 10),
            min_level: 20,
            match_minutes: 20,
            min_players: 2,
            daily_rewards: 3,
            win_rewards,
            other_rewards,
        }
    }
}

impl CaptureConfig {
    /// Call this when the agent starts.
    pub(crate) fn check(&self, items: &DataMap<RefItemData>) -> Result<(), String> {
        if !(1..=20).contains(&self.match_minutes) {
            return Err(format!("match-minutes is {}, which is not between 1 and 20", self.match_minutes));
        }
        if self.daily_rewards > 1000 {
            return Err(format!("daily-rewards is {}, which is more than 1000", self.daily_rewards));
        }
        for (name, list) in [("win-rewards", &self.win_rewards), ("other-rewards", &self.other_rewards)] {
            list.check(items).map_err(|error| format!("{name}: {error}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::spend_item::ticket;

    fn read(text: &str) -> Result<ArenaConfig, config::ConfigError> {
        config::Config::builder()
            .add_source(config::File::from_str(text, config::FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize()
    }

    fn read_capture(text: &str) -> Result<CaptureConfig, config::ConfigError> {
        let source = config::File::from_str(text, config::FileFormat::Toml);
        config::Config::builder().add_source(source).build().unwrap().try_deserialize()
    }

    fn at(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S").unwrap()
    }

    fn items() -> DataMap<RefItemData> {
        let codes = ["ITEM_ETC_HP_POTION_03", "ITEM_ETC_MP_POTION_03", "ITEM_ETC_SCROLL_RETURN_02"];
        let item = |(id, code): (usize, &&str)| {
            let mut item = ticket(id as u32 + 4, code, 1).reference.clone();
            item.max_stack_size = 50;
            item
        };
        DataMap::new(codes.iter().enumerate().map(item).collect())
    }

    #[test]
    fn the_arenas_open_every_evening() {
        let config = ArenaConfig::default();
        assert_eq!(config.open_until(at("2026-12-23 18:59:59")), None);
        assert_eq!(config.open_until(at("2026-12-23 19:00:00")), Some(at("2026-12-23 22:00:00")));
        assert_eq!(config.open_until(at("2026-12-23 21:59:59")), Some(at("2026-12-23 22:00:00")));
        assert_eq!(config.open_until(at("2026-12-23 22:00:00")), None);
        assert_eq!(config.open_until(at("2026-12-24 19:00:00")), Some(at("2026-12-24 22:00:00")));
    }

    #[test]
    fn an_opening_may_cross_midnight() {
        let config = read("schedule = [{ from = \"22:00\", to = \"01:00\" }]").unwrap();
        assert_eq!(config.open_until(at("2026-12-23 21:59:59")), None);
        for inside in ["2026-12-23 22:00:00", "2026-12-24 00:00:00", "2026-12-24 00:59:59"] {
            assert_eq!(config.open_until(at(inside)), Some(at("2026-12-24 01:00:00")), "{inside}");
        }
        assert_eq!(config.open_until(at("2026-12-24 01:00:00")), None);
        assert_eq!(read("schedule = []").unwrap().open_until(at("2026-12-23 20:00:00")), None);
        assert!(read("schedule = [{ from = \"25:00\", to = \"26:00\" }]").is_err());
    }

    #[test]
    fn a_partial_section_keeps_the_other_defaults() {
        let config = read("daily-rewards = 1\nwin-rewards = [{ gold = 2 }]").unwrap();
        assert_eq!((config.daily_rewards, &config.schedule), (1, &ArenaConfig::default().schedule));
        assert_eq!(config.win_rewards, Rewards::new(vec![Reward::gold(2, 1.0)]));
        assert!(read("dayly-rewards = 1").is_err());
    }

    #[test]
    fn the_flag_event_opens_every_two_hours_for_ten_minutes() {
        let config = CaptureConfig::default();
        let opening = config.schedule.current(at("2026-12-23 14:09:59")).unwrap();
        assert_eq!((opening.start, opening.end), (at("2026-12-23 14:00:00"), at("2026-12-23 14:10:00")));
        for closed in ["2026-12-23 14:10:00", "2026-12-23 15:00:00"] {
            assert!(config.schedule.current(at(closed)).is_none(), "{closed}");
        }
    }

    #[test]
    fn the_template_shows_the_defaults_of_the_flag_event() {
        let template = include_str!("../../../../config-templates/agent_server.toml").replace('\r', "");
        let (_, example) = template.split_once("# [game.capture-the-flag]\n").unwrap();
        let (example, _) = example.split_once("# End of the capture example.").unwrap();
        let text: String = example.lines().filter_map(|line| line.strip_prefix("# ")).map(|line| format!("{line}\n")).collect();
        let config = read_capture(&text).unwrap();
        assert_eq!(format!("{config:?}"), format!("{:?}", CaptureConfig::default()));
        assert_eq!(config.check(&items()), Ok(()));
        for wrong in ["match-minutes = 21", "match-minutes = 0", "win-rewards = [{ item = \"SWORD\" }]"] {
            assert!(read_capture(wrong).unwrap().check(&items()).is_err(), "{wrong}");
        }
        assert!(read_capture("minutes = 5").is_err());
    }

    #[test]
    fn the_template_shows_the_defaults_and_wrong_rewards_are_refused() {
        let template = include_str!("../../../../config-templates/agent_server.toml").replace('\r', "");
        let (_, example) = template.split_once("# [game.arena]\n").unwrap();
        let (example, _) = example.split_once("# End of the arena example.").unwrap();
        let text: String = example.lines().filter_map(|line| line.strip_prefix("# ")).map(|line| format!("{line}\n")).collect();
        let config = read(&text).unwrap();
        assert_eq!(format!("{config:?}"), format!("{:?}", ArenaConfig::default()));
        assert_eq!(config.check(&items()), Ok(()));
        for wrong in ["daily-rewards = 5000", "win-rewards = [{ item = \"SWORD\" }]", "other-rewards = [{ gold = 0 }]"] {
            assert!(read(wrong).unwrap().check(&items()).is_err(), "{wrong}");
        }
    }
}
