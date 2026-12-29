//! Character titles. A title comes from an achievement whose conditions the
//! server can check, or for some days from a crest item. See docs/systems/titles.md.
pub(crate) mod catalog;
pub(crate) mod crest;
mod store;
#[cfg(test)]
mod tests;

use crate::chat::links::{AnnounceLinks, ItemLinks};
use crate::comp::{exp::Leveled, monster::Monster, net::Client, player::Player, visibility::Visibility, GameEntity};
use crate::config::GameConfig;
use crate::event::EntityDeath;
use crate::ext::DbPool;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::{ScheduleSystem, SystemParam};
use bevy::prelude::*;
use catalog::{Achievement, Catalog, Deed, Timed};
use silkroad_game_base::SpawningState;
use silkroad_protocol::titles::*;
use std::sync::Arc;
use std::time::{Duration, Instant};
use store::{Credit, Stored};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Local choice: the pause before titles that could not be read are read again.
const RETRY: Duration = Duration::from_secs(10);
/// Local choice: selections of one player that may wait for the database.
const WAITING_CHOICES: usize = 4;

/// Something other than a kill that an achievement may count, once it is certain.
#[derive(Message)]
pub(crate) struct Achieved {
    pub player: Entity,
    pub deed: Deed,
}

#[derive(Resource)]
struct Rules(Arc<Catalog>);

/// Present once the stored titles are known.
#[derive(Component, Default)]
pub(crate) struct Titles {
    stored: Stored,
    /// The client of this session has the lists. A new world resets it.
    shown: bool,
    /// Achievements up to this level are open for the client.
    level: u8,
}

impl Titles {
    /// The title that others see, or zero.
    pub(crate) fn worn(&self) -> u32 {
        self.stored.worn
    }

    fn owns(&self, title: u32) -> bool {
        self.stored.owned.contains(&title)
    }
}

/// Titles that are being read.
#[derive(Component)]
struct Loading {
    result: Option<Receiver<Result<Stored, sqlx::Error>>>,
    retry: Duration,
}

enum Change {
    Wear {
        title: u32,
        result: Receiver<Result<(), sqlx::Error>>,
    },
    Count {
        achievement: usize,
        condition: u32,
        result: Receiver<Result<Credit, sqlx::Error>>,
    },
}

struct Waiting {
    player: Entity,
    change: Change,
}

/// Changes on their way to the database, in the order of the requests.
#[derive(Resource, Default)]
struct Pending(Vec<Waiting>);

/// In their order, which the tests share.
fn systems() -> ScheduleConfigs<ScheduleSystem> {
    (load, crest::expire, show, settle, crest::settle, crest::use_item, request, count_deeds).chain()
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(Rules(Arc::new(catalog::get().clone())))
        .init_resource::<Pending>()
        .init_resource::<crest::Jobs>()
        .add_message::<PlayerInputEvent<silkroad_protocol::inventory::ItemUseRequest>>()
        .add_message::<PlayerInputEvent<TitleRequest>>()
        .add_message::<Achieved>()
        .add_systems(
            Update,
            systems()
                .after(super::damage::handle_damage)
                .in_set(AnnounceLinks)
                .run_if(|config: Res<GameConfig>| config.systems.titles),
        );
}

#[derive(SystemParam)]
struct Database<'w> {
    writes: ResMut<'w, ProgressionWrites>,
    tasks: Res<'w, TaskCreator>,
    pool: Res<'w, DbPool>,
}

type Fresh = (With<Client>, Without<Titles>);

