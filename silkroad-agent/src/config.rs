use crate::game::events::schedule::Schedule;
use bevy::prelude::*;
use config::{ConfigError, FileFormat};
use log::LevelFilter;
use once_cell::sync::Lazy;
use serde::Deserialize;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, PgPool};
use std::net::Ipv4Addr;
use std::ops::RangeInclusive;
use tracing::debug;

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct DbOptions {
    pub(crate) host: String,
    pub(crate) port: Option<u16>,
    pub(crate) user: String,
    pub(crate) password: String,
    pub(crate) database: String,
    pub(crate) max_connections: Option<u32>,
}

impl DbOptions {
    pub(crate) async fn create_pool(&self) -> Result<PgPool, sqlx::Error> {
        let mut options = PgPoolOptions::new();
        if let Some(max_conn) = &self.max_connections {
            options = options.max_connections(*max_conn);
        }

        debug!(username = ?self.user, host = ?self.host, database = ?self.database, "Connecting to db");

        let mut connect_options = PgConnectOptions::new()
            .username(&self.user)
            .password(&self.password)
            .host(&self.host)
            .database(&self.database)
            .log_statements(LevelFilter::Debug);
        // Without a port in the settings, PGPORT counts, then 5432.
        if let Some(port) = self.port {
            connect_options = connect_options.port(port);
        }

        options.connect_with(connect_options).await
    }
}

#[derive(Deserialize, Default, Clone, Resource)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct GameConfig {
    #[serde(default)]
    pub(crate) caravans: crate::game::jobs::Rates,
    pub(crate) max_level: u8,
    pub(crate) client_timeout: u8,
    pub(crate) logout_duration: u8,
    pub(crate) join_notice: Option<String>,
    pub(crate) data_location: String,
    pub(crate) desired_ticks: u32,
    pub(crate) deletion_time: u32,
    pub(crate) spawner: SpawnOptions,
    pub(crate) max_follow_distance: f32,
    pub(crate) masteries: MasteryConfig,
    pub(crate) persist_interval: u64,
    pub(crate) drop: DropConfig,
    pub(crate) loot: LootConfig,
    pub(crate) starter_gear: StarterGearConfig,
    #[serde(default)]
    pub(crate) disabled_regions: std::collections::HashSet<u16>,
    #[serde(default = "unique_spawns_enabled")]
    pub(crate) unique_spawns_enabled: bool,
    /// Seconds that players get to leave after a shutdown request.
    #[serde(default = "default_shutdown_grace")]
    pub(crate) shutdown_grace: u64,
    /// Seconds that the final saves may take before the server gives up.
    #[serde(default = "default_shutdown_save_timeout")]
    pub(crate) shutdown_save_timeout: u64,
    /// Systems that have not passed a test with the official client yet.
    #[serde(default)]
    pub(crate) systems: SystemsConfig,
    /// Percent of a level's experience that a death by a monster costs.
    #[serde(default = "death_experience_loss")]
    pub(crate) death_experience_loss: u8,
    /// Milliseconds that a character stands still for a pickup. Read it through
    /// `pickup_hold`, which keeps it in bounds.
    #[serde(default = "pickup_delay_ms")]
    pub(crate) pickup_delay_ms: u16,
    /// Optional local balance rules without authoritative server evidence.
    #[serde(default)]
    pub(crate) fellow_local_rates: bool,
    /// The fights in the dungeons. Without them every dungeon is closed.
    #[serde(default)]
    pub(crate) dungeons: crate::game::instance::DungeonConfig,
    #[serde(default)]
    pub(crate) events: crate::game::events::config::EventsConfig,
    #[serde(default)]
    pub(crate) arena: crate::game::arena::ArenaConfig,
    #[serde(default)]
    pub(crate) capture_the_flag: crate::game::arena::CaptureConfig,
    #[serde(default)]
    pub(crate) fortress: FortressConfig,
    #[serde(default)]
    pub(crate) guild_mercenaries: crate::game::mercenaries::MercenaryConfig,
    #[serde(default)]
    pub(crate) egypt_temple: crate::game::egypt_temple::TempleConfig,
    /// Which boxes can be opened. Only the recipe box, unless the owner lists others.
    #[serde(default)]
    pub(crate) boxes: crate::game::item_boxes::BoxConfig,
    #[serde(default)]
    pub(crate) gathering: crate::game::gathering::GatheringConfig,
    #[serde(default)]
    pub(crate) treasure_boxes: crate::game::treasure_boxes::TreasureConfig,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct FortressConfig {
    /// First owners by guild name. A fortress that has an owner keeps it.
    #[serde(default)]
    pub(crate) owners: FortressOwners,
    /// When the war runs. No windows at all means never.
    #[serde(default = "war_time")]
    pub(crate) schedule: Schedule,
    /// The fortresses that are fought for.
    #[serde(default = "war_places")]
    pub(crate) fortresses: Vec<FortressName>,
    /// Guilds can apply until this long before the war.
    #[serde(default = "application_end")]
    pub(crate) application_ends_minutes: u16,
    /// What the master of the owning guild pays for each NPC. The window of the
    /// client always shows the numbers of the defaults.
    #[serde(default = "employment_gold")]
    pub(crate) employment_gold: u64,
    #[serde(default = "employment_points")]
    pub(crate) employment_points: u32,
}

