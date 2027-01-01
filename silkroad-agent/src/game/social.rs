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
    appearance: Option<u8>,
    /// The last choice of the Beginner's Mark that is not saved yet.
    unsaved_mark: Option<bool>,
    /// A level ended the mark and the clients that show it do not know yet.
    mark_ended: bool,
    accepts_trades: Option<bool>,
    last_emote: Option<Duration>,
}

impl Preferences {
    pub fn new(guide_flags: u64) -> Self {
        Self {
            guide_flags,
            appearance: None,
            unsaved_mark: None,
            mark_ended: false,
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

const BEGINNER_MARK: u8 = 1;

impl Player {
    /// The display flags of B402 once the client has chosen any. The mark ends after level 20.
    pub(crate) fn appearance(&self) -> Option<u8> {
        let flags = self.preferences.appearance?;
        Some(flags & !BEGINNER_MARK | if self.character.beginner_mark { BEGINNER_MARK } else { 0 })
    }

    /// A level may end the mark. The saved choice stays as it is.
    pub(crate) fn outgrow_mark(&mut self, level: u8) {
        let shown = self.character.beginner_mark;
        self.character.beginner_mark = Self::beginner_mark(shown, level, self.character.max_level);
        self.preferences.mark_ended |= shown && !self.character.beginner_mark;
    }

    /// Takes a 7402 and tells whether others see a change.
    fn choose_appearance(&mut self, flags: u8) -> bool {
        // A12AA0 consumes these three display bits. This is cosmetic only.
        let flags = flags & 0x13;
        let before = self.appearance();
        let shown = flags & BEGINNER_MARK != 0;
        if self.preferences.appearance.is_none_or(|old| old & BEGINNER_MARK != flags & BEGINNER_MARK) {
            self.preferences.unsaved_mark = Some(shown);
        }
        self.preferences.appearance = Some(flags);
        self.character.beginner_mark = Self::beginner_mark(shown, self.character.level, self.character.max_level);
        before != self.appearance()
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
    mut players: Query<(Entity, &mut Player, &GameEntity, &Health), Without<Recovery>>,
    watchers: Query<(Entity, &Client, &Visibility), Without<Recovery>>,
    time: Res<Time<Real>>,
) {
    for (entity, mut player, object, _) in &mut players {
        if !player.preferences.mark_ended {
            continue;
        }
        player.preferences.mark_ended = false;
        let update = AppearanceUpdate { uid: object.unique_id, flags: player.appearance().unwrap_or_default() };
        for (watcher, client, visibility) in &watchers {
            if visible(watcher, visibility, EntityReference(entity, *object)) {
                client.send(update.clone());
            }
        }
    }
    for request in appearances.read() {
        let Ok((_, mut player, object, _)) = players.get_mut(request.player) else {
            continue;
        };
        if player.character.state != SpawningState::Finished {
            continue;
        }
        let changed = player.choose_appearance(request.input.0);
        let flags = player.appearance().unwrap_or_default();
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
        let Ok((_, mut player, object, health)) = players.get_mut(request.player) else {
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

// The client sends 7402 only when the option changes, never at login, so the
// choice has to be kept here. One write per character at a time, always the latest.
pub(crate) fn save_marks(
    mut players: Query<(Entity, &mut Player)>,
    mut pending: Local<std::collections::HashMap<Entity, Receiver<()>>>,
    persistence: Res<CharacterPersistenceResource>,
    server: Res<ServerId>,
    tasks: Res<TaskCreator>,
    mut writes: ResMut<crate::persistence::ProgressionWrites>,
) {
    pending.retain(|_, done| matches!(done.try_recv(), Err(TryRecvError::Empty)));
    for (entity, mut player) in &mut players {
        if player.preferences.unsaved_mark.is_none() || pending.contains_key(&entity) {
            continue;
        }
        let Some(shown) = player.preferences.unsaved_mark.take() else { continue };
        let owner = CharacterOwner { user_id: player.user.id, server_id: server.0 };
        let (db, character) = ((*persistence).clone(), player.character.id);
        let done = writes.enqueue(&tasks, owner.user_id, async move {
            if !matches!(db.save_beginner_mark(owner, character, shown).await, Ok(true)) {
                tracing::warn!(character, "Cannot save the choice of the beginner's mark");
            }
        });
        pending.insert(entity, done);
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
fn the_beginner_mark_follows_the_option_up_to_level_20() {
    let mut player = Player::for_test("beginner");
    (player.character.level, player.character.max_level, player.character.beginner_mark) = (5, 5, true);
    // Nothing chosen in this session: the spawn data alone carries the mark.
    assert_eq!((player.appearance(), player.preferences.unsaved_mark), (None, None));
    assert!(player.choose_appearance(0));
    assert_eq!((player.appearance(), player.character.beginner_mark), (Some(0), false));
    assert_eq!(player.preferences.unsaved_mark.take(), Some(false));
    // The same choice again is no news and needs no write.
    assert!(!player.choose_appearance(0));
    assert_eq!(player.preferences.unsaved_mark, None);
    assert!(player.choose_appearance(0xff));
    assert_eq!((player.appearance(), player.preferences.unsaved_mark.take()), (Some(0x13), Some(true)));
    // Level 21 ends it. A lost level does not bring it back, the saved choice stays.
    (player.character.level, player.character.max_level) = (20, 21);
    assert!(player.choose_appearance(0));
    assert!(!player.choose_appearance(1));
    assert_eq!((player.appearance(), player.character.beginner_mark), (Some(0), false));
    assert_eq!(player.preferences.unsaved_mark, Some(true));
}

#[test]
fn level_21_takes_the_beginner_mark_off_for_everybody_nearby_once() {

    let mut app = App::new();
    app.add_message::<PlayerInputEvent<EmoteRequest>>()
        .add_message::<PlayerInputEvent<AppearanceRequest>>()
        .init_resource::<Time<Real>>()
        .add_systems(Update, relay);
    let mut peers = vec![];
    let ids: Vec<Entity> = [17, 18, 19].into_iter().map(|unique_id| {
        let (connection, peer) = skrillax_server::Connection::detached();
        peers.push(peer);
        let mut player = Player::for_test("beginner");
        (player.character.max_level, player.character.beginner_mark) = (19, true);
        app.world_mut().spawn((Client(connection), player, GameEntity { unique_id, ref_id: 1907 }, Health::new(100), Visibility::with_radius(500.))).id()
    }).collect();
    let hero = EntityReference(ids[0], GameEntity { unique_id: 17, ref_id: 1907 });
    app.world_mut().get_mut::<Visibility>(ids[1]).unwrap().entities_in_radius.insert(hero);
    let told = |peers: &[skrillax_server::DetachedPeer]| -> Vec<usize> {
        peers.iter().map(|peer| std::iter::from_fn(|| peer.sent()).filter(|packet| {
            packet.as_packet::<AppearanceUpdate>().is_some_and(|update| (update.uid, update.flags) == (17, 0))
        }).count()).collect()
    };
    for (level, expected) in [(20, [0, 0, 0]), (21, [1, 1, 0]), (22, [0, 0, 0])] {
        app.world_mut().get_mut::<Player>(ids[0]).unwrap().outgrow_mark(level);
        app.update();
        assert_eq!(told(&peers), expected, "level {level}");
    }
}

#[tokio::test]
#[ignore = "local Postgres, temporary characters table only"]
async fn the_choice_of_the_beginner_mark_is_saved_for_the_owner_only() -> Result<(), sqlx::Error> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE characters (id bigint, user_id int, server_id int, deletion_end timestamp, beginner_mark bool DEFAULT true NOT NULL);
         INSERT INTO pg_temp.characters(id,user_id,server_id) VALUES(3,9,1),(4,10,1)",
    ).execute(&pool).await?;
    let db = silkroad_agent_persistence::CharacterPersistence::new(pool.clone());
    let owner = CharacterOwner { user_id: 9, server_id: 1 };
    assert!(!db.save_beginner_mark(owner, 4, false).await?);
    assert!(!db.save_beginner_mark(CharacterOwner { server_id: 2, ..owner }, 3, false).await?);
    for shown in [false, true, false] {
        assert!(db.save_beginner_mark(owner, 3, shown).await?);
        let saved: Vec<bool> = sqlx::query_scalar("SELECT beginner_mark FROM pg_temp.characters ORDER BY id").fetch_all(&pool).await?;
        assert_eq!(saved, [shown, true]);
    }
    Ok(())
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