/// Reads the titles of a character that has none yet. The read waits behind
/// every change that an earlier session of the account still has to store.
fn load(
    mut commands: Commands,
    mut players: Query<(Entity, &Player, Option<&mut Loading>), Fresh>,
    mut database: Database,
    time: Res<Time>,
) {
    for (entity, player, loading) in &mut players {
        if let Some(mut loading) = loading {
            let Some(result) = &mut loading.result else {
                if time.elapsed() >= loading.retry {
                    commands.entity(entity).try_remove::<Loading>();
                }
                continue;
            };
            match result.try_recv() {
                Err(TryRecvError::Empty) => {},
                Ok(Ok(stored)) => {
                    commands
                        .entity(entity)
                        .try_remove::<Loading>()
                        .try_insert(Titles { stored, ..default() });
                },
                failed => {
                    if let Ok(Err(error)) = failed {
                        tracing::error!(%error, character = player.character.id, "Could not load titles");
                    }
                    *loading = Loading {
                        result: None,
                        retry: time.elapsed() + RETRY,
                    };
                },
            }
        } else if player.character.state == SpawningState::Finished {
            let (pool, character) = ((**database.pool).clone(), player.character.id as i32);
            let result = database.writes.enqueue(&database.tasks, player.user.id, async move {
                store::load(&pool, character).await
            });
            commands.entity(entity).try_insert(Loading {
                result: Some(result),
                retry: Duration::ZERO,
            });
        }
    }
}

/// Applies what the database has stored. Runs after `show`, so that the client
/// knows the lists of this world and the achievements of a new level. After an error the stored state is
/// read again, because the change may have reached it all the same.
fn settle(
    mut commands: Commands,
    mut pending: ResMut<Pending>,
    mut players: Query<(&Client, &Player, &GameEntity, &mut Titles)>,
    watchers: Query<(&Client, &Visibility), Without<Recovery>>,
    rules: Res<Rules>,
) {
    pending.0.retain_mut(|waiting| {
        let outcome = match &mut waiting.change {
            Change::Wear { title, result } => match result.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(Ok(())) => Ok(Applied::Worn(*title)),
                Ok(Err(error)) => Err(Some(error)),
                Err(TryRecvError::Closed) => Err(None),
            },
            Change::Count {
                achievement,
                condition,
                result,
            } => match result.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(Ok(credit)) => Ok(Applied::Count(*achievement, *condition, credit)),
                Ok(Err(error)) => Err(Some(error)),
                Err(TryRecvError::Closed) => Err(None),
            },
        };
        let Ok((client, player, identity, mut titles)) = players.get_mut(waiting.player) else {
            return false;
        };
        // Otherwise `show` sends the stored state once the world is there.
        let live = titles.shown && player.character.state == SpawningState::Finished;
        match outcome {
            Ok(Applied::Worn(title)) => {
                // Its time may have ended meanwhile.
                let title = if titles.owns(title) { title } else { 0 };
                titles.stored.worn = title;
                let worn = TitleResponse::Worn {
                    unique_id: identity.unique_id,
                    title,
                };
                if live {
                    client.send(worn.clone());
                }
                for (client, _) in watchers.iter().filter(|(_, seen)| sees(seen, waiting.player)) {
                    client.send(worn.clone());
                }
            },
            Ok(Applied::Count(achievement, condition, credit)) => {
                let Some(achievement) = rules.0.achievements.get(achievement) else {
                    return false;
                };
                let was_complete = titles.stored.completed(achievement);
                titles.stored.progress.insert(condition, credit.amount);
                let gained = credit.gained && !was_complete;
                let reward = achievement.title.filter(|_| gained);
                if let Some(title) = reward {
                    titles.stored.owned.insert(title);
                }
                if !live {
                    return false;
                }
                // 00DD2CA0 asserts for a condition that is in no list yet.
                if achievement.level <= titles.level {
                    let progress = AchievementProgress {
                        condition,
                        amount: credit.amount,
                    };
                    client.send(AchievementUpdate::Progress { progress });
                    if gained {
                        client.send(AchievementUpdate::Completed {
                            achievement: achievement.id,
                        });
                    }
                }
                if let Some(title) = reward {
                    client.send(TitleUpdate::Gained { title: titles.stored.shown(title) });
                }
            },
            Err(error) => {
                if let Some(error) = error {
                    tracing::error!(%error, "Title change failed");
                }
                commands.entity(waiting.player).try_remove::<Titles>();
            },
        }
        false
    });
}

enum Applied {
    Worn(u32),
    Count(usize, u32, Credit),
}

