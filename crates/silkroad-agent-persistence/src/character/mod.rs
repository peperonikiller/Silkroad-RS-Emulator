mod postgres;
mod quest;

pub use quest::{
    advance as advance_quest, quest_day, quest_now, Next as QuestNext, QuestInventorySlot, QuestJobGain, QuestLimit, QuestState, QuestTerms,
    QuestTransition, QuestWriteResult, SavedPoints, SavedProgression, SavedStats, StoredQuest, TemplePoints,
};
use chrono::{DateTime, Utc};
use sqlx::PgPool;

#[derive(Clone)]
pub struct CharacterPersistence {
    pool: PgPool,
}

impl CharacterPersistence {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub async fn character_list(&self, owner: CharacterOwner) -> Result<Vec<ListedCharacter>, CharacterReadError> {
        postgres::load_character_list(&self.pool, owner).await
    }

    pub async fn world_join(&self, owner: CharacterOwner, name: &str) -> Result<WorldJoinCharacter, WorldJoinError> {
        postgres::load_world_join(&self.pool, owner, name).await
    }

    pub async fn transition_quest(
        &self, owner: CharacterOwner, character: u32, id: u32, action: QuestTransition, inventory: Vec<QuestInventorySlot>,
    ) -> Result<QuestWriteResult, CharacterReadError> {
        self.transition_quest_on(owner, character, id, action, inventory, QuestTerms::default()).await
    }

    /// The same for a quest that can be repeated or belongs to a job.
    pub async fn transition_quest_on(
        &self, owner: CharacterOwner, character: u32, id: u32, action: QuestTransition,
        inventory: Vec<QuestInventorySlot>, terms: QuestTerms,
    ) -> Result<QuestWriteResult, CharacterReadError> {
        quest::transition(&self.pool, owner, character, id, action, inventory, terms).await
    }

    pub async fn save_progression(&self, character: u32, snapshot: SavedProgression) -> Result<(), CharacterReadError> {
        quest::save_progression(&self.pool, character, snapshot).await
    }

    /// Remember whether the character shows the Beginner's Mark. False if it is not theirs.
    pub async fn save_beginner_mark(
        &self, owner: CharacterOwner, character: u32, shown: bool,
    ) -> Result<bool, sqlx::Error> {
        let result = sqlx::query(
            "UPDATE characters SET beginner_mark = $4
             WHERE id = $1 AND user_id = $2 AND server_id = $3 AND deletion_end IS NULL",
        )
        .bind(i64::from(character))
        .bind(owner.user_id)
        .bind(i32::from(owner.server_id))
        .bind(shown)
        .execute(&self.pool).await?;
        Ok(result.rows_affected() == 1)
    }

    /// The client sends one or more newly viewed guide bits, not a replacement mask.
    pub async fn mark_guide_seen(
        &self, owner: CharacterOwner, character: u32, flags: u64,
    ) -> Result<Option<u64>, sqlx::Error> {
        let mask: Option<i64> = sqlx::query_scalar(
            "UPDATE characters SET guide_flags = guide_flags | $4
             WHERE id = $1 AND user_id = $2 AND server_id = $3 AND deletion_end IS NULL
             RETURNING guide_flags",
        )
        .bind(i64::from(character))
        .bind(owner.user_id)
        .bind(i32::from(owner.server_id))
        .bind(flags as i64)
        .fetch_optional(&self.pool).await?;
        Ok(mask.map(|value| value as u64))
    }

