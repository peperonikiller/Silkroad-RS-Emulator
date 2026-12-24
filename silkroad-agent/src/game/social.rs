use crate::comp::{net::Client, player::Player, visibility::Visibility, EntityReference, GameEntity, Health};
use crate::ext::CharacterPersistenceResource;
use crate::game::recovery::Recovery;
use crate::input::PlayerInputEvent;
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use silkroad_agent_persistence::CharacterOwner;
use silkroad_game_base::SpawningState;
use silkroad_protocol::{
    inventory::{ConsignmentList, ConsignmentResponse, TradesAllowedResponse},
    world::{AppearanceRequest, AppearanceUpdate, Emote, EmoteRequest, GameGuideResponse, UpdateGameGuide},
};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(crate) struct Preferences {
    pub guide_flags: u64,
    pub appearance: Option<u8>,
    accepts_trades: Option<bool>,
    last_emote: Option<Duration>,
}

impl Preferences {
    pub fn new(guide_flags: u64) -> Self {
        Self {
            guide_flags,
            appearance: None,
            accepts_trades: None,
            last_emote: None,
        }
    }

    pub(crate) fn accepts_trades(&self) -> bool {
        // A missing response may mean this client has no trade UI.
        self.accepts_trades == Some(true)
    }

    pub(crate) fn set_trades(&mut self, preference: TradesAllowedResponse) {
        self.accepts_trades = Some(matches!(preference, TradesAllowedResponse::Allowed));
    }

    fn allow_emote(&mut self, action: u8, now: Duration) -> bool {
        // Only actions actually produced by the 1.696 action window.
        if action > 6
            || self
                .last_emote
                .is_some_and(|last| now.saturating_sub(last) < Duration::from_millis(500))
        {
            return false;
        }
        self.last_emote = Some(now);
        true
    }
}

fn visible(observer: Entity, actors: &Visibility, source: EntityReference) -> bool {
    observer == source.0 || actors.entities_in_radius.contains(&source)
}