/// Sends the lists once per world, and achievements that a new level opens.
fn show(
    mut players: Query<(Entity, &Client, &Player, &GameEntity, &Leveled, &mut Titles)>,
    watchers: Query<(&Client, &Visibility), Without<Recovery>>,
    rules: Res<Rules>,
) {
    for (entity, client, player, identity, level, mut titles) in &mut players {
        if player.character.state != SpawningState::Finished {
            if titles.shown {
                titles.shown = false;
            }
            continue;
        }
        let level = level.current_level();
        if !titles.shown {
            let first = titles.level == 0;
            (titles.shown, titles.level) = (true, level);
            client.send(AchievementUpdate::List {
                rows: rows(&rules.0, &titles.stored, level),
            });
            let owned = titles.stored.owned.iter().map(|&title| titles.stored.shown(title)).collect();
            client.send(TitleUpdate::List {
                titles: OwnedTitles { titles: owned },
            });
            let title = titles.stored.worn;
            // In another world zero still matters: the title may have been taken
            // off on the way.
            if title == 0 && first {
                continue;
            }
            let worn = TitleResponse::Worn {
                unique_id: identity.unique_id,
                title,
            };
            client.send(worn.clone());
            // Players who saw this character before the titles were read.
            if first {
                for (client, _) in watchers.iter().filter(|(_, seen)| sees(seen, entity)) {
                    client.send(worn.clone());
                }
            }
        } else if level > titles.level {
            let conditions: Vec<_> = rules
                .0
                .achievements
                .iter()
                .filter(|achievement| achievement.level > titles.level && achievement.level <= level)
                .flat_map(|achievement| {
                    let id = achievement.id;
                    achievement.conditions.iter().map(move |c| AchievementCondition {
                        achievement: id,
                        condition: c.id,
                    })
                })
                .collect();
            titles.level = level;
            if !conditions.is_empty() {
                client.send(AchievementUpdate::Opened { conditions });
            }
        }
    }
}

fn sees(visibility: &Visibility, player: Entity) -> bool {
    visibility.entities_in_radius.iter().any(|seen| seen.0 == player)
}

/// Achievements that the character has finished or can work on.
fn rows(rules: &Catalog, stored: &Stored, level: u8) -> Vec<AchievementRow> {
    let progress = |achievement: &Achievement| {
        let amount = |condition: u32| stored.progress.get(&condition).copied().unwrap_or(0);
        achievement
            .conditions
            .iter()
            .map(|condition| AchievementProgress {
                condition: condition.id,
                amount: amount(condition.id),
            })
            .collect()
    };
    rules
        .achievements
        .iter()
        .map(|achievement| (achievement, stored.completed(achievement)))
        .filter(|(achievement, done)| *done || achievement.level <= level)
        .map(|(achievement, done)| AchievementRow {
            achievement: achievement.id,
            state: if done {
                AchievementState::Complete
            } else {
                AchievementState::Open
            },
            progress: progress(achievement),
        })
        .collect()
}