    // Switch and config messages can arrive together. Independent conflict
    // updates ensure that neither writer can revert the other one's fields.
    pub async fn save_potion_switch(
        &self, owner: CharacterOwner, character: u32, enabled: bool, empty_config: &[u8],
    ) -> Result<bool, sqlx::Error> {
        let update = sqlx::query(
            "INSERT INTO character_macro_settings (character_id, section, config, potion_enabled)
             SELECT id, 0, $4, $5 FROM characters
             WHERE id = $1 AND user_id = $2 AND server_id = $3 AND deletion_end IS NULL
             ON CONFLICT (character_id, section) DO UPDATE
             SET potion_enabled = EXCLUDED.potion_enabled",
        )
        .bind(i64::from(character))
        .bind(owner.user_id)
        .bind(i32::from(owner.server_id))
        .bind(empty_config)
        .bind(enabled)
        .execute(&self.pool).await?;
        Ok(update.rows_affected() == 1)
    }

    pub async fn save_macro_settings(
        &self, owner: CharacterOwner, character: u32, section: u8, header_option: Option<u8>, config: &[u8],
    ) -> Result<bool, sqlx::Error> {
        let update = sqlx::query(
            "INSERT INTO character_macro_settings (character_id, section, header_option, config)
             SELECT id, $4, $5, $6 FROM characters
             WHERE id = $1 AND user_id = $2 AND server_id = $3 AND deletion_end IS NULL
             ON CONFLICT (character_id, section) DO UPDATE
             SET config = EXCLUDED.config, header_option = EXCLUDED.header_option",
        )
        .bind(i64::from(character))
        .bind(owner.user_id)
        .bind(i32::from(owner.server_id))
        .bind(i16::from(section))
        .bind(header_option.map(i16::from))
        .bind(config)
        .execute(&self.pool).await?;
        Ok(update.rows_affected() == 1)
    }

    pub async fn is_name_available(&self, server_id: u16, name: &str) -> Result<bool, CharacterWriteError> {
        postgres::is_name_available(&self.pool, server_id, name).await
    }

    pub async fn create(&self, character: NewCharacter) -> Result<(), CharacterWriteError> {
        postgres::create_character(&self.pool, character).await
    }

    pub async fn start_deletion(
        &self,
        owner: CharacterOwner,
        name: &str,
        deletion_minutes: u32,
    ) -> Result<bool, CharacterWriteError> {
        postgres::start_character_deletion(&self.pool, owner, name, deletion_minutes).await
    }

    pub async fn restore(&self, owner: CharacterOwner, name: &str) -> Result<bool, CharacterWriteError> {
        postgres::restore_character(&self.pool, owner, name).await
    }

    pub async fn record_logout(&self, character_id: u32) -> Result<(), CharacterWriteError> {
        postgres::record_character_logout(&self.pool, character_id).await
    }

    pub async fn set_return_point(
        &self,
        owner: CharacterOwner,
        character_id: u32,
        previous: Option<u16>,
        teleport_id: u16,
    ) -> Result<bool, CharacterWriteError> {
        postgres::set_return_point(&self.pool, owner, character_id, previous, teleport_id).await
    }
}

#[derive(Clone, Copy, Debug)]
pub struct CharacterOwner {
    pub user_id: i32,
    pub server_id: u16,
}

/// The character selection offers four places per account and server. Characters
/// waiting for their deletion can be restored, so they keep their place.
const MAX_CHARACTERS: i64 = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CharacterRace {
    Chinese,
    European,
}

#[derive(Clone, Debug)]
pub struct NewCharacter {
    pub owner: CharacterOwner,
    pub name: String,
    pub race: CharacterRace,
    pub reference_id: u32,
    pub scale: u8,
    pub level: u8,
    pub max_level: u8,
    pub strength: u16,
    pub intelligence: u16,
    pub stat_points: u16,
    pub current_hp: u32,
    pub current_mp: u32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub region: u16,
    pub beginner_mark: bool,
    pub gold: u64,
    pub items: Vec<NewCharacterItem>,
}

#[derive(Clone, Debug)]
pub struct NewCharacterItem {
    pub reference_id: u32,
    pub upgrade_level: u8,
    pub variance: Option<u64>,
    pub slot: u8,
    pub amount: u16,
}