impl Default for FortressConfig {
    fn default() -> Self {
        Self {
            owners: default(),
            schedule: war_time(),
            fortresses: war_places(),
            application_ends_minutes: application_end(),
            employment_gold: employment_gold(),
            employment_points: employment_points(),
        }
    }
}

fn death_experience_loss() -> u8 {
    2
}

/// The pickup animation of 1.696 lasts 533 ms. Rounding it up is a local choice.
pub(crate) fn pickup_delay_ms() -> u16 {
    550
}

impl GameConfig {
    /// Never zero: the hold also limits how often a client can pick something up.
    pub(crate) fn pickup_hold(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.pickup_delay_ms.clamp(100, 1_000).into())
    }
}

fn war_time() -> Schedule {
    Schedule::weekly("Sunday", "20:00", "22:00")
}

fn war_places() -> Vec<FortressName> {
    vec![FortressName::Bandit]
}

fn application_end() -> u16 {
    30
}

/// 00D1DB84 and 00D21F2A
fn employment_gold() -> u64 {
    30_000
}

fn employment_points() -> u32 {
    3_000
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum FortressName {
    Jangan = 1,
    Hotan = 3,
    Constantinople = 4,
    Bandit = 6,
}

impl FortressConfig {
    pub(crate) fn takes_part(&self, fortress: u32) -> bool {
        self.fortresses.iter().any(|name| *name as u32 == fortress)
    }

    /// The next war for this fortress. `over` is the beginning of the last one
    /// that is over, which a corrected clock can bring once more.
    pub(crate) fn next_war(
        &self,
        fortress: u32,
        over: Option<chrono::NaiveDateTime>,
        now: chrono::NaiveDateTime,
    ) -> Option<crate::game::events::schedule::Opening> {
        let next = self.schedule.next(now).filter(|_| self.takes_part(fortress))?;
        if Some(next.start) == over { self.schedule.next(next.start) } else { Some(next) }
    }

    /// The war for this fortress that is due now.
    pub(crate) fn due_war(
        &self,
        fortress: u32,
        over: Option<chrono::NaiveDateTime>,
        now: chrono::NaiveDateTime,
    ) -> Option<crate::game::events::schedule::Opening> {
        self.schedule.current(now).filter(|war| self.takes_part(fortress) && Some(war.start) != over)
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub(crate) struct FortressOwners {
    pub(crate) jangan: Option<String>,
    pub(crate) hotan: Option<String>,
    pub(crate) constantinople: Option<String>,
    pub(crate) bandit: Option<String>,
}

/// Every system is on unless its owner turns it off with `<name> = false`.
/// While off, its requests are ignored without a reply, as if it did not exist.
#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "kebab-case", default, deny_unknown_fields)]
pub(crate) struct SystemsConfig {
    pub(crate) companions: bool,
    pub(crate) jobs: bool,
    pub(crate) item_extras: bool,
    /// Only the boxes that `[game.boxes]` names can be opened.
    pub(crate) item_boxes: bool,
    /// Rare finds, boxes, Magic POP wins and alchemy, told to everybody.
    pub(crate) announcements: bool,
    pub(crate) free_pvp: bool,
    pub(crate) stalls: bool,
    pub(crate) consignment: bool,
    pub(crate) party_extras: bool,
    pub(crate) guild_extras: bool,
    pub(crate) academy: bool,
    pub(crate) crafting: bool,
    pub(crate) renaming: bool,
    pub(crate) block_list: bool,
    /// Has no effect. None of the events is built, see docs/systems/events.md.
    pub(crate) events: bool,
    pub(crate) item_links: bool,
    pub(crate) target_support: bool,
    pub(crate) job_progress: bool,
    pub(crate) job_robbery: bool,
    pub(crate) pet_extras: bool,
    /// Has no effect without `companions`.
    pub(crate) fellow_pets: bool,
    pub(crate) avatar_options: bool,
    pub(crate) stall_network: bool,
    pub(crate) titles: bool,
    pub(crate) guild_wars: bool,
    pub(crate) guild_roles: bool,
    pub(crate) guild_crests: bool,
    pub(crate) balloon_event: bool,
    pub(crate) prize_draw: bool,
    pub(crate) survival_arena: bool,
    pub(crate) battle_arena: bool,
    pub(crate) capture_the_flag: bool,
    pub(crate) battlefield_of_infinity: bool,
    pub(crate) dungeon_calls: bool,
    pub(crate) pharaoh_tomb: bool,
    /// Only on a server whose highest level is above 110.
    pub(crate) jupiter_temple: bool,
    /// The Baghdad dungeon and the hideout of Kalia, on a server whose highest level is above 120.
    pub(crate) arabia_dungeon: bool,
    pub(crate) egypt_temple: bool,
    pub(crate) forgotten_world: bool,
    pub(crate) vicious_shadows: bool,
    pub(crate) test_arena: bool,
    /// The copies of a map where a party fights for the quests 141, 276, 287 and 294.
    pub(crate) quest_fights: bool,
    /// Our own places for quest monsters that the client data places nowhere.
    pub(crate) quest_places: bool,
    pub(crate) collection_book: bool,
    /// The quests 420 to 423 of Event So-Ok.
    pub(crate) weekend_gifts: bool,
    pub(crate) fortress_war: bool,
    /// Has no effect without `fortress-war`.
    pub(crate) siege_vehicles: bool,
    pub(crate) guild_mercenaries: bool,
    pub(crate) caves: bool,
    pub(crate) weather: bool,
    /// The bar while a quest item gathers something. Without it the item works at once.
    pub(crate) gathering: bool,
    /// The scenes that the client plays for quests: the summoning rituals and the White Viper story.
    pub(crate) scenes: bool,
    /// The window with the rewards instead of the question at the end of a quest.
    pub(crate) reward_window: bool,
    /// The four boxes on level 2 of the Tomb of Qin-Shi.
    pub(crate) treasure_boxes: bool,
}

impl SystemsConfig {
    const fn all(on: bool) -> Self {
        Self {
            companions: on,
            jobs: on,
            item_extras: on,
            item_boxes: on,
            announcements: on,
            free_pvp: on,
            stalls: on,
            consignment: on,
            party_extras: on,
            guild_extras: on,
            academy: on,
            crafting: on,
            renaming: on,
            block_list: on,
            events: on,
            item_links: on,
            target_support: on,
            job_progress: on,
            job_robbery: on,
            pet_extras: on,
            fellow_pets: on,
            avatar_options: on,
            stall_network: on,
            titles: on,
            guild_wars: on,
            guild_roles: on,
            guild_crests: on,
            balloon_event: on,
            prize_draw: on,
            survival_arena: on,
            battle_arena: on,
            capture_the_flag: on,
            battlefield_of_infinity: on,
            dungeon_calls: on,
            pharaoh_tomb: on,
            jupiter_temple: on,
            arabia_dungeon: on,
            egypt_temple: on,
            forgotten_world: on,
            vicious_shadows: on,
            test_arena: on,
            quest_fights: on,
            quest_places: on,
            collection_book: on,
            weekend_gifts: on,
            fortress_war: on,
            siege_vehicles: on,
            guild_mercenaries: on,
            caves: on,
            weather: on,
            gathering: on,
            scenes: on,
            reward_window: on,
            treasure_boxes: on,
        }
    }

    /// Also the base for a test of a single system.
    #[cfg(test)]
    pub(crate) const NONE: Self = Self::all(false);
}

impl Default for SystemsConfig {
    fn default() -> Self {
        Self::all(true)
    }
}

fn default_shutdown_grace() -> u64 {
    30
}

fn default_shutdown_save_timeout() -> u64 {
    60
}

fn unique_spawns_enabled() -> bool {
    true
}

#[derive(Deserialize, Default, Clone)]
pub(crate) struct SpawnOptions {
    pub(crate) radius: f32,
    pub(crate) amount: usize,
    pub(crate) unique: UniqueOptions,
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct UniqueOptions {
    pub(crate) tiger_woman: UniqueSpawnOptions,
    pub(crate) uruchi: UniqueSpawnOptions,
    pub(crate) isyutaru: UniqueSpawnOptions,
    pub(crate) bonelord: UniqueSpawnOptions,
}

#[derive(Deserialize, Default, Clone)]
pub(crate) struct UniqueSpawnOptions {
    pub(crate) min: usize,
    pub(crate) max: usize,
}

impl UniqueSpawnOptions {
    pub(crate) fn spawn_range(&self) -> RangeInclusive<usize> {
        self.min..=self.max
    }
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct MasteryConfig {
    pub(crate) european_per_level: u16,
    pub(crate) chinese_per_level: u16,
    pub(crate) european: Vec<ConfiguredMastery>,
    pub(crate) chinese: Vec<ConfiguredMastery>,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct ConfiguredMastery {
    pub(crate) ref_id: u16,
    pub(crate) secondary_id: Option<u8>,
}

#[derive(Deserialize, Default, Clone)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct DropConfig {
    pub(crate) experience: f32,
    pub(crate) sp_experience: f32,
}

/// Operational settings for the custom loot table system.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case", default)]
pub(crate) struct LootConfig {
    /// Directory containing loot definition `.ron` files. Relative to the
    /// server process working directory.
    pub(crate) directory: String,
    /// Global multiplier on expected successful pool selections.
    pub(crate) rate: f64,
    /// Maximum levels the credited killer may exceed the monster for ordinary loot.
    pub(crate) monster_drop_level_gap: u8,
    /// Roll white stats and blue options on monster equipment, with local odds.
    pub(crate) local_drop_stats: bool,
    /// Opt in to the documented community estimates for selected quest collections.
    pub(crate) community_quest_rates: bool,
}

impl Default for LootConfig {
    fn default() -> Self {
        Self {
            directory: String::from("configs/loot"),
            rate: 1.0,
            monster_drop_level_gap: 6,
            local_drop_stats: true,
            community_quest_rates: false,
        }
    }
}

/// Operational settings for starter gear definitions.
#[derive(Deserialize, Clone)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct StarterGearConfig {
    /// Directory containing starter gear `.ron` files.
    pub(crate) directory: String,
}

impl Default for StarterGearConfig {
    fn default() -> Self {
        Self {
            directory: String::from("configs/starter-gear"),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct GameServerConfig {
    pub(crate) listen_port: u16,
    pub(crate) listen_address: String,
    pub(crate) external_address: Option<String>,
    pub(crate) server_id: u16,
    pub(crate) rpc_address: String,
    pub(crate) rpc_listen_address: Option<Ipv4Addr>,
    pub(crate) rpc_port: u16,
    pub(crate) max_player_count: u16,
    pub(crate) database: DbOptions,
    pub(crate) game: GameConfig,
    pub(crate) region: String,
    pub(crate) name: String,
}

static DEFAULT_CONFIG: &str = include_str!("../conf/default.toml");

/// The fights of the Battlefield of Infinity. A fight in the file of the server takes the place of
/// the one with the same name.
const BATTLEFIELDS: &str = include_str!("../../config-templates/battlefields.toml");

impl GameServerConfig {
    pub(crate) fn load() -> Result<Self, ConfigError> {
        let mut builder = config::Config::builder()
            .add_source(config::File::from_str(DEFAULT_CONFIG, FileFormat::Toml))
            .add_source(config::File::from_str(BATTLEFIELDS, FileFormat::Toml))
            .add_source(config::File::with_name("configs/agent_server"))
            .add_source(config::Environment::with_prefix("SKRILLAX_AGENT").separator("_"));
        if let Some(settings) = std::env::var_os("SKRILLAX_SMC_SETTINGS") {
            builder = builder.add_source(config::File::new(&settings.to_string_lossy(), FileFormat::Json));
        }
        let config = builder.build()?.try_deserialize::<Self>()?;
        if !(1..=10_000).contains(&config.max_player_count) {
            return Err(ConfigError::Message("max-player-count must be 1 through 10000".into()));
        }
        Ok(config)
    }
}

pub(crate) fn get_config() -> &'static GameServerConfig {
    &CONFIG
}

static CONFIG: Lazy<GameServerConfig> = Lazy::new(|| GameServerConfig::load().expect("Should be able to load config"));

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Defaults {
        game: GameDefaults,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "kebab-case")]
    struct GameDefaults {
        masteries: MasteryConfig,
        starter_gear: StarterGearConfig,
    }

    #[test]
    fn shipped_starter_gear_configuration_uses_the_project_directory() {
        let defaults: Defaults = config::Config::builder()
            .add_source(config::File::from_str(DEFAULT_CONFIG, FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize()
            .unwrap();

        assert_eq!(defaults.game.starter_gear.directory, "configs/starter-gear");
    }

    #[test]
    fn local_rates_require_explicit_opt_in() {
        let load = |extra: &str| {
            config::Config::builder()
                .add_source(config::File::from_str(DEFAULT_CONFIG, FileFormat::Toml))
                .add_source(config::File::from_str(extra, FileFormat::Toml))
                .set_override("game.data-location", "./Silkroad").unwrap()
                .build().unwrap().get::<GameConfig>("game").unwrap()
        };
        let settings = load("");
        assert!(settings.systems.fellow_pets);
        assert!(!settings.fellow_local_rates);
        assert!(load("[game]\nfellow-local-rates = true").fellow_local_rates);
    }

    #[test]
    fn every_system_is_on_until_it_is_turned_off_by_name() {
        let load = |text: &str| {
            config::Config::builder()
                .add_source(config::File::from_str(text, FileFormat::Toml))
                .build()
                .unwrap()
                .try_deserialize::<SystemsConfig>()
        };
        let all = |systems: &SystemsConfig, on: bool| {
            let list = format!("{systems:?}");
            let (wanted, other) = if on { (": true", ": false") } else { (": false", ": true") };
            assert!(list.contains(wanted) && !list.contains(other), "{list}");
        };
        all(&load("").unwrap(), true);
        all(&GameConfig::default().systems, true);
        // The section is not in the shipped defaults, and the template names every switch.
        #[derive(Deserialize)]
        struct Whole {
            game: Section,
        }
        #[derive(Deserialize)]
        struct Section {
            #[serde(default)]
            systems: SystemsConfig,
        }
        let whole = |text: &str| {
            let source = config::File::from_str(text, FileFormat::Toml);
            config::Config::builder().add_source(source).build().unwrap().try_deserialize::<Whole>().unwrap()
        };
        all(&whole(DEFAULT_CONFIG).game.systems, true);
        let template = include_str!("../../config-templates/agent_server.toml");
        let (_, section) = template.split_once("# [game.systems]").unwrap();
        let named: String = section.lines().filter_map(|line| line.strip_prefix("# ")).map(|line| format!("{line}\n")).collect();
        all(&load(&named).unwrap(), false);
        all(&SystemsConfig::NONE, false);

        let one = load("block-list = false").unwrap();
        assert!(!one.block_list && one.stalls && one.companions);
        assert!(load("stals = false").is_err(), "a misspelled name must not be ignored");
    }

    #[test]
    fn shipped_mastery_configuration_preserves_current_race_defaults() {
        let defaults: Defaults = config::Config::builder()
            .add_source(config::File::from_str(DEFAULT_CONFIG, FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize()
            .unwrap();
        let configured = |mastery: &ConfiguredMastery| (mastery.ref_id, mastery.secondary_id);

        assert_eq!(
            defaults
                .game
                .masteries
                .chinese
                .iter()
                .map(configured)
                .collect::<Vec<_>>(),
            vec![
                (257, None),
                (258, None),
                (259, None),
                (277, Some(0)),
                (277, Some(1)),
                (277, Some(2)),
                (276, None), // Recovery
            ]
        );
        assert_eq!(
            defaults
                .game
                .masteries
                .european
                .iter()
                .map(configured)
                .collect::<Vec<_>>(),
            vec![
                (513, None),
                (514, None),
                (515, None),
                (516, None),
                (517, None),
                (518, None),
            ]
        );
    }
}
