use super::{
    invalid_value, CharacterListItem, CharacterOwner, CharacterRace, CharacterReadError, CharacterWorldItem,
    CharacterWriteError, ListedCharacter, NewCharacter, SavedLocation, WorldJoinCharacter, WorldJoinError,
    MAX_CHARACTERS,
};
use crate::inventory_slots::{client_slot, storage_slot};
use chrono::{DateTime, Utc};
use sqlx::{PgExecutor, PgPool, Postgres, Transaction};
use std::collections::HashMap;
use std::fmt::Display;

#[derive(sqlx::Type, Clone, Copy)]
#[sqlx(type_name = "race")]
#[sqlx(rename_all = "lowercase")]
enum DbRace {
    Chinese,
    European,
}

impl From<DbRace> for CharacterRace {
    fn from(value: DbRace) -> Self {
        match value {
            DbRace::Chinese => Self::Chinese,
            DbRace::European => Self::European,
        }
    }
}

impl From<CharacterRace> for DbRace {
    fn from(value: CharacterRace) -> Self {
        match value {
            CharacterRace::Chinese => Self::Chinese,
            CharacterRace::European => Self::European,
        }
    }
}

struct CharacterListRow {
    id: i32,
    charname: String,
    character_type: i32,
    scale: i16,
    level: i16,
    exp: i64,
    sp: i32,
    strength: i16,
    intelligence: i16,
    stat_points: i16,
    current_hp: i32,
    current_mp: i32,
    region: i16,
    deletion_end: Option<DateTime<Utc>>,
    last_logout: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct CharacterListItemRow {
    character_id: i32,
    item_obj_id: i32,
    upgrade_level: i16,
    slot: i16,
}

struct WorldJoinRow {
    id: i32,
    charname: String,
    race: DbRace,
    character_type: i32,
    scale: i16,
    level: i16,
    max_level: i16,
    exp: i64,
    sp: i32,
    sp_exp: i32,
    strength: i16,
    intelligence: i16,
    stat_points: i16,
    current_hp: i32,
    current_mp: i32,
    x: f32,
    y: f32,
    z: f32,
    rotation: i16,
    region: i16,
    berserk_points: i16,
    gold: i64,
    beginner_mark: bool,
    gm: bool,
    deletion_end: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct WorldItemRow {
    magic: Vec<i64>,
    advanced: i16,
    sockets: Vec<i64>,
    durability: Option<i32>,
    item_obj_id: i32,
    upgrade_level: i16,
    variance: Option<i64>,
    slot: i16,
    amount: i16,
}

struct MasteryRow {
    mastery_id: i32,
    level: i16,
}

struct SkillRow {
    skill_group_id: i32,
    level: i16,
}

struct HotbarRow {
    slot: i16,
    kind: i16,
    data: i32,
}

/// Created by migration 20261226000001.
const UNIQUE_NAME_INDEX: &str = "characters_server_id_lower_charname_uindex";

pub(super) async fn is_name_available(
    executor: impl PgExecutor<'_>,
    server_id: u16,
    name: &str,
) -> Result<bool, CharacterWriteError> {
    // Nobody may take the job alias of another character either.
    let used: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM characters WHERE LOWER(charname) = LOWER($1) AND server_id = $2)
             OR EXISTS(SELECT 1 FROM character_jobs WHERE LOWER(alias) = LOWER($1) AND server_id = $2)",
    )
    .bind(name)
    .bind(i32::from(server_id))
    .fetch_one(executor)
    .await?;

    Ok(!used)
}

/// Checks the character limit and the name inside the creating transaction.
async fn reserve_character_place(
    transaction: &mut Transaction<'_, Postgres>,
    owner: CharacterOwner,
    name: &str,
) -> Result<(), CharacterWriteError> {
    // Creates of the same account wait here for each other, so the count below
    // includes a character that another connection just created.
    sqlx::query("SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE")
        .bind(owner.user_id)
        .execute(&mut **transaction)
        .await?;
    let characters: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM characters
         WHERE user_id = $1 AND server_id = $2 AND (deletion_end > NOW() OR deletion_end IS NULL)",
    )
    .bind(owner.user_id)
    .bind(i32::from(owner.server_id))
    .fetch_one(&mut **transaction)
    .await?;
    if characters >= MAX_CHARACTERS {
        return Err(CharacterWriteError::TooManyCharacters);
    }
    if !is_name_available(&mut **transaction, owner.server_id, name).await? {
        return Err(CharacterWriteError::NameTaken);
    }
    Ok(())
}

