use crate::comp::net::Client;
use crate::comp::Playing;
use crate::ext::CharacterPersistenceResource;
use crate::login::{finished, CharacterSelect};
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use chrono::{DateTime, SubsecRound, Utc};
use silkroad_agent_persistence::{CharacterListItem, CharacterOwner, CharacterWriteError, ListedCharacter};
use silkroad_protocol::character::{
    CharacterListAction, CharacterListAvatarItem, CharacterListContent, CharacterListEntry, CharacterListEquippedItem, CharacterListError,
    CharacterListResponse, CharacterListResult, TimeInformation,
};
use silkroad_protocol::PackedSilkroadTime;
use tokio::sync::oneshot::error::TryRecvError;
use tracing::warn;

pub(crate) fn handle_character_list_received(
    mut query: Query<(&Client, &Playing, &mut CharacterSelect)>,
    task_creator: Res<TaskCreator>,
    character_persistence: Res<CharacterPersistenceResource>,
    server_id: Res<ServerId>,
) {
    for (client, playing, mut select) in query.iter_mut() {
        let Some(result) = finished(&mut select.list) else {
            continue;
        };
        match result {
            Ok(Ok(characters)) => {
                send_character_list(client, &characters, playing.0.job as u8);
                select.characters = Some(characters);
            },
            Ok(Err(error)) => {
                warn!(id = playing.0.id, ?error, "Could not load characters");
                send_error(
                    client,
                    CharacterListAction::List,
                    CharacterListError::CouldntConnectToServer,
                );
            },
            Err(error) => warn!(id = playing.0.id, ?error, "Character loading task was cancelled"),
        }
        if select.list_again {
            request_character_list(&mut select, playing, &server_id, &task_creator, &character_persistence);
        }
    }
}

/// Loads the characters, unless that is already running for this client.
pub(super) fn request_character_list(
    select: &mut CharacterSelect,
    playing: &Playing,
    server_id: &ServerId,
    task_creator: &TaskCreator,
    character_persistence: &CharacterPersistenceResource,
) {
    if !select.request_list() {
        return;
    }
    let owner = CharacterOwner {
        user_id: playing.0.id,
        server_id: server_id.0,
    };
    let character_persistence = (*character_persistence).clone();
    select.list = Some(task_creator.create_task(async move { character_persistence.character_list(owner).await }));
}

fn send_character_list(client: &Client, character_list: &[ListedCharacter], job: u8) {
    let characters = character_list.iter().map(from_character).collect();
    let response = CharacterListResponse::new(
        CharacterListAction::List,
        CharacterListResult::ok(CharacterListContent::characters(characters, job)),
    );
    client.send(response);
    tracing::info!(id = ?client.id(), count = character_list.len(), "Roster queued");
}

pub(super) async fn save_job(
    db: &sqlx::PgPool, user: i32, shard: i32, job: i16,
) -> Result<Option<i16>, sqlx::Error> {
    // First choice only. A retry of the same choice is idempotent.
    sqlx::query_scalar("UPDATE user_servers SET job=$3 WHERE user_id=$1 AND server_id=$2
        AND $3 IN (1,2) AND (job=0 OR job=$3) RETURNING job")
        .bind(user).bind(shard).bind(job).fetch_optional(db).await
}

pub(super) fn finish_job_assignment(
    mut query: Query<(&Client, &mut Playing, &mut CharacterSelect)>,
    mut distribution: ResMut<super::job_distribution::JobDistribution>,
) {
    for (client, mut playing, mut roster) in &mut query {
        let Some(write) = roster.job_write.as_mut() else { continue };
        let result = match write.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Ok(Ok(Some(job))) => {
                playing.0.job = job;
                distribution.invalidate();
                tracing::info!(id = ?client.id(), job, "Roster job saved");
                CharacterListResult::ok(CharacterListContent::Empty)
            },
            other => {
                warn!(id = ?client.id(), ?other, "Roster job declined");
                CharacterListResult::error(CharacterListError::JobConfirmationFailed)
            }
        };
        roster.job_write = None;
        client.send(CharacterListResponse::new(CharacterListAction::AssignJob, result));
    }
}