fn request(
    mut requests: MessageReader<PlayerInputEvent<TitleRequest>>,
    players: Query<(&Player, &Titles)>,
    everybody: Query<(), With<Player>>,
    mut pending: ResMut<Pending>,
    mut links: ResMut<ItemLinks>,
    mut database: Database,
) {
    for event in requests.read() {
        let Ok((player, titles)) = players.get(event.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        match &event.input {
            // The client knows no refusal, so a wrong title gets no reply.
            &TitleRequest::Wear { title } => {
                let choices = pending
                    .0
                    .iter()
                    .filter(|waiting| waiting.player == event.player && matches!(waiting.change, Change::Wear { .. }));
                if (title != 0 && !titles.owns(title)) || choices.count() >= WAITING_CHOICES {
                    continue;
                }
                let (pool, character) = ((**database.pool).clone(), player.character.id as i32);
                let result = database.writes.enqueue(&database.tasks, player.user.id, async move {
                    store::wear(&pool, character, title).await
                });
                pending.0.push(Waiting {
                    player: event.player,
                    change: Change::Wear { title, result },
                });
            },
            TitleRequest::Link {
                target,
                recipient,
                titles: linked,
            } => {
                links.forget_all_but(|player| everybody.contains(player));
                if linked.iter().all(|&title| titles.owns(title)) {
                    links.announce_titles(event.player, *target, recipient.clone().map(String::from), linked);
                }
            },
        }
    }
}

/// The kill belongs to the player who struck the last blow, as for quests.
fn count_deeds(
    mut deaths: MessageReader<EntityDeath>,
    mut achieved: MessageReader<Achieved>,
    monsters: Query<&GameEntity, With<Monster>>,
    players: Query<(&Player, &GameEntity, &Leveled, Option<&Titles>), Without<Recovery>>,
    mut wallets: Query<
        (Entity, &crate::comp::gold::GoldPouch, &mut crate::comp::gold::Tallied),
        Changed<crate::comp::gold::GoldPouch>,
    >,
    levels: Query<(Entity, &Leveled), Or<(Added<Titles>, Changed<Leveled>)>>,
    mut deferred: Local<Vec<(Entity, Deed, u64)>>,
    rules: Res<Rules>,
    mut pending: ResMut<Pending>,
    mut database: Database,
) {
    let kills = deaths.read().filter_map(|death| {
        let killer = death.killer?;
        let same = *monsters.get(death.died.0).ok()? == death.died.1 && *players.get(killer.0).ok()?.1 == killer.1;
        same.then_some((killer.0, Deed::Slay(death.died.1.ref_id)))
    });
    let mut events = std::mem::take(&mut *deferred);
    events.extend(kills.map(|(e, d)| (e, d, 1)));
    events.extend(achieved.read().map(|a| (a.player, a.deed, 1)));
    for (entity, pouch, mut last) in &mut wallets {
        let (earned, spent) = pouch.changes(&mut last);
        if earned > 0 {
            events.push((entity, Deed::EarnGold, earned))
        }
        if spent > 0 {
            events.push((entity, Deed::SpendGold, spent))
        }
    }
    // Level milestones are facts about the character and can be recovered on login.
    for (entity, level) in &levels {
        for c in rules.0.achievements.iter().flat_map(|a| &a.conditions) {
            if matches!(c.deed, Deed::ReachLevel(n) if level.current_level() >= n) {
                events.push((entity, c.deed, 1));
            }
        }
    }
    for (entity, deed, units) in events {
        let Ok((player, _, level, titles)) = players.get(entity) else {
            continue;
        };
        let Some(titles) = titles else {
            // Don't lose an event to the asynchronous login read.
            if let Some(existing) = deferred.iter_mut().find(|(e, d, _)| *e == entity && *d == deed) {
                existing.2 = existing.2.saturating_add(units);
            } else {
                deferred.push((entity, deed, units))
            }
            continue;
        };
        for (index, achievement) in rules.0.achievements.iter().enumerate() {
            if titles.stored.completed(achievement) || level.current_level() < achievement.level {
                continue;
            }
            for condition in achievement.conditions.iter().filter(|condition| condition.deed == deed) {
                let queued = pending
                    .0
                    .iter()
                    .filter(|waiting| {
                        waiting.player == entity
                            && matches!(waiting.change, Change::Count { condition: id, .. } if id == condition.id)
                    })
                    .count() as u64;
                let counted = titles.stored.progress.get(&condition.id).copied().unwrap_or(0);
                if counted.saturating_add(queued) >= condition.amount {
                    continue;
                }
                let (pool, character) = ((**database.pool).clone(), player.character.id as i32);
                let (rules, id) = (rules.0.clone(), condition.id);
                let result = database.writes.enqueue(&database.tasks, player.user.id, async move {
                    store::credit(&pool, character, &rules.achievements[index], id, units).await
                });
                let change = Change::Count {
                    achievement: index,
                    condition: id,
                    result,
                };
                pending.0.push(Waiting { player: entity, change });
            }
        }
    }
}