#[derive(Clone, Debug)]
pub struct ListedCharacter {
    pub id: u32,
    pub name: String,
    pub reference_id: u32,
    pub scale: u8,
    pub level: u8,
    pub experience: u64,
    pub skill_points: u32,
    pub strength: u16,
    pub intelligence: u16,
    pub stat_points: u16,
    pub current_hp: u32,
    pub current_mp: u32,
    pub region: u16,
    pub deletion_end: Option<DateTime<Utc>>,
    pub last_logout: Option<DateTime<Utc>>,
    pub equipped_items: Vec<CharacterListItem>,
}

#[derive(Clone, Debug)]
pub struct CharacterListItem {
    pub slot: u8,
    pub reference_id: u32,
    pub upgrade_level: u8,
}

#[derive(Clone, Debug)]
pub struct WorldJoinCharacter {
    pub id: u32,
    pub name: String,
    pub race: CharacterRace,
    pub reference_id: u32,
    pub scale: u8,
    pub level: u8,
    pub max_level: u8,
    pub experience: u64,
    pub skill_points: u32,
    pub skill_experience: u32,
    pub strength: u16,
    pub intelligence: u16,
    pub stat_points: u16,
    pub current_hp: u32,
    pub current_mp: u32,
    pub berserk_points: u8,
    /// Rank of the berserk mode, 0 before the first quest that gives one.
    pub berserk_level: u8,
    pub gold: u64,
    pub beginner_mark: bool,
    pub game_master: bool,
    pub return_teleport_id: Option<u16>,
    pub reverse_points: [Option<SavedLocation>; 5],
    pub location: SavedLocation,
    pub items: Vec<CharacterWorldItem>,
    pub masteries: Vec<(u32, u8)>,
    pub skills: Vec<(u32, u8)>,
    pub hotbar: Vec<(u8, u8, u32)>,
    pub quests: Vec<StoredQuest>,
    /// Quests that count for the whole account, with the day of the last turn-in.
    pub account_quests: Vec<(u32, i32)>,
    /// Theme, pages and beginning of what is in the collection book.
    pub collections: Vec<(u32, u32, chrono::DateTime<chrono::Utc>)>,
    pub mall_bag_expanded: bool,
    pub academy_xp: u64,
    pub macro_settings: Vec<(i16, Vec<u8>, bool)>,
    pub guide_flags: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct SavedLocation {
    pub region: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub heading: u16,
}

#[derive(Clone, Debug)]
pub struct CharacterWorldItem {
    pub magic: [u64; 11],
    pub advanced: u8,
    pub sockets: [i64; 3],
    pub durability: Option<u32>,
    pub reference_id: u32,
    pub upgrade_level: u8,
    pub variance: Option<u64>,
    pub slot: u8,
    pub amount: u16,
}

#[derive(Debug, thiserror::Error)]
pub enum CharacterReadError {
    #[error("character database query failed")]
    Database(#[from] sqlx::Error),
    #[error("character {character_id} contains invalid {field}: {reason}")]
    InvalidStoredData {
        character_id: i32,
        field: &'static str,
        reason: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum CharacterWriteError {
    #[error("character database query failed: {0}")]
    Database(#[from] sqlx::Error),
    #[error("character value for {field} is outside the database range")]
    ValueOutOfRange { field: &'static str },
    #[error("character name is already used on this server")]
    NameTaken,
    #[error("account already has the maximum number of characters on this server")]
    TooManyCharacters,
}

#[derive(Debug, thiserror::Error)]
pub enum WorldJoinError {
    #[error("character was not found")]
    NotFound,
    #[error("character is pending deletion")]
    PendingDeletion,
    #[error(transparent)]
    Read(#[from] CharacterReadError),
}

pub(super) fn invalid_value(
    character_id: i32,
    field: &'static str,
    value: impl std::fmt::Display,
) -> CharacterReadError {
    CharacterReadError::InvalidStoredData {
        character_id,
        field,
        reason: format!("value {value} is outside the supported range"),
    }
}
