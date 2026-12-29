//! Letters, whispers and party matching applications that a character refuses.
//! The client keeps its other blocks (friends, guilds, trades, all chat) on the
//! player's computer and applies them itself.
use crate::comp::{net::Client, player::Player};
use crate::config::GameConfig;
use crate::ext::DbPool;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::block_list::{BlockAction, BlockError, BlockKind, BlockReply, BlockRequest, BlockResult};
use sqlx::{PgConnection, PgPool};
use std::collections::HashSet;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Names per list. The client only says that a list can be full.
const LIST_LIMIT: usize = 50;
/// Longest character name, so a longer one never reaches the database.
const NAME_LIMIT: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Blocked {
    id: i32,
    /// As the client of this session knows it.
    name: String,
}

#[derive(Component, Clone, Debug, Default)]
pub(crate) struct BlockList([Vec<Blocked>; 3]);

impl BlockList {
    pub(crate) async fn load(pool: &PgPool, character: u32) -> Result<Self, sqlx::Error> {
        let rows = sqlx::query_as::<_, (i16, i32, String)>(
            "SELECT b.kind,c.id,c.charname FROM character_block b JOIN characters c ON c.id=b.blocked_id
              WHERE b.character_id=$1 ORDER BY b.created,b.blocked_id",
        )
        .bind(character as i32)
        .fetch_all(pool)
        .await?;
        let mut lists = Self::default();
        for (kind, id, name) in rows {
            if let Some(list) = lists.0.get_mut(kind as usize).filter(|list| list.len() < LIST_LIMIT) {
                list.push(Blocked { id, name });
            }
        }
        Ok(lists)
    }

    pub(crate) fn blocks(&self, kind: BlockKind, character: u32) -> bool {
        self.0[kind as usize].iter().any(|entry| entry.id == character as i32)
    }

    /// In the order in which the client reads them: letters, whispers, party matching.
    pub(crate) fn names(&self) -> [Vec<String>; 3] {
        self.0.each_ref().map(|list| list.iter().map(|entry| entry.name.clone()).collect())
    }

    fn find(&self, kind: BlockKind, name: &str) -> Option<&Blocked> {
        self.0[kind as usize].iter().find(|entry| entry.name.eq_ignore_ascii_case(name))
    }

    #[cfg(test)]
    pub(crate) fn for_test(kind: BlockKind, id: i32, name: &str) -> Self {
        let mut lists = Self::default();
        lists.0[kind as usize].push(Blocked { id, name: name.into() });
        lists
    }
}

/// Lower case names out of `names` that do not accept letters from `sender`.
pub(crate) async fn refusing_letters(
    db: &mut PgConnection,
    sender: i32,
    names: &[silkroad_protocol::typed_text::TypedText],
) -> Result<HashSet<String>, sqlx::Error> {
    let names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let refusing = sqlx::query_scalar::<_, String>(
        "SELECT lower(r.charname) FROM character_block b JOIN characters r ON r.id=b.character_id
           JOIN characters s ON s.id=b.blocked_id AND s.server_id=r.server_id
          WHERE b.blocked_id=$1 AND b.kind=0 AND lower(r.charname)=ANY($2)",
    )
    .bind(sender)
    .bind(names)
    .fetch_all(db)
    .await?;
    Ok(refusing.into_iter().collect())
}

type Stored = Result<Blocked, BlockError>;

async fn add(pool: PgPool, character: i32, kind: i16, name: String) -> Result<Stored, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let stored = insert(&mut tx, character, kind, &name).await?;
    tx.commit().await?;
    Ok(stored)
}

async fn insert(db: &mut PgConnection, character: i32, kind: i16, name: &str) -> Result<Stored, sqlx::Error> {
    // Lets one character add one name at a time, so the limit holds. `FOR
    // UPDATE` would also stop the foreign keys of others, and two players who
    // block each other would wait for each other.
    let owner = sqlx::query_scalar::<_, i32>("SELECT id FROM characters WHERE id=$1 FOR NO KEY UPDATE")
        .bind(character)
        .fetch_optional(&mut *db)
        .await?;
    if owner.is_none() {
        return Ok(Err(BlockError::Failed));
    }
    let target = sqlx::query_as::<_, (i32, String)>(
        "SELECT t.id,t.charname FROM characters t JOIN characters me ON me.server_id=t.server_id
          WHERE me.id=$1 AND lower(t.charname)=lower($2) AND (t.deletion_end IS NULL OR t.deletion_end>now())",
    )
    .bind(character)
    .bind(name)
    .fetch_optional(&mut *db)
    .await?;
    let Some((id, name)) = target else { return Ok(Err(BlockError::UnknownCharacter)) };
    if id == character {
        return Ok(Err(BlockError::Yourself));
    }
    let (count, present) = sqlx::query_as::<_, (i64, bool)>(
        "SELECT count(*),COALESCE(bool_or(blocked_id=$3),false) FROM character_block WHERE character_id=$1 AND kind=$2",
    )
    .bind(character)
    .bind(kind)
    .bind(id)
    .fetch_one(&mut *db)
    .await?;
    if present {
        return Ok(Err(BlockError::AlreadyBlocked));
    }
    if count >= LIST_LIMIT as i64 {
        return Ok(Err(BlockError::ListFull));
    }
    sqlx::query("INSERT INTO character_block(character_id,kind,blocked_id) VALUES($1,$2,$3)")
        .bind(character)
        .bind(kind)
        .bind(id)
        .execute(&mut *db)
        .await?;
    Ok(Ok(Blocked { id, name }))
}

