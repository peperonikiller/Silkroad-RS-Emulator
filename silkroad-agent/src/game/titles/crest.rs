//! Items that give a title for some days: the four crests of the survival arena
//! and the crest of mastery. The item names the title (item column 119), and
//! reftitle has its minutes. The client sends an ordinary item use.
use super::*;
use crate::comp::{inventory::PlayerInventory, Health};
use crate::event::ClientDisconnectedEvent;
use crate::game::spend_item::Spend;
use crate::persistence::{flush_inventory, WriteOutcome};
use silkroad_definitions::TypeId;
use silkroad_game_base::Inventory;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};

const KINDS: [TypeId; 2] = [TypeId(3, 3, 12, 9), TypeId(3, 3, 12, 10)];
const INVALID_ITEM: u16 = 0x1803;
const BUSY: u16 = 0x181E;
const CANNOT_BE_USED: u16 = 0x183E;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    /// The character has this title already.
    Refused,
    /// Nothing changed in the database.
    Failed,
    /// The stored bag differs or the commit was not acknowledged.
    Reload,
}

struct Job {
    player: Entity,
    character: u32,
    request: (u8, [u8; 4]),
    title: Timed,
    /// The bag is locked until this is settled.
    item: Spend,
    result: Receiver<Outcome>,
}

#[derive(Resource, Default)]
pub(super) struct Jobs(Vec<Job>);

#[cfg(test)]
impl Jobs {
    /// Puts the answer of a working database in place of the real one.
    pub(super) fn answer_for_test(&mut self, result: Receiver<Outcome>) {
        let [job] = &mut self.0[..] else { panic!("not one job") };
        job.result = result;
    }
}

/// The item use belongs to this module and not to the general handler.
pub(crate) fn claims_item_use(bag: &Inventory, request: &ItemUseRequest) -> bool {
    let item = bag.slot_from_raw(request.slot).ok().and_then(|slot| bag.get_item_at(slot));
    item.is_some_and(|item| KINDS.contains(&item.reference.common.type_id))
}

type Owner = (&'static Client, &'static Player, &'static Health, &'static mut PlayerInventory);

pub(super) fn use_item(
    mut requests: MessageReader<PlayerInputEvent<ItemUseRequest>>,
    mut players: Query<(Owner, Option<&Titles>), Without<Recovery>>,
    rules: Res<Rules>,
    mut jobs: ResMut<Jobs>,
    mut database: Database,
) {
    for event in requests.read() {
        let Ok(((client, player, health, mut bag), titles)) = players.get_mut(event.player) else { continue };
        let input = &event.input;
        if !claims_item_use(&bag, input) {
            continue;
        }
        let item = Spend::at(&bag, input.slot, |item| KINDS.contains(&item.common.type_id));
        let reference = bag.slot_from_raw(input.slot).ok().and_then(|slot| bag.get_item_at(slot)).map(|it| it.reference);
        let title = reference
            .filter(|item| input.is_for(item.common.type_id) && input.extra.is_empty())
            .and_then(|item| rules.0.timed.get(item.linked_skill.as_deref()?).copied());
        let checked = match (item, title, titles) {
            _ if player.character.state != SpawningState::Finished || bag.busy() => Err(BUSY),
            (Some(_), Some(_), None) => Err(BUSY),
            (Some(_), Some(title), Some(titles)) if titles.owns(title.id) => Err(CANNOT_BE_USED),
            (Some(item), Some(title), Some(_)) if !health.is_dead() => Ok((item, title)),
            _ => Err(INVALID_ITEM),
        };
        let (item, title) = match checked {
            Ok(found) => found,
            Err(error_code) => {
                client.send(ItemUseResponse::Failure { error_code });
                continue;
            },
        };
        let (pool, character) = ((**database.pool).clone(), player.character.id);
        flush_inventory(&mut database.writes, &database.tasks, &database.pool, player, &mut bag);
        bag.quest_pending = true;
        let result = database.writes.enqueue(&database.tasks, player.user.id, grant(pool, character as i32, title, item));
        let request = (input.slot, input.type_id);
        jobs.0.push(Job { player: event.player, character, request, title, item, result });
    }
}