/// Two accounts can pass the name check together. The index decides then.
fn insert_error(error: sqlx::Error) -> CharacterWriteError {
    match error.as_database_error() {
        Some(database) if database.is_unique_violation() && database.constraint() == Some(UNIQUE_NAME_INDEX) => {
            CharacterWriteError::NameTaken
        },
        _ => error.into(),
    }
}

pub(super) async fn record_character_logout(pool: &PgPool, character_id: u32) -> Result<(), CharacterWriteError> {
    let character_id: i32 = write_checked("character_id", character_id)?;
    sqlx::query!(
        "UPDATE characters SET last_logout = CURRENT_TIMESTAMP WHERE id = $1",
        character_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub(super) async fn start_character_deletion(
    pool: &PgPool,
    owner: CharacterOwner,
    name: &str,
    deletion_minutes: u32,
) -> Result<bool, CharacterWriteError> {
    let deletion_minutes = f64::from(deletion_minutes);
    // A finished deletion is final. Starting it again would make the character
    // restorable and lift the account above its character limit.
    let result = sqlx::query(
        "UPDATE characters SET deletion_end = CURRENT_TIMESTAMP + ($4 * INTERVAL '1 minute')
         WHERE user_id = $1 AND server_id = $2 AND charname = $3
         AND (deletion_end IS NULL OR deletion_end > CURRENT_TIMESTAMP)",
    )
    .bind(owner.user_id)
    .bind(i32::from(owner.server_id))
    .bind(name)
    .bind(deletion_minutes)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(super) async fn restore_character(
    pool: &PgPool,
    owner: CharacterOwner,
    name: &str,
) -> Result<bool, CharacterWriteError> {
    let result = sqlx::query!(
        "UPDATE characters SET deletion_end = NULL WHERE user_id = $1 AND server_id = $2 AND charname = $3 AND deletion_end > CURRENT_TIMESTAMP",
        owner.user_id,
        i32::from(owner.server_id),
        name,
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub(super) async fn create_character(pool: &PgPool, character: NewCharacter) -> Result<(), CharacterWriteError> {
    let reference_id: i32 = write_checked("reference_id", character.reference_id)?;
    let strength: i16 = write_checked("strength", character.strength)?;
    let intelligence: i16 = write_checked("intelligence", character.intelligence)?;
    let stat_points: i16 = write_checked("stat_points", character.stat_points)?;
    let current_hp: i32 = write_checked("current_hp", character.current_hp)?;
    let current_mp: i32 = write_checked("current_mp", character.current_mp)?;
    let gold: i64 = write_checked("gold", character.gold)?;
    let region = i16::from_ne_bytes(character.region.to_ne_bytes());
    let race = DbRace::from(character.race);

    let mut transaction = pool.begin().await?;
    reserve_character_place(&mut transaction, character.owner, &character.name).await?;
    let result = sqlx::query!(
        r#"
        INSERT INTO characters(
            user_id, server_id, charname, race, character_type, scale, level,
            max_level, strength, intelligence, stat_points, current_hp, current_mp,
            x, y, z, region, beginner_mark, gold
        )
        VALUES(
            $1, $2, $3, $4, $5, $6, $7, $8, $9, $10,
            $11, $12, $13, $14, $15, $16, $17, $18, $19
        )
        RETURNING id
        "#,
        character.owner.user_id,
        i32::from(character.owner.server_id),
        &character.name,
        race as DbRace,
        reference_id,
        i16::from(character.scale),
        i16::from(character.level),
        i16::from(character.max_level),
        strength,
        intelligence,
        stat_points,
        current_hp,
        current_mp,
        character.x,
        character.y,
        character.z,
        region,
        character.beginner_mark,
        gold,
    )
    .fetch_one(&mut *transaction)
    .await
    .map_err(insert_error)?;

    for item in character.items {
        let reference_id: i32 = write_checked("item.reference_id", item.reference_id)?;
        let variance: Option<i64> = item
            .variance
            .map(|value| write_checked("item.variance", value))
            .transpose()?;
        let amount: i16 = write_checked("item.amount", item.amount)?;
        sqlx::query!(
            r#"
            INSERT INTO character_items(
                character_id, item_obj_id, upgrade_level, slot, variance, amount
            )
            VALUES($1, $2, $3, $4, $5, $6)
            "#,
            result.id,
            reference_id,
            i16::from(item.upgrade_level),
            i16::from(storage_slot(item.slot)),
            variance,
            amount,
        )
        .execute(&mut *transaction)
        .await?;
    }

    transaction.commit().await?;
    Ok(())
}

pub(super) async fn load_character_list(
    pool: &PgPool,
    owner: CharacterOwner,
) -> Result<Vec<ListedCharacter>, CharacterReadError> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *transaction)
        .await?;

    let rows = sqlx::query_as!(
        CharacterListRow,
        r#"
        SELECT id, charname, character_type, scale, level, exp, sp,
               strength, intelligence, stat_points, current_hp, current_mp,
               region, deletion_end, last_logout
        FROM characters
        WHERE user_id = $1
          AND server_id = $2
          AND (deletion_end > NOW() OR deletion_end IS NULL)
        ORDER BY id
        "#,
        owner.user_id,
        i32::from(owner.server_id),
    )
    .fetch_all(&mut *transaction)
    .await?;

    let character_ids = rows.iter().map(|row| row.id).collect::<Vec<_>>();
    let item_rows = if character_ids.is_empty() {
        Vec::new()
    } else {
        // Slots 13 to 15 and 253 are worn avatar clothes.
        sqlx::query_as::<_, CharacterListItemRow>(
            "SELECT character_id, item_obj_id, upgrade_level, slot
             FROM character_items
             WHERE character_id = ANY($1)
               AND (slot < 16 OR slot = 253)
             ORDER BY character_id, slot",
        )
        .bind(&character_ids)
        .fetch_all(&mut *transaction)
        .await?
    };

    transaction.commit().await?;

    let mut items_by_character: HashMap<i32, Vec<CharacterListItemRow>> = HashMap::new();
    for item in item_rows {
        items_by_character.entry(item.character_id).or_default().push(item);
    }

    rows.into_iter()
        .map(|row| {
            let items = items_by_character.remove(&row.id).unwrap_or_default();
            listed_character(row, items)
        })
        .collect()
}

pub(super) async fn load_world_join(
    pool: &PgPool,
    owner: CharacterOwner,
    name: &str,
) -> Result<WorldJoinCharacter, WorldJoinError> {
    let mut transaction = pool.begin().await.map_err(CharacterReadError::from)?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *transaction)
        .await
        .map_err(CharacterReadError::from)?;

    let row = sqlx::query_as!(
        WorldJoinRow,
        r#"
        SELECT id, charname, race AS "race!: DbRace", character_type, scale,
               level, max_level, exp, sp, sp_exp, strength, intelligence,
               stat_points, current_hp, current_mp, x, y, z, rotation, region,
               berserk_points, gold, beginner_mark, gm, deletion_end
        FROM characters
        WHERE user_id = $1
          AND server_id = $2
          AND charname = $3
          AND (deletion_end > NOW() OR deletion_end IS NULL)
        "#,
        owner.user_id,
        i32::from(owner.server_id),
        name,
    )
    .fetch_optional(&mut *transaction)
    .await
    .map_err(CharacterReadError::from)?
    .ok_or(WorldJoinError::NotFound)?;

    if row.deletion_end.is_some() {
        return Err(WorldJoinError::PendingDeletion);
    }

    let character_id = row.id;
    let (return_teleport_id, guide_flags, berserk_level): (Option<i32>, i64, i16) =
        sqlx::query_as("SELECT return_teleport_id, guide_flags, berserk_level FROM characters WHERE id = $1")
            .bind(character_id)
            .fetch_one(&mut *transaction)
            .await
            .map_err(CharacterReadError::from)?;
    let items = load_world_items(&mut transaction, character_id).await?;
    let masteries = load_masteries(&mut transaction, character_id).await?;
    let skills = load_skills(&mut transaction, character_id).await?;
    let hotbar = load_hotbar(&mut transaction, character_id).await?;

    let mut character = world_join_character(row, items, masteries, skills, hotbar)?;
    character.guide_flags = guide_flags as u64;
    character.berserk_level = checked(character_id, "berserk_level", berserk_level)?;
    let points: Vec<(i16, i32, f32, f32, f32)> = sqlx::query_as(
        "SELECT point, region, x, y, z FROM character_reverse_points WHERE character_id=$1",
    ).bind(character_id).fetch_all(&mut *transaction).await.map_err(CharacterReadError::from)?;
    for (index, region, x, y, z) in points {
        if let Some(point) = character.reverse_points.get_mut(index as usize) {
            *point = Some(super::SavedLocation { region: region as u16, x, y, z, heading: 0 });
        }
    }
    if std::env::var("SILKROAD_LOCAL_ACADEMY").as_deref() == Ok("1") {
        character.academy_xp = sqlx::query_scalar::<_, i32>(
            "SELECT pending_xp FROM local_academy_graduation WHERE apprentice=$1",
        )
        .bind(character_id)
        .fetch_optional(&mut *transaction)
        .await.map_err(CharacterReadError::from)?
        .unwrap_or_default() as u64;
    }
    character.mall_bag_expanded = sqlx::query_scalar("SELECT mall_bag_expanded FROM characters WHERE id = $1")
        .bind(character_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(CharacterReadError::from)?;
    character.quests = super::quest::load(&mut transaction, character_id).await?;
    character.account_quests = super::quest::load_account(&mut transaction, owner.user_id).await?;
    let collections: Vec<(i16, i32, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT theme, pages, started_at FROM character_collections WHERE character_id = $1 ORDER BY theme",
    )
    .bind(character_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(CharacterReadError::from)?;
    character.collections = collections.into_iter().map(|(theme, pages, begun)| (theme as u32, pages as u32, begun)).collect();
    character.macro_settings = sqlx::query_as(
        "SELECT section, config, potion_enabled FROM character_macro_settings WHERE character_id = $1 ORDER BY section",
    )
    .bind(character_id)
    .fetch_all(&mut *transaction)
    .await
    .map_err(CharacterReadError::from)?;
    character.return_teleport_id = return_teleport_id
        .map(|value| checked(character_id, "return_teleport_id", value))
        .transpose()?;
    transaction.commit().await.map_err(CharacterReadError::from)?;
    Ok(character)
}

pub(super) async fn set_return_point(
    pool: &PgPool,
    owner: CharacterOwner,
    character_id: u32,
    previous: Option<u16>,
    teleport_id: u16,
) -> Result<bool, CharacterWriteError> {
    let updated = sqlx::query(
        "UPDATE characters SET return_teleport_id = $1
         WHERE id = $2 AND user_id = $3 AND server_id = $4 AND deletion_end IS NULL
           AND return_teleport_id IS NOT DISTINCT FROM $5",
    )
    .bind(i32::from(teleport_id))
    .bind(write_checked::<_, i32>("id", character_id)?)
    .bind(owner.user_id)
    .bind(i32::from(owner.server_id))
    .bind(previous.map(i32::from))
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() == 1)
}

async fn load_world_items(
    transaction: &mut Transaction<'_, Postgres>,
    character_id: i32,
) -> Result<Vec<WorldItemRow>, CharacterReadError> {
    Ok(sqlx::query_as::<_, WorldItemRow>(
        "SELECT item_obj_id, upgrade_level, variance, slot, amount, durability, magic, advanced, sockets
         FROM character_items WHERE character_id = $1 ORDER BY slot",
    ).bind(character_id)
    .fetch_all(&mut **transaction)
    .await?)
}

async fn load_masteries(
    transaction: &mut Transaction<'_, Postgres>,
    character_id: i32,
) -> Result<Vec<MasteryRow>, CharacterReadError> {
    Ok(sqlx::query_as!(
        MasteryRow,
        r#"
        SELECT mastery_id, level
        FROM character_masteries
        WHERE character_id = $1
        ORDER BY mastery_id
        "#,
        character_id,
    )
    .fetch_all(&mut **transaction)
    .await?)
}

async fn load_skills(
    transaction: &mut Transaction<'_, Postgres>,
    character_id: i32,
) -> Result<Vec<SkillRow>, CharacterReadError> {
    Ok(sqlx::query_as!(
        SkillRow,
        r#"
        SELECT skill_group_id, level
        FROM character_skills
        WHERE character_id = $1
        ORDER BY skill_group_id
        "#,
        character_id,
    )
    .fetch_all(&mut **transaction)
    .await?)
}

async fn load_hotbar(
    transaction: &mut Transaction<'_, Postgres>,
    character_id: i32,
) -> Result<Vec<HotbarRow>, CharacterReadError> {
    Ok(sqlx::query_as!(
        HotbarRow,
        r#"
        SELECT slot, kind, data
        FROM hotbar_entries
        WHERE character_id = $1
        ORDER BY slot
        "#,
        character_id,
    )
    .fetch_all(&mut **transaction)
    .await?)
}

fn listed_character(
    row: CharacterListRow,
    items: Vec<CharacterListItemRow>,
) -> Result<ListedCharacter, CharacterReadError> {
    let id = row.id;
    Ok(ListedCharacter {
        id: checked(id, "id", row.id)?,
        name: row.charname,
        reference_id: checked(id, "character_type", row.character_type)?,
        scale: checked(id, "scale", row.scale)?,
        level: checked(id, "level", row.level)?,
        experience: checked(id, "exp", row.exp)?,
        skill_points: checked(id, "sp", row.sp)?,
        strength: checked(id, "strength", row.strength)?,
        intelligence: checked(id, "intelligence", row.intelligence)?,
        stat_points: checked(id, "stat_points", row.stat_points)?,
        current_hp: checked(id, "current_hp", row.current_hp)?,
        current_mp: checked(id, "current_mp", row.current_mp)?,
        region: u16::from_ne_bytes(row.region.to_ne_bytes()),
        deletion_end: row.deletion_end,
        last_logout: row.last_logout,
        equipped_items: items
            .into_iter()
            .map(|item| {
                Ok(CharacterListItem {
                    slot: client_slot(checked(id, "item.slot", item.slot)?),
                    reference_id: checked(id, "item.item_obj_id", item.item_obj_id)?,
                    upgrade_level: checked(id, "item.upgrade_level", item.upgrade_level)?,
                })
            })
            .collect::<Result<_, CharacterReadError>>()?,
    })
}

fn world_join_character(
    row: WorldJoinRow,
    items: Vec<WorldItemRow>,
    masteries: Vec<MasteryRow>,
    skills: Vec<SkillRow>,
    hotbar: Vec<HotbarRow>,
) -> Result<WorldJoinCharacter, CharacterReadError> {
    let id = row.id;
    for (field, value) in [("x", row.x), ("y", row.y), ("z", row.z)] {
        if !value.is_finite() {
            return Err(CharacterReadError::InvalidStoredData {
                character_id: id,
                field,
                reason: "position must be finite".to_owned(),
            });
        }
    }

    Ok(WorldJoinCharacter {
        id: checked(id, "id", row.id)?,
        name: row.charname,
        race: row.race.into(),
        reference_id: checked(id, "character_type", row.character_type)?,
        scale: checked(id, "scale", row.scale)?,
        level: checked(id, "level", row.level)?,
        max_level: checked(id, "max_level", row.max_level)?,
        experience: checked(id, "exp", row.exp)?,
        skill_points: checked(id, "sp", row.sp)?,
        skill_experience: checked(id, "sp_exp", row.sp_exp)?,
        strength: checked(id, "strength", row.strength)?,
        intelligence: checked(id, "intelligence", row.intelligence)?,
        stat_points: checked(id, "stat_points", row.stat_points)?,
        current_hp: checked(id, "current_hp", row.current_hp)?,
        current_mp: checked(id, "current_mp", row.current_mp)?,
        berserk_points: checked(id, "berserk_points", row.berserk_points)?,
        berserk_level: 0,
        gold: checked(id, "gold", row.gold)?,
        beginner_mark: row.beginner_mark,
        game_master: row.gm,
        return_teleport_id: None,
        reverse_points: [None; 5],
        quests: Vec::new(),
        account_quests: Vec::new(),
        collections: Vec::new(),
        mall_bag_expanded: false,
        academy_xp: 0,
        macro_settings: Vec::new(),
        guide_flags: 0,
        location: SavedLocation {
            region: u16::from_ne_bytes(row.region.to_ne_bytes()),
            x: row.x,
            y: row.y,
            z: row.z,
            heading: u16::from_ne_bytes(row.rotation.to_ne_bytes()),
        },
        items: items
            .into_iter()
            .map(|item| {
                Ok(CharacterWorldItem {
                    magic: std::array::from_fn(|i| item.magic.get(i).copied().unwrap_or_default() as u64),
                    advanced: checked(id, "item.advanced", item.advanced)?,
                    sockets: item.sockets.try_into().map_err(|_| CharacterReadError::InvalidStoredData {
                        character_id: id, field: "item.sockets", reason: "expected three socket positions".to_owned()
                    })?,
                    durability: item.durability.map(|v| checked(id, "item.durability", v)).transpose()?,
                    reference_id: checked(id, "item.item_obj_id", item.item_obj_id)?,
                    upgrade_level: checked(id, "item.upgrade_level", item.upgrade_level)?,
                    variance: item
                        .variance
                        .map(|value| checked(id, "item.variance", value))
                        .transpose()?,
                    slot: client_slot(checked(id, "item.slot", item.slot)?),
                    amount: checked(id, "item.amount", item.amount)?,
                })
            })
            .collect::<Result<_, CharacterReadError>>()?,
        masteries: masteries
            .into_iter()
            .map(|mastery| {
                Ok((
                    checked(id, "mastery.mastery_id", mastery.mastery_id)?,
                    checked(id, "mastery.level", mastery.level)?,
                ))
            })
            .collect::<Result<_, CharacterReadError>>()?,
        skills: skills
            .into_iter()
            .map(|skill| {
                Ok((
                    checked(id, "skill.skill_group_id", skill.skill_group_id)?,
                    checked(id, "skill.level", skill.level)?,
                ))
            })
            .collect::<Result<_, CharacterReadError>>()?,
        hotbar: hotbar
            .into_iter()
            .map(|entry| {
                Ok((
                    checked(id, "hotbar.slot", entry.slot)?,
                    checked(id, "hotbar.kind", entry.kind)?,
                    // The client chose all 32 bits. The column stores them signed.
                    u32::from_ne_bytes(entry.data.to_ne_bytes()),
                ))
            })
            .collect::<Result<_, CharacterReadError>>()?,
    })
}

fn checked<T, U>(character_id: i32, field: &'static str, value: T) -> Result<U, CharacterReadError>
where
    T: Copy + Display,
    U: TryFrom<T>,
{
    U::try_from(value).map_err(|_| invalid_value(character_id, field, value))
}

fn write_checked<T, U>(field: &'static str, value: T) -> Result<U, CharacterWriteError>
where
    U: TryFrom<T>,
{
    U::try_from(value).map_err(|_| CharacterWriteError::ValueOutOfRange { field })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::error::{DatabaseError, ErrorKind};

    #[derive(Debug)]
    struct Violation(&'static str);

    impl Display for Violation {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for Violation {}

    impl DatabaseError for Violation {
        fn message(&self) -> &str {
            self.0
        }
        fn kind(&self) -> ErrorKind {
            ErrorKind::UniqueViolation
        }
        fn constraint(&self) -> Option<&str> {
            Some(self.0)
        }
        fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
            self
        }
        fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
            self
        }
        fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
            self
        }
    }

    #[test]
    fn only_the_name_index_means_name_taken() {
        let error = |constraint| insert_error(sqlx::Error::Database(Box::new(Violation(constraint))));
        assert!(matches!(error(UNIQUE_NAME_INDEX), CharacterWriteError::NameTaken));
        assert!(matches!(error("characters_pk"), CharacterWriteError::Database(_)));
        assert!(matches!(insert_error(sqlx::Error::RowNotFound), CharacterWriteError::Database(_)));
        let migration = include_str!("../../../../migrations/20261226000001_unique_character_names.sql");
        assert!(migration.contains(UNIQUE_NAME_INDEX));
    }

    // The client chooses these 32 bits, and the column is signed. A character
    // that could not be read again would be locked out for good.
    #[test]
    fn every_quick_slot_value_can_be_read_again() {
        let row = WorldJoinRow {
            id: 1,
            charname: "Player".into(),
            race: DbRace::Chinese,
            character_type: 1,
            scale: 1,
            level: 1,
            max_level: 1,
            exp: 1,
            sp: 1,
            sp_exp: 1,
            strength: 1,
            intelligence: 1,
            stat_points: 1,
            current_hp: 1,
            current_mp: 1,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rotation: 1,
            region: 1,
            berserk_points: 1,
            gold: 1,
            beginner_mark: false,
            gm: false,
            deletion_end: None,
        };
        let values = [0, 1, i32::MAX as u32, i32::MAX as u32 + 1, u32::MAX];
        let hotbar = values.iter().map(|&data| HotbarRow { slot: 0, kind: 0x46, data: data as i32 }).collect();
        let loaded = world_join_character(row, vec![], vec![], vec![], hotbar).unwrap();
        assert_eq!(loaded.hotbar, values.map(|data| (0, 0x46, data)));
    }
}