async fn remove(pool: PgPool, character: i32, kind: i16, entry: Blocked) -> Result<Stored, sqlx::Error> {
    // A row that is already gone, for example with its character, is fine too.
    sqlx::query("DELETE FROM character_block WHERE character_id=$1 AND kind=$2 AND blocked_id=$3")
        .bind(character)
        .bind(kind)
        .bind(entry.id)
        .execute(&pool)
        .await?;
    Ok(Ok(entry))
}

struct Pending {
    player: Entity,
    character: u32,
    kind: BlockKind,
    action: BlockAction,
    result: Receiver<Result<Stored, sqlx::Error>>,
}

/// One change per player at a time.
#[derive(Resource, Default)]
struct Changes(Vec<Pending>);

/// Refuse what the session itself can already tell. Returns the entry to remove.
fn check(lists: &BlockList, player: &Player, request: &BlockRequest) -> Result<Option<Blocked>, BlockError> {
    if request.action == BlockAction::Remove {
        return lists.find(request.kind, &request.name).cloned().map(Some).ok_or(BlockError::Failed);
    }
    let name = request.name.as_str();
    if name.is_empty() || name.len() > NAME_LIMIT || name.contains('\0') {
        return Err(BlockError::UnknownCharacter);
    }
    if name.eq_ignore_ascii_case(&player.character.name) {
        return Err(BlockError::Yourself);
    }
    if lists.find(request.kind, name).is_some() {
        return Err(BlockError::AlreadyBlocked);
    }
    if lists.0[request.kind as usize].len() >= LIST_LIMIT {
        return Err(BlockError::ListFull);
    }
    Ok(None)
}

fn handle(
    mut requests: MessageReader<PlayerInputEvent<BlockRequest>>,
    mut players: Query<(&Client, &Player, &mut BlockList)>,
    mut changes: ResMut<Changes>,
    mut writes: ResMut<ProgressionWrites>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    config: Res<GameConfig>,
) {
    changes.0.retain_mut(|change| {
        let stored = match change.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(stored)) => stored,
            Ok(Err(error)) => {
                tracing::error!(%error, character = change.character, "Block list change failed");
                Err(BlockError::Failed)
            },
            Err(TryRecvError::Closed) => Err(BlockError::Failed),
        };
        let Ok((client, player, mut lists)) = players.get_mut(change.player) else { return false };
        if player.character.id != change.character {
            return false;
        }
        let result = match stored {
            Ok(entry) => {
                let name = entry.name.clone();
                let list = &mut lists.0[change.kind as usize];
                list.retain(|other| other.id != entry.id);
                if change.action == BlockAction::Add {
                    list.push(entry);
                }
                BlockResult::Success { name }
            },
            Err(error) => BlockResult::Failure { error },
        };
        client.send(BlockReply { kind: change.kind, action: change.action, result });
        false
    });
    for event in requests.read() {
        let Ok((client, player, lists)) = players.get(event.player) else { continue };
        if !config.systems.block_list || player.character.state != SpawningState::Finished {
            continue;
        }
        let request = &event.input;
        let checked = if changes.0.iter().any(|change| change.player == event.player) {
            Err(BlockError::Failed)
        } else {
            check(lists, player, request)
        };
        let entry = match checked {
            Ok(entry) => entry,
            Err(error) => {
                client.send(BlockReply {
                    kind: request.kind,
                    action: request.action,
                    result: BlockResult::Failure { error },
                });
                continue;
            },
        };
        let (pool, character, kind) = ((**pool).clone(), player.character.id as i32, request.kind as i16);
        let name = request.name.clone();
        let result = writes.enqueue(&tasks, player.user.id, async move {
            match entry {
                Some(entry) => remove(pool, character, kind, entry).await,
                None => add(pool, character, kind, name).await,
            }
        });
        changes.0.push(Pending {
            player: event.player,
            character: player.character.id,
            kind: request.kind,
            action: request.action,
            result,
        });
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Changes>()
        .add_message::<PlayerInputEvent<BlockRequest>>()
        .add_systems(Update, handle);
}

#[cfg(test)]
#[path = "block_list_tests.rs"]
mod tests;