async fn grant(pool: sqlx::PgPool, character: i32, title: Timed, item: Spend) -> Outcome {
    let attempt = async {
        let mut tx = pool.begin().await?;
        let outcome = write(&mut tx, character, title, item).await?;
        if outcome != Outcome::Done {
            tx.rollback().await?;
            return Ok(outcome);
        }
        // A connection loss at COMMIT cannot safely be treated as a rollback.
        Ok(match WriteOutcome::of(tx.commit().await.map(|()| 1), character as u32, "title crest") {
            WriteOutcome::Stored => Outcome::Done,
            WriteOutcome::Rejected => Outcome::Failed,
            WriteOutcome::Uncertain => Outcome::Reload,
        })
    };
    attempt.await.unwrap_or_else(|error: sqlx::Error| {
        tracing::error!(%error, character, "Title crest rolled back");
        Outcome::Failed
    })
}

/// Only `Done` may be committed.
pub(super) async fn write(
    db: &mut sqlx::PgConnection,
    character: i32,
    title: Timed,
    item: Spend,
) -> Result<Outcome, sqlx::Error> {
    if !store::lend(db, character, title).await? {
        return Ok(Outcome::Refused);
    }
    Ok(if item.write(db, character).await? { Outcome::Done } else { Outcome::Reload })
}

pub(super) fn settle(
    mut jobs: ResMut<Jobs>,
    mut players: Query<(Owner, Option<&mut Titles>)>,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>,
) {
    for mut job in std::mem::take(&mut jobs.0) {
        let outcome = match job.result.try_recv() {
            Err(TryRecvError::Empty) => {
                jobs.0.push(job);
                continue;
            },
            Err(TryRecvError::Closed) => Outcome::Reload,
            Ok(outcome) => outcome,
        };
        let Ok(((client, player, _, mut bag), titles)) = players.get_mut(job.player) else { continue };
        if player.character.id != job.character {
            continue;
        }
        let (slot, type_id) = job.request;
        match outcome {
            Outcome::Done if job.item.show(&mut bag).is_some() => {
                bag.quest_pending = false;
                let left = bag.slot_from_raw(slot).ok().and_then(|slot| bag.get_item_at(slot));
                let remaining_amount = left.map_or(0, |item| item.stack_size());
                client.send(ItemUseResponse::Success { slot, remaining_amount, type_id });
                // Titles that are being read again bring it with the list.
                let Some(mut titles) = titles else { continue };
                titles.stored.owned.insert(job.title.id);
                titles.stored.ends.insert(job.title.id, Instant::now() + job.title.lasts);
                if titles.shown {
                    client.send(TitleUpdate::Gained { title: titles.stored.shown(job.title.id) });
                }
            },
            Outcome::Refused | Outcome::Failed => {
                bag.quest_pending = false;
                client.send(ItemUseResponse::Failure { error_code: CANNOT_BE_USED });
            },
            // Only a reload can tell what the bag holds. It stays locked.
            Outcome::Done | Outcome::Reload => {
                tracing::warn!(character = job.character, "Title crest was not acknowledged. Reload required.");
                disconnect.write(ClientDisconnectedEvent(job.player));
            },
        }
    }
}

/// A title whose time is over. The database forgets it at the next login, and
/// until then an ended row counts as none.
pub(super) fn expire(
    mut players: Query<(Entity, &Client, &Player, &GameEntity, &mut Titles)>,
    watchers: Query<(&Client, &Visibility), Without<Recovery>>,
) {
    let now = Instant::now();
    for (entity, client, player, identity, mut titles) in &mut players {
        if !titles.stored.ends.values().any(|end| *end <= now) {
            continue;
        }
        let over: Vec<u32> = titles.stored.ends.iter().filter(|(_, end)| **end <= now).map(|(id, _)| *id).collect();
        for title in over {
            titles.stored.ends.remove(&title);
            titles.stored.owned.remove(&title);
            if titles.stored.worn == title {
                titles.stored.worn = 0;
                let bare = TitleResponse::Worn { unique_id: identity.unique_id, title: 0 };
                for (client, _) in watchers.iter().filter(|(_, seen)| sees(seen, entity)) {
                    client.send(bare.clone());
                }
            }
            // The client takes a worn title off by itself (00DDCC5B).
            if titles.shown && player.character.state == SpawningState::Finished {
                client.send(TitleUpdate::Lost { title });
            }
        }
    }
}