#[tokio::test]
#[ignore = "isolated temporary job table on local PostgreSQL"]
async fn roster_job_persists_and_cannot_overwrite_an_existing_choice() -> Result<(), sqlx::Error> {
    let db = sqlx::postgres::PgPoolOptions::new().max_connections(1)
        .after_connect(|conn, _| Box::pin(async move {
            sqlx::query("SET search_path TO pg_temp").execute(conn).await?;
            Ok(())
        })).connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql("CREATE TEMP TABLE user_servers(user_id int,server_id int,job smallint);
        INSERT INTO user_servers VALUES(1,1,0),(1,2,0)").execute(&db).await?;
    assert_eq!(save_job(&db, 1, 1, 0).await?, None);
    assert_eq!(save_job(&db, 1, 1, 1).await?, Some(1));
    assert_eq!(save_job(&db, 1, 1, 1).await?, Some(1));
    assert_eq!(save_job(&db, 1, 1, 2).await?, None);
    assert_eq!(save_job(&db, 1, 2, 2).await?, Some(2));
    let jobs: Vec<i16> = sqlx::query_scalar("SELECT job FROM user_servers ORDER BY server_id")
        .fetch_all(&db).await?;
    assert_eq!(jobs, [1, 2]);
    Ok(())
}

fn roster_last_logout(time: Option<DateTime<Utc>>) -> PackedSilkroadTime {
    // PostgreSQL saves microseconds, but the roster packet holds whole seconds.
    time.and_then(|time| time.trunc_subsecs(0).try_into().ok())
        .unwrap_or_else(PackedSilkroadTime::zero)
}

fn from_character(character: &ListedCharacter) -> CharacterListEntry {
    let last_logout = roster_last_logout(character.last_logout);
    let playtime_information = character
        .deletion_end
        .map(|end| (end - Utc::now()).num_minutes().max(0) as u32)
        .map(|remaining| TimeInformation::deleting(last_logout, remaining))
        .unwrap_or_else(|| TimeInformation::playable(last_logout));

    CharacterListEntry {
        ref_id: character.reference_id,
        name: character.name.clone(),
        unknown: String::new(),
        scale: character.scale,
        level: character.level,
        exp: character.experience,
        sp: character.skill_points,
        strength: character.strength,
        intelligence: character.intelligence,
        stat_points: character.stat_points,
        hp: character.current_hp,
        mp: character.current_mp,
        region: character.region,
        playtime_info: playtime_information,
        guild_member_class: 0,
        guild_rename_required: None,
        academy_member_class: 0,
        equipped_items: preview_items(&character.equipped_items),
        avatar_items: preview_avatars(&character.equipped_items),
    }
}

// The 1.696 selection preview stores slots 0..7 before its avatar list.
// Keep nonvisual jewelry in the full world inventory only.
fn preview_items(items: &[CharacterListItem]) -> Vec<CharacterListEquippedItem> {
    items.iter().filter(|item| item.slot <= 7).map(from_item).collect()
}

// 00FE5DE0 shows only clothes here, so a Devil's Spirit is left out.
fn preview_avatars(items: &[CharacterListItem]) -> Vec<CharacterListAvatarItem> {
    let worn = |item: &&CharacterListItem| matches!(item.slot, 13..=15 | 253);
    items.iter().filter(worn).map(|item| CharacterListAvatarItem::new(item.reference_id, item.upgrade_level)).collect()
}

#[test]
fn roster_shows_avatar_clothes_apart_from_equipment() {
    let items: Vec<_> = [(1, 71), (13, 23289), (14, 23293), (15, 24154), (16, 24391), (17, 23437), (253, 10144)]
        .map(|(slot, reference_id)| CharacterListItem { slot, reference_id, upgrade_level: 0 })
        .into();
    assert_eq!(preview_items(&items).iter().map(|item| item.id).collect::<Vec<_>>(), [71]);
    assert_eq!(preview_avatars(&items).iter().map(|item| item.id).collect::<Vec<_>>(), [23289, 23293, 24154, 10144]);
}

#[test]
fn roster_keeps_bow_and_arrows_without_jewelry() {
    let items: Vec<_> = [833, 3643, 869, 977, 941, 1013, 221, 62, 1841, 1877, 1805, 1805]
        .into_iter()
        .enumerate()
        .map(|(slot, reference_id)| CharacterListItem { slot: slot as u8, reference_id, upgrade_level: 0 })
        .collect();
    assert_eq!(preview_items(&items).len(), 8);
    assert_eq!(preview_items(&items[6..]).len(), 2);
    assert!(preview_items(&items[8..]).is_empty());
}

fn from_item(item: &CharacterListItem) -> CharacterListEquippedItem {
    CharacterListEquippedItem::new(item.reference_id, item.upgrade_level)
}

pub(crate) fn handle_character_name_check(
    mut query: Query<(&Client, &Playing, &mut CharacterSelect)>,
) {
    for (client, playing, mut select) in query.iter_mut() {
        let Some(result) = finished(&mut select.name_check) else {
            continue;
        };
        match result {
            Ok(Ok((name, available))) => {
                let result = if available {
                    CharacterListResult::ok(CharacterListContent::Empty)
                } else {
                    CharacterListResult::error(CharacterListError::NameAlreadyUsed)
                };
                // A taken name must not become creatable.
                select.checked_name = available.then_some(name);
                client.send(CharacterListResponse::new(CharacterListAction::CheckName, result));
            },
            Ok(Err(error)) => {
                warn!(id = playing.0.id, %error, "Could not check character name");
                send_error(
                    client,
                    CharacterListAction::CheckName,
                    CharacterListError::CouldntConnectToServer,
                );
            },
            Err(error) => warn!(id = playing.0.id, ?error, "Character name-check task was cancelled"),
        }
    }
}

pub(crate) fn handle_character_create(
    mut query: Query<(&Client, &Playing, &mut CharacterSelect)>,
) {
    for (client, playing, mut select) in query.iter_mut() {
        let Some(result) = finished(&mut select.create) else {
            continue;
        };
        match result {
            Ok(Ok(())) => client.send(CharacterListResponse::new(
                CharacterListAction::Create,
                CharacterListResult::ok(CharacterListContent::Empty),
            )),
            Ok(Err(error)) => {
                warn!(id = playing.0.id, %error, "Could not create character");
                send_error(client, CharacterListAction::Create, create_error(&error));
            },
            Err(error) => warn!(id = playing.0.id, ?error, "Character creation task was cancelled"),
        }
    }
}

pub(crate) fn handle_character_delete(
    mut query: Query<(&Client, &Playing, &mut CharacterSelect)>,
) {
    for (client, playing, mut select) in query.iter_mut() {
        let Some(result) = finished(&mut select.delete) else {
            continue;
        };
        match result {
            Ok(Ok(true)) => client.send(CharacterListResponse::new(
                CharacterListAction::Delete,
                CharacterListResult::ok(CharacterListContent::Empty),
            )),
            Ok(Ok(false)) => send_error(client, CharacterListAction::Delete, CharacterListError::InvalidName),
            Ok(Err(error)) => {
                warn!(id = playing.0.id, %error, "Could not delete character");
                send_error(
                    client,
                    CharacterListAction::Delete,
                    CharacterListError::CouldntConnectToServer,
                );
            },
            Err(error) => warn!(id = playing.0.id, ?error, "Character deletion task was cancelled"),
        }
    }
}

pub(crate) fn handle_character_restore(
    mut query: Query<(&Client, &Playing, &mut CharacterSelect)>,
) {
    for (client, playing, mut select) in query.iter_mut() {
        let Some(result) = finished(&mut select.restore) else {
            continue;
        };
        match result {
            Ok(Ok(true)) => client.send(CharacterListResponse::new(
                CharacterListAction::Restore,
                CharacterListResult::ok(CharacterListContent::Empty),
            )),
            Ok(Ok(false)) => send_error(client, CharacterListAction::Restore, CharacterListError::InvalidName),
            Ok(Err(error)) => {
                warn!(id = playing.0.id, %error, "Could not restore character");
                send_error(
                    client,
                    CharacterListAction::Restore,
                    CharacterListError::CouldntConnectToServer,
                );
            },
            Err(error) => warn!(id = playing.0.id, ?error, "Character restoration task was cancelled"),
        }
    }
}

fn create_error(error: &CharacterWriteError) -> CharacterListError {
    match error {
        CharacterWriteError::NameTaken => CharacterListError::NameAlreadyUsed,
        CharacterWriteError::TooManyCharacters => CharacterListError::TooManyCharacters,
        _ => CharacterListError::CouldntCreateCharacter,
    }
}

fn send_error(client: &Client, action: CharacterListAction, error: CharacterListError) {
    client.send(CharacterListResponse::new(action, CharacterListResult::error(error)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_agent_persistence::{CharacterPersistence, CharacterRace, NewCharacter};
    use sqlx::postgres::PgPoolOptions;

    #[test]
    fn roster_last_logout_preserves_the_whole_second() {
        use chrono::TimeZone;

        let second = Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap();
        for micros in [0, 1, 987_654, 999_999] {
            let saved = second + chrono::Duration::microseconds(micros);
            assert_eq!(roster_last_logout(Some(saved)).into_datetime(), second);
        }
    }

    #[test]
    fn roster_last_logout_keeps_the_sentinel_for_unavailable_dates() {
        use chrono::TimeZone;

        for time in [None, Some(Utc.with_ymd_and_hms(2064, 1, 1, 0, 0, 0).unwrap())] {
            assert_eq!(roster_last_logout(time), PackedSilkroadTime::zero());
        }
    }

    #[test]
    fn create_failures_use_the_replies_of_the_client() {
        assert!(matches!(
            create_error(&CharacterWriteError::NameTaken),
            CharacterListError::NameAlreadyUsed
        ));
        assert!(matches!(
            create_error(&CharacterWriteError::TooManyCharacters),
            CharacterListError::TooManyCharacters
        ));
        assert!(matches!(
            create_error(&sqlx::Error::PoolTimedOut.into()),
            CharacterListError::CouldntCreateCharacter
        ));
    }

    fn character(user_id: i32, name: &str) -> NewCharacter {
        NewCharacter {
            owner: CharacterOwner { user_id, server_id: 1 },
            name: name.into(),
            race: CharacterRace::Chinese,
            reference_id: 1907,
            scale: 0x44,
            level: 1,
            max_level: 1,
            strength: 20,
            intelligence: 20,
            stat_points: 0,
            current_hp: 200,
            current_mp: 200,
            x: 0.,
            y: 0.,
            z: 0.,
            region: 25000,
            beginner_mark: true,
            gold: 0,
            items: Vec::new(),
        }
    }

    #[tokio::test]
    #[ignore = "scratch schema in a migrated local PostgreSQL database"]
    async fn concurrent_creates_respect_the_limit_and_unique_names() -> Result<(), sqlx::Error> {
        let db = PgPoolOptions::new()
            .max_connections(8)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::query("SET search_path TO character_create_test, public").execute(conn).await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "DROP SCHEMA IF EXISTS character_create_test CASCADE;
             CREATE SCHEMA character_create_test;
             CREATE TABLE character_create_test.users(id int PRIMARY KEY);
             INSERT INTO character_create_test.users VALUES (1),(2),(3);
             CREATE TABLE character_create_test.characters(LIKE public.characters INCLUDING DEFAULTS);
             CREATE TABLE character_create_test.character_items(LIKE public.character_items INCLUDING DEFAULTS);
             CREATE TABLE character_create_test.character_jobs(server_id int, alias text);
             INSERT INTO character_create_test.character_jobs VALUES (1,'Shade'),(2,'Abroad');",
        )
        .execute(&db)
        .await?;
        let migration = include_str!("../../../migrations/20261226000001_unique_character_names.sql");
        let characters = CharacterPersistence::new(db.clone());

        // The migration names the problem and leaves duplicates alone.
        sqlx::raw_sql(
            "INSERT INTO characters(user_id,server_id,charname,race,character_type,scale)
             VALUES (2,1,'Twin','chinese',1907,68),(3,1,'tWIN','chinese',1907,68)",
        )
        .execute(&db)
        .await?;
        let error = sqlx::raw_sql(migration).execute(&db).await.unwrap_err().to_string();
        assert!(error.contains("List them with"), "{error}");
        let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM characters").fetch_one(&db).await?;
        assert_eq!(kept, 2);
        sqlx::query("DELETE FROM characters").execute(&db).await?;
        sqlx::raw_sql(migration).execute(&db).await?;

        let names: Vec<String> = (0..8).map(|n| format!("Many{n}")).collect();
        let results = futures::future::join_all(names.iter().map(|name| characters.create(character(1, name)))).await;
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 4);
        assert!(results
            .iter()
            .filter_map(|result| result.as_ref().err())
            .all(|error| matches!(error, CharacterWriteError::TooManyCharacters)));

        let (first, second) = tokio::join!(
            characters.create(character(2, "GuildTest")),
            characters.create(character(3, "guildtest"))
        );
        assert!(first.is_ok() != second.is_ok());
        assert!(matches!(first.and(second), Err(CharacterWriteError::NameTaken)));

        sqlx::query("UPDATE characters SET deletion_end = NOW() + INTERVAL '1 day' WHERE user_id = 1")
            .execute(&db)
            .await?;
        assert!(matches!(
            characters.create(character(1, "Waiting")).await,
            Err(CharacterWriteError::TooManyCharacters)
        ));
        sqlx::query("UPDATE characters SET deletion_end = NOW() - INTERVAL '1 day' WHERE user_id = 1")
            .execute(&db)
            .await?;
        assert!(characters.create(character(1, "Expired")).await.is_ok());
        assert!(!characters.is_name_available(1, "sHADE").await.unwrap());
        assert!(characters.is_name_available(1, "Abroad").await.unwrap());
        assert!(matches!(characters.create(character(2, "shade")).await, Err(CharacterWriteError::NameTaken)));
        sqlx::raw_sql("DROP SCHEMA character_create_test CASCADE").execute(&db).await?;
        Ok(())
    }
}