// Run after the group spawn terminator. Resolve the actor from the sending
// connection and use each recipient's own visibility set (including GM hiding).
pub(crate) fn relay(
    mut emotes: MessageReader<PlayerInputEvent<EmoteRequest>>,
    mut appearances: MessageReader<PlayerInputEvent<AppearanceRequest>>,
    mut players: Query<(&mut Player, &GameEntity, &Health), Without<Recovery>>,
    watchers: Query<(Entity, &Client, &Visibility), Without<Recovery>>,
    time: Res<Time<Real>>,
) {
    for request in appearances.read() {
        let Ok((mut player, object, _)) = players.get_mut(request.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        // A12AA0 consumes these three display bits. This is cosmetic only.
        let flags = request.input.0 & 0x13;
        let changed = player.preferences.appearance != Some(flags);
        player.preferences.appearance = Some(flags);
        let source = EntityReference(request.player, *object);
        for (entity, client, visibility) in &watchers {
            if (changed || entity == request.player) && visible(entity, visibility, source) {
                client.send(AppearanceUpdate {
                    uid: object.unique_id,
                    flags,
                });
            }
        }
    }
    for request in emotes.read() {
        let Ok((mut player, object, health)) = players.get_mut(request.player) else {
            continue;
        };
        let action = request.input.0;
        if player.character.state != SpawningState::Finished
            || health.is_dead()
            || !player.preferences.allow_emote(action, time.elapsed())
        {
            continue;
        }
        let source = EntityReference(request.player, *object);
        for (entity, client, visibility) in &watchers {
            if visible(entity, visibility, source) {
                client.send(Emote {
                    uid: object.unique_id,
                    action,
                });
            }
        }
    }
}

pub(crate) struct GuideWrite {
    entity: Entity,
    character: u32,
    flags: u64,
    result: Receiver<Result<Option<u64>, sqlx::Error>>,
}

// First drains each socket independently. Apply the recipient's last
// 3537 in this batch before testing any invitations or shared answers.
// Processing this in Update used the previous frame's preference.
pub(super) fn trade_preferences(
    mut players: Query<&mut Player>,
    mut trades: MessageReader<PlayerInputEvent<TradesAllowedResponse>>,
) {
    for request in trades.read() {
        if let Ok(mut player) = players.get_mut(request.player) {
            player.preferences.set_trades(request.input);
        }
    }
}

pub(crate) fn preferences(
    mut players: Query<(&Client, &mut Player)>,
    mut guides: MessageReader<PlayerInputEvent<UpdateGameGuide>>,
    mut lists: MessageReader<PlayerInputEvent<ConsignmentList>>,
    mut pending: Local<Vec<GuideWrite>>,
    persistence: Res<CharacterPersistenceResource>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    mut writes: ResMut<crate::persistence::ProgressionWrites>,
    config: Res<crate::config::GameConfig>,
) {
    pending.retain_mut(|write| {
        let result = write.result.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            return true;
        }
        let Ok((client, mut player)) = players.get_mut(write.entity) else {
            return false;
        };
        if player.character.id != write.character {
            return false;
        }
        if let Ok(Ok(Some(saved))) = result {
            // Atomic OR in the database and locally also handles out-of-order completions.
            player.preferences.guide_flags |= saved;
            client.send(GameGuideResponse::Success(write.flags));
        } else {
            tracing::warn!(character = write.character, "Cannot save game guide progress");
            client.send(GameGuideResponse::Failure(0x9806));
        }
        false
    });

    for request in guides.read() {
        let Ok((client, player)) = players.get(request.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let flags = request.input.0;
        let character = player.character.id;
        if player.preferences.guide_flags & flags == flags {
            client.send(GameGuideResponse::Success(flags));
            continue;
        }
        let inflight = pending
            .iter()
            .filter(|write| write.entity == request.player)
            .fold(0, |mask, write| mask | write.flags);
        if flags & !(inflight | player.preferences.guide_flags) == 0 {
            continue;
        }
        let owner = CharacterOwner {
            user_id: player.user.id,
            server_id: server.0,
        };
        let db = (*persistence).clone();
        let result = writes.enqueue(&tasks, owner.user_id, async move { db.mark_guide_seen(owner, character, flags).await });
        pending.push(GuideWrite {
            entity: request.player,
            character,
            flags,
            result,
        });
    }
    // The consignment market answers with the real list once it is on.
    for request in lists.read().filter(|_| !config.systems.consignment) {
        if let Ok((client, player)) = players.get(request.player) {
            if player.character.state == SpawningState::Finished {
                // No seller registrations exist while the market is off. B50E expects
                // success + a one-byte row count even when the list is empty.
                client.send(ConsignmentResponse::success_empty());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emotes_are_limited_to_native_ids_and_paced_per_actor() {
        let mut settings = Preferences::new(0);
        assert!(!settings.allow_emote(7, Duration::ZERO));
        for action in 0..=6 {
            let now = Duration::from_millis(500 * u64::from(action));
            assert!(settings.allow_emote(action, now));
            assert!(!settings.allow_emote(action, now));
        }
    }

    #[test]
    fn social_broadcast_requires_self_or_current_spawn() {
        let actor = Entity::from_bits(1);
        let other = Entity::from_bits(2);
        let source = EntityReference(
            actor,
            GameEntity {
                unique_id: 17,
                ref_id: 1907,
            },
        );
        let mut set = Visibility::with_radius(500.);
        assert!(visible(actor, &set, source));
        assert!(!visible(other, &set, source));
        set.entities_in_radius.insert(source);
        assert!(visible(other, &set, source));
        set.entities_in_radius.clear();
        assert!(!visible(other, &set, source));
    }
}

#[test]
fn trade_prompts_wait_for_the_current_login_to_opt_in() {
    let mut prefs = Preferences::new(0);
    assert!(!prefs.accepts_trades());
    prefs.set_trades(TradesAllowedResponse::Allowed);
    assert!(prefs.accepts_trades());
    prefs.set_trades(TradesAllowedResponse::Disallowed);
    assert!(!prefs.accepts_trades());
    assert!(!Preferences::new(prefs.guide_flags).accepts_trades());
}

#[tokio::test]
#[ignore = "local Postgres, temporary characters table only"]
async fn guide_flags_round_trip() -> Result<(), sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await?;
    sqlx::query("CREATE TEMP TABLE characters (id bigint, user_id int, server_id int, deletion_end timestamp)")
        .execute(&pool)
        .await?;
    // Apply the actual migration to this connection's temporary table.
    sqlx::query(include_str!("../../../migrations/20261221000001_character_guide.sql"))
        .execute(&pool)
        .await?;
    sqlx::query("INSERT INTO pg_temp.characters(id,user_id,server_id) VALUES(3,9,1),(4,10,1)")
        .execute(&pool)
        .await?;
    let db = silkroad_agent_persistence::CharacterPersistence::new(pool.clone());
    let owner = CharacterOwner {
        user_id: 9,
        server_id: 1,
    };
    let high = 1u64 << 63;
    assert_eq!(db.mark_guide_seen(owner, 4, 8).await?, None);
    assert_eq!(
        db.mark_guide_seen(CharacterOwner { server_id: 2, ..owner }, 3, 8)
            .await?,
        None
    );
    for (delta, expected) in [(high, high), (8, high | 8), (high, high | 8)] {
        assert_eq!(db.mark_guide_seen(owner, 3, delta).await?, Some(0x8000d7 | expected));
    }
    let saved: Vec<i64> = sqlx::query_scalar("SELECT guide_flags FROM pg_temp.characters ORDER BY id")
        .fetch_all(&pool)
        .await?;
    assert_eq!(saved, [(0x8000df | high) as i64, 0x8000d7]);
    Ok(())
}
