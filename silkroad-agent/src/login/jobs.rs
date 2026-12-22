use crate::comp::net::Client;
use crate::comp::Playing;
use crate::login::{
    CharacterCheckName, CharacterCreate, CharacterDelete, CharacterRestore, CharacterSelect, CharactersLoading,
};
use bevy::prelude::*;
use chrono::Utc;
use silkroad_agent_persistence::{CharacterListItem, ListedCharacter};
use silkroad_protocol::character::{
    CharacterListAction, CharacterListContent, CharacterListEntry, CharacterListEquippedItem, CharacterListError,
    CharacterListResponse, CharacterListResult, TimeInformation,
};
use silkroad_protocol::PackedSilkroadTime;
use tokio::sync::oneshot::error::TryRecvError;
use tracing::warn;

pub(crate) fn handle_character_list_received(
    mut query: Query<(Entity, &Client, &Playing, &mut CharacterSelect, &mut CharactersLoading)>,
    mut cmd: Commands,
) {
    for (entity, client, playing, mut character_list, mut loading) in query.iter_mut() {
        match loading.try_recv() {
            Ok(Ok(characters)) => {
                send_character_list(client, &characters, playing.0.job as u8);
                character_list.characters = Some(characters);
            },
            Ok(Err(error)) => {
                warn!(id = playing.0.id, ?error, "Could not load characters");
                send_error(
                    client,
                    CharacterListAction::List,
                    CharacterListError::CouldntConnectToServer,
                );
            },
            Err(TryRecvError::Empty) => continue,
            Err(error) => warn!(id = playing.0.id, ?error, "Character loading task was cancelled"),
        }
        cmd.entity(entity).remove::<CharactersLoading>();
    }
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

fn from_character(character: &ListedCharacter) -> CharacterListEntry {
    let last_logout = character
        .last_logout
        .and_then(|time| time.try_into().ok())
        .unwrap_or(PackedSilkroadTime::zero());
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
        avatar_items: Vec::new(),
    }
}

// The 1.696 selection preview stores slots 0..7 before its avatar list.
// Keep nonvisual jewelry in the full world inventory only.
fn preview_items(items: &[CharacterListItem]) -> Vec<CharacterListEquippedItem> {
    items.iter().filter(|item| item.slot <= 7).map(from_item).collect()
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
    mut query: Query<(Entity, &Client, &Playing, &mut CharacterSelect, &mut CharacterCheckName)>,
    mut cmd: Commands,
) {
    for (entity, client, playing, mut character_list, mut check) in query.iter_mut() {
        match check.try_recv() {
            Ok(Ok((name, available))) => {
                let result = if available {
                    CharacterListResult::ok(CharacterListContent::Empty)
                } else {
                    CharacterListResult::error(CharacterListError::NameAlreadyUsed)
                };
                character_list.checked_name = Some(name);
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
            Err(TryRecvError::Empty) => continue,
            Err(error) => warn!(id = playing.0.id, ?error, "Character name-check task was cancelled"),
        }
        cmd.entity(entity).remove::<CharacterCheckName>();
    }
}

pub(crate) fn handle_character_create(
    mut query: Query<(Entity, &Client, &Playing, &mut CharacterCreate)>,
    mut cmd: Commands,
) {
    for (entity, client, playing, mut create) in query.iter_mut() {
        match create.try_recv() {
            Ok(Ok(())) => client.send(CharacterListResponse::new(
                CharacterListAction::Create,
                CharacterListResult::ok(CharacterListContent::Empty),
            )),
            Ok(Err(error)) => {
                warn!(id = playing.0.id, %error, "Could not create character");
                send_error(
                    client,
                    CharacterListAction::Create,
                    CharacterListError::CouldntCreateCharacter,
                );
            },
            Err(TryRecvError::Empty) => continue,
            Err(error) => warn!(id = playing.0.id, ?error, "Character creation task was cancelled"),
        }
        cmd.entity(entity).remove::<CharacterCreate>();
    }
}

pub(crate) fn handle_character_delete(
    mut query: Query<(Entity, &Client, &Playing, &mut CharacterDelete)>,
    mut cmd: Commands,
) {
    for (entity, client, playing, mut delete) in query.iter_mut() {
        match delete.try_recv() {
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
            Err(TryRecvError::Empty) => continue,
            Err(error) => warn!(id = playing.0.id, ?error, "Character deletion task was cancelled"),
        }
        cmd.entity(entity).remove::<CharacterDelete>();
    }
}

pub(crate) fn handle_character_restore(
    mut query: Query<(Entity, &Client, &Playing, &mut CharacterRestore)>,
    mut cmd: Commands,
) {
    for (entity, client, playing, mut restore) in query.iter_mut() {
        match restore.try_recv() {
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
            Err(TryRecvError::Empty) => continue,
            Err(error) => warn!(id = playing.0.id, ?error, "Character restoration task was cancelled"),
        }
        cmd.entity(entity).remove::<CharacterRestore>();
    }
}

fn send_error(client: &Client, action: CharacterListAction, error: CharacterListError) {
    client.send(CharacterListResponse::new(action, CharacterListResult::error(error)));
}
