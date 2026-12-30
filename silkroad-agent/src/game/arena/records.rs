//! Results in the database: survival records and the daily rewards.
use super::matches::Outcome;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::{EntityReference, GameEntity};
use crate::config::GameConfig;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::combat_stats::highest_mastery_level;
use crate::game::events::claims::Claim;
use crate::game::events::rewards::Reward;
use crate::game::exp::{kills_worth, ReceiveExperienceEvent};
use crate::game::recovery::Recovery;
use crate::persistence::{retry_rolled_back, BalanceHold, HeldForReload, ProgressionWrites, VitalWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use bevy::prelude::*;
use silkroad_data::DataEntry;
use silkroad_game_base::SpawningState;
use silkroad_protocol::battle_arena::{ArenaPayout, ArenaType, BattleArenaEvent};
use silkroad_protocol::item_chest::{ItemChestNotify, ITEM_CHEST_SOURCE_EVENT};
use silkroad_protocol::survival_arena::{
    codes, CoinRow, Coins, MatchingTally, OwnRanking, OwnRow, RankingReply, RankingRow, RankingRows, SurvivalEvent, SurvivalResult,
    Tally,
};
use sqlx::PgPool;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Local choice. The window scrolls, so it needs no more.
const RANKS: i64 = 50;
/// "x / 40" in the window. More games are not shown.
const COUNTED_GAMES: u32 = 40;

/// What a match brings. The item chest cannot hold gold, so gold goes to the
/// purse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Prize {
    Gold(u64),
    /// ID, code and amount.
    Item(i32, String, i32),
    /// An item that the result window names. ID, code and amount.
    Coins(i32, String, u8),
}

impl Prize {
    /// The list was checked when the agent started.
    pub(super) fn of(reward: &Reward) -> Option<Self> {
        let Some(code) = &reward.item else { return Some(Self::Gold(reward.gold)) };
        let item = WorldData::items().find_code(code)?;
        Some(Self::Item(item.common.ref_id as i32, item.code().to_owned(), reward.amount.into()))
    }

    pub(super) fn coins(code: &str, amount: u8) -> Option<Self> {
        let item = WorldData::items().find_code(code)?;
        Some(Self::Coins(item.common.ref_id as i32, code.to_owned(), amount))
    }
}

pub(super) struct Entry {
    pub account: i32,
    pub character: u32,
    /// Kind and matching type of a survival match.
    pub game: Option<(u8, u8)>,
    pub outcome: Outcome,
    /// Given unless the account has used up the claim for today.
    pub prize: Option<(Vec<Prize>, Claim)>,
}

impl Entry {
    fn prizes(&self) -> &[Prize] {
        self.prize.as_ref().map_or(&[], |(prizes, _)| prizes)
    }

    fn gold(&self) -> u64 {
        self.prizes().iter().map(|prize| if let Prize::Gold(gold) = prize { *gold } else { 0 }).sum()
    }

    fn coins(&self) -> Option<CoinRow> {
        self.prizes().iter().find_map(|prize| match prize {
            Prize::Coins(id, _, amount) => Some(CoinRow { item: *id as u32, amount: *amount }),
            _ => None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Stored {
    pub tally: Tally,
    pub rewarded: bool,
    /// The answer to the commit was lost, so the stored purse is unknown.
    pub uncertain: bool,
}

/// An entry that is being stored. While gold moves, the purse of the player is
/// held, so that no save can overwrite it.
struct Running {
    player: Entity,
    character: u32,
    gold: u64,
    /// Something waits in the item chest.
    items: bool,
    coins: Option<CoinRow>,
    result: Receiver<Stored>,
    hold: Option<BalanceHold>,
    /// Stored, but the gold is not in the live purse yet.
    paid: bool,
}

/// What the result window shows once the entry is stored.
pub(super) struct Shown {
    pub outcome: Outcome,
    pub window: Window,
}

#[derive(Clone, Copy)]
pub(super) enum Window {
    Party { rounds: [u8; 2] },
    Solo { place: u8 },
    /// `kills` is what the experience is worth, see `payout::kills`.
    Battle { kind: ArenaType, kills: f32 },
}

impl Shown {
    /// `coins` and `skill_exp` are what the player really got.
    fn send(&self, client: &Client, tally: Tally, coins: Option<CoinRow>, skill_exp: u32) {
        let rows = coins.map(|row| Coins { rows: vec![row] });
        let result = self.outcome.survival();
        client.send(SurvivalEvent::Result(match self.window {
            Window::Solo { place } => SurvivalResult::Solo { result, coins: rows, rank: place, tally },
            Window::Party { rounds } => SurvivalResult::Party { result, rounds, coins: rows, tally },
            Window::Battle { kind, .. } => {
                let (result, coins) = (self.outcome.battle(), coins.map_or(0, |row| row.amount));
                client.send(BattleArenaEvent::Finished(match kind {
                    ArenaType::Random => ArenaPayout::Random { result, coins, skill_exp },
                    ArenaType::Party => ArenaPayout::Party { result, coins, skill_exp },
                    ArenaType::Guild => ArenaPayout::Guild { result, coins, skill_exp },
                    ArenaType::Job => ArenaPayout::Job { result, coins, skill_exp },
                    ArenaType::Styria => unreachable!("Styria settles through inventory checkout"),
                }));
                return;
            },
        }));
    }
}

type Ranking = [RankingReply; 2];

#[derive(Resource, Default)]
pub(super) struct Results {
    /// Entries wait here while another transaction uses the purse.
    pub waiting: Vec<(Entity, Entry)>,
    running: Vec<Running>,
    pub shown: Vec<(Entity, Shown)>,
    pub rankings: Vec<(Entity, u8, Receiver<Result<Ranking, sqlx::Error>>)>,
}

impl Results {
    /// One question at a time.
    pub(super) fn asks(&self, player: Entity) -> bool {
        self.rankings.iter().any(|(asking, ..)| *asking == player)
    }
}

/// Stores a result and its reward together, or neither. What fails before the
/// commit is tried again. A commit without an answer is not, because that could
/// pay twice.
async fn store(pool: PgPool, entry: Entry) -> Stored {
    retry_rolled_back(|| store_once(&pool, &entry)).await.unwrap_or_else(|error| {
        tracing::error!(%error, character = entry.character, "Could not store the result of an arena match");
        Stored::default()
    })
}

async fn store_once(pool: &PgPool, entry: &Entry) -> Result<Stored, sqlx::Error> {
    let character = entry.character as i32;
    let mut tx = pool.begin().await?;
    let mut stored = Stored::default();
    if let Some((kind, matching)) = entry.game {
        let count = |outcome| i32::from(entry.outcome == outcome);
        sqlx::query(
            "INSERT INTO character_survival_records AS r (character_id, kind, matching, wins, draws, losses)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (character_id, kind, matching) DO UPDATE
             SET wins = r.wins + EXCLUDED.wins, draws = r.draws + EXCLUDED.draws, losses = r.losses + EXCLUDED.losses",
        )
        .bind(character)
        .bind(i16::from(kind))
        .bind(i16::from(matching))
        .bind(count(Outcome::Win))
        .bind(count(Outcome::Draw))
        .bind(count(Outcome::Loss))
        .execute(&mut *tx)
        .await?;
        let (wins, draws, losses): (i64, i64, i64) = sqlx::query_as(
            "SELECT sum(wins), sum(draws), sum(losses) FROM character_survival_records
             WHERE character_id = $1 AND kind = $2",
        )
        .bind(character)
        .bind(i16::from(kind))
        .fetch_one(&mut *tx)
        .await?;
        stored.tally = tally(wins, draws, losses);
    }
    if let Some((prizes, claim)) = &entry.prize {
        stored.rewarded = claim.write_for_account(&mut tx, entry.account).await?;
        for prize in prizes.iter().filter(|_| stored.rewarded) {
            let (id, code, amount) = match prize {
                Prize::Gold(gold) => {
                    sqlx::query("UPDATE characters SET gold = gold + $1 WHERE id = $2")
                        .bind(*gold as i64)
                        .bind(character)
                        .execute(&mut *tx)
                        .await?;
                    continue;
                },
                Prize::Item(id, code, amount) => (id, code, *amount),
                Prize::Coins(id, code, amount) => (id, code, i32::from(*amount)),
            };
            sqlx::query(
                "INSERT INTO account_item_chest (user_id, item_ref_id, item_code, amount, source_type)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(entry.account)
            .bind(id)
            .bind(code)
            .bind(amount)
            .bind(ITEM_CHEST_SOURCE_EVENT as i32)
            .execute(&mut *tx)
            .await?;
        }
    }
    let committed = tx.commit().await.map(|()| 1);
    Ok(match WriteOutcome::of(committed, entry.character, "arena result") {
        WriteOutcome::Stored => stored,
        WriteOutcome::Rejected => Stored::default(),
        WriteOutcome::Uncertain => Stored { uncertain: true, ..stored },
    })
}

fn tally(wins: i64, draws: i64, losses: i64) -> Tally {
    let small = |games: i64| games.clamp(0, u16::MAX.into()) as u16;
    Tally { wins: small(wins), draws: small(draws), losses: small(losses) }
}

fn games(tally: Tally) -> u32 {
    u32::from(tally.wins) + u32::from(tally.draws) + u32::from(tally.losses)
}

fn rate(tally: Tally) -> u8 {
    (u32::from(tally.wins) * 100 / games(tally).max(1)) as u8
}

pub(super) fn no_season(season: u16, kind: u8) -> RankingReply {
    RankingReply::Season { season, kind, result: RankingRows::Failure { error: codes::NO_RESULT } }
}

fn no_ranking(kind: u8) -> Ranking {
    let error = codes::NO_RESULT;
    [
        RankingReply::Current { kind, result: RankingRows::Failure { error } },
        RankingReply::Own { kind, result: OwnRanking::Failure { error } },
    ]
}

/// The best characters of the realm and the own place, by wins, then draws,
/// then fewer losses.
pub(super) async fn ranking(pool: PgPool, character: i32, kind: u8) -> Result<Ranking, sqlx::Error> {
    let totals: Vec<(i64, i32, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT * FROM (
             SELECT row_number() OVER (ORDER BY sum(r.wins) DESC, sum(r.draws) DESC, sum(r.losses), c.id) AS place,
                    c.id, c.charname::text, sum(r.wins), sum(r.draws), sum(r.losses)
             FROM character_survival_records r JOIN characters c ON c.id = r.character_id
             WHERE r.kind = $1 AND c.deletion_end IS NULL
               AND c.server_id = (SELECT server_id FROM characters WHERE id = $2)
             GROUP BY c.id, c.charname
         ) t WHERE place <= $3 OR id = $2 ORDER BY place",
    )
    .bind(i16::from(kind))
    .bind(character)
    .bind(RANKS)
    .fetch_all(&pool)
    .await?;
    let ids: Vec<i32> = totals.iter().map(|row| row.1).collect();
    let parts: Vec<(i32, i16, i32, i32, i32)> = sqlx::query_as(
        "SELECT character_id, matching, wins, draws, losses FROM character_survival_records
         WHERE kind = $1 AND character_id = ANY($2) ORDER BY matching",
    )
    .bind(i16::from(kind))
    .bind(&ids)
    .fetch_all(&pool)
    .await?;
    let [mut current, mut own] = no_ranking(kind);
    let mut rows = Vec::new();
    for (place, id, name, wins, draws, losses) in totals {
        let total = tally(wins, draws, losses);
        let parts: Vec<_> = parts
            .iter()
            .filter(|part| part.0 == id)
            .map(|&(_, matching, w, d, l)| MatchingTally {
                matching: matching as u8,
                tally: tally(w.into(), d.into(), l.into()),
            })
            .collect();
        let (rank, rate) = (place.clamp(0, u16::MAX.into()) as u16, rate(total));
        if id == character {
            let row = OwnRow { rank, total, rate, parts: parts.clone() };
            let games = games(total).min(COUNTED_GAMES) as u8;
            own = RankingReply::Own { kind, result: OwnRanking::Success { row, games, counted: total } };
        }
        if place <= RANKS {
            rows.push(RankingRow { rank, character: id as u32, name, total, rate, parts });
        }
    }
    if !rows.is_empty() {
        current = RankingReply::Current { kind, result: RankingRows::Success { rows } };
    }
    Ok([current, own])
}

/// Hands finished matches to the database. This also works for players who have
/// left: their last save is in the queue already, and the next login waits.
pub(super) fn start(
    mut results: ResMut<Results>, mut writes: ResMut<ProgressionWrites>, mut vitals: ResMut<VitalWrites>,
    tasks: Res<TaskCreator>, pool: Res<DbPool>,
) {
    for (player, entry) in std::mem::take(&mut results.waiting) {
        let (account, character, gold) = (entry.account, entry.character, entry.gold());
        let items = entry.prizes().iter().any(|prize| !matches!(prize, Prize::Gold(_)));
        let coins = entry.coins();
        let (result, hold) = if gold == 0 {
            (writes.enqueue(&tasks, account, store((**pool).clone(), entry)), None)
        } else if vitals.held(character) {
            results.waiting.push((player, entry));
            continue;
        } else {
            let work = store((**pool).clone(), entry);
            let Some(write) = writes.enqueue_wallet(&mut vitals, &tasks, account, character, work) else { continue };
            let (result, hold) = write.into_parts();
            (result, Some(hold))
        };
        results.running.push(Running { player, character, gold, items, coins, result, hold, paid: false });
    }
}

/// The purse changes only when the client can show it.
type Winner = (
    &'static Client, &'static Player, Option<&'static mut GoldPouch>, Has<Recovery>, &'static GameEntity,
    &'static Leveled, Option<&'static MasteryKnowledge>,
);

type ShowTo<'a> = (&'a Client, &'a GameEntity, &'a Leveled, Option<&'a MasteryKnowledge>);

pub(super) fn settle(
    mut results: ResMut<Results>, mut players: Query<Winner>, mut commands: Commands,
    mut disconnect: MessageWriter<ClientDisconnectedEvent>, mut gains: MessageWriter<ReceiveExperienceEvent>,
    settings: Res<GameConfig>,
) {
    let results = &mut *results;
    let Results { running, shown, rankings, waiting } = results;
    // The experience of a battle does not count against the rewards of the day.
    let rates = (settings.drop.experience, settings.drop.sp_experience);
    let mut show = |shown: Shown, player: Entity, row: ShowTo, tally, coins| {
        let (client, object, level, masteries) = row;
        let mut skill_exp = 0;
        if let Window::Battle { kills, .. } = shown.window {
            if kills > 0. {
                let (exp, sp) = kills_worth(kills, level.current_level(), highest_mastery_level(masteries), rates);
                gains.write(ReceiveExperienceEvent { source: None, target: EntityReference(player, *object), exp, sp });
                skill_exp = u32::try_from(sp).unwrap_or(u32::MAX);
            }
        }
        shown.send(client, tally, coins, skill_exp);
    };
    // Nothing to store, so nothing to wait for.
    shown.retain_mut(|(player, result)| {
        if waiting.iter().any(|(of, _)| of == player) || running.iter().any(|run| run.player == *player) {
            return true;
        }
        if let Ok((client, _, _, _, object, level, masteries)) = players.get(*player) {
            let result = Shown { outcome: result.outcome, window: result.window };
            show(result, *player, (client, object, level, masteries), Tally::default(), None);
        }
        false
    });
    running.retain_mut(|run| {
        if !run.paid {
            let stored = match run.result.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(stored) => stored,
                Err(TryRecvError::Closed) => Stored::default(),
            };
            let result = shown.iter().position(|(of, _)| *of == run.player).map(|index| shown.remove(index).1);
            let Ok((client, player, _, _, object, level, masteries)) = players.get(run.player) else { return false };
            if player.character.id != run.character {
                return false;
            }
            if let Some(result) = result {
                let coins = run.coins.filter(|_| stored.rewarded);
                show(result, run.player, (client, object, level, masteries), stored.tally, coins);
            }
            if let Some(hold) = run.hold.take_if(|_| stored.uncertain && stored.rewarded) {
                tracing::warn!(character = run.character, "Arena gold was not acknowledged. Reload required.");
                commands.entity(run.player).try_insert(HeldForReload(hold));
                disconnect.write(ClientDisconnectedEvent(run.player));
                return false;
            }
            if stored.rewarded && run.items {
                client.send(ItemChestNotify);
            }
            if !stored.rewarded || run.gold == 0 {
                return false;
            }
            run.paid = true;
        }
        let Ok((_, player, purse, loading, ..)) = players.get_mut(run.player) else { return false };
        if player.character.state != SpawningState::Finished || loading {
            return true;
        }
        if let Some(mut purse) = purse {
            purse.gain(run.gold);
        }
        false
    });
    rankings.retain_mut(|(player, kind, result)| {
        let replies = match result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok(replies)) => replies,
            Ok(Err(error)) => {
                tracing::error!(%error, "Could not read the survival ranking");
                no_ranking(*kind)
            },
            Err(TryRecvError::Closed) => no_ranking(*kind),
        };
        if let Ok((client, ..)) = players.get(*player) {
            for reply in replies {
                client.send(reply);
            }
        }
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires local Postgres, uses temporary tables only"]
    async fn results_rewards_and_ranking_in_the_database() -> Result<(), sqlx::Error> {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql(
            "CREATE TEMP TABLE characters (id integer PRIMARY KEY, charname varchar, server_id integer, deletion_end timestamptz, gold bigint DEFAULT 7);
             CREATE TEMP TABLE users (id integer PRIMARY KEY);
             INSERT INTO users VALUES (6), (7);
             CREATE TEMP TABLE account_item_chest (id bigserial, user_id int, item_ref_id int, item_code varchar, amount int, source_type int);
             SET search_path TO pg_temp;
             INSERT INTO pg_temp.characters VALUES (1, 'one', 1, NULL), (2, 'two', 1, NULL), (3, 'far', 2, NULL);",
        )
        .execute(&pool)
        .await?;
        for schema in [
            include_str!("../../../../migrations/20261229000028_owner_rules.sql").split("INSERT").next().unwrap(),
            include_str!("../../../../migrations/20261229000021_survival_records.sql"),
        ] {
            sqlx::raw_sql(&schema.replace("CREATE TABLE", "CREATE TEMP TABLE")).execute(&pool).await?;
        }
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 23).unwrap();
        let entry = |character, outcome, matching, day: chrono::NaiveDate| Entry {
            // The first two characters share an account.
            account: if character == 3 { 6 } else { 7 },
            character,
            game: Some((1, matching)),
            outcome,
            prize: Some((
                if character == 2 {
                    vec![Prize::Gold(500), Prize::Coins(41310, "ITEM_ETC_SURVIVAL_ARENA_SOLO_COIN".to_owned(), 10)]
                } else {
                    vec![Prize::Item(6, "ITEM_ETC_HP_POTION_03".to_owned(), 20)]
                },
                Claim::daily("arena", 2, chrono::NaiveDate::and_time(&day, chrono::NaiveTime::MIN)),
            )),
        };
        let mut rewarded = Vec::new();
        for (character, outcome, matching, day) in [
            (1, Outcome::Win, 0, day),
            (1, Outcome::Loss, 1, day),
            (1, Outcome::Win, 1, day),
            (1, Outcome::Draw, 1, day.succ_opt().unwrap()),
            (2, Outcome::Win, 0, day),
            (2, Outcome::Win, 0, day.succ_opt().unwrap()),
            (3, Outcome::Win, 0, day),
        ] {
            let stored = store(pool.clone(), entry(character, outcome, matching, day)).await;
            rewarded.push((stored.rewarded, games(stored.tally)));
        }
        assert_eq!(rewarded, [(true, 1), (true, 2), (false, 3), (true, 4), (false, 1), (true, 2), (true, 1)]);
        let chest: i64 = sqlx::query_scalar("SELECT count(*) FROM account_item_chest").fetch_one(&pool).await?;
        assert_eq!(chest, 5, "the coins come with the gold");
        let gold: Vec<i64> = sqlx::query_scalar("SELECT gold FROM characters ORDER BY id").fetch_all(&pool).await?;
        assert_eq!(gold, [7, 507, 7]);

        let [current, own] = ranking(pool.clone(), 2, 1).await?;
        let RankingReply::Current { kind: 1, result: RankingRows::Success { rows } } = current else { panic!() };
        // The character of the other realm is not in the list.
        assert_eq!(rows.iter().map(|row| (row.rank, row.name.as_str(), row.rate)).collect::<Vec<_>>(), [(1, "one", 50), (2, "two", 100)]);
        assert_eq!(rows[0].parts.len(), 2);
        assert!(matches!(own, RankingReply::Own { result: OwnRanking::Success { row: OwnRow { rank: 2, .. }, games: 2, .. }, .. }));
        assert_eq!(ranking(pool, 2, 0).await?, no_ranking(0));
        Ok(())
    }

    #[tokio::test]
    async fn a_result_is_tried_again_while_no_connection_is_free() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(std::time::Duration::from_millis(20))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let start = std::time::Instant::now();
        let entry = Entry { account: 1, character: 1, game: Some((1, 0)), outcome: Outcome::Win, prize: None };
        assert_eq!(store(pool, entry).await, Stored::default());
        assert!(start.elapsed() > std::time::Duration::from_secs(1), "the pauses between five attempts");
    }

    #[test]
    fn gold_reaches_the_purse_once_and_only_after_the_loading_screen() {
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _guard = runtime.enter();
        let tasks = TaskCreator::from(runtime.clone());
        let mut app = App::new();
        app.init_resource::<Results>().insert_resource(GameConfig::default());
        app.add_message::<ClientDisconnectedEvent>().add_message::<ReceiveExperienceEvent>().add_systems(Update, settle);
        let (mut writes, mut vitals) = (ProgressionWrites::default(), VitalWrites::default());
        let good = Stored { rewarded: true, ..default() };
        for (id, stored, expected, held) in [
            (1, good, 150, false),
            (2, Stored::default(), 100, false),
            // Only a reload can tell, so the purse stays held until the player is gone.
            (3, Stored { uncertain: true, ..good }, 100, true),
        ] {
            let (connection, _peer) = skrillax_server::Connection::detached();
            let mut player = Player::for_test("p");
            player.character.id = id;
            let world = app.world_mut();
            let object = GameEntity { unique_id: id, ref_id: 1907 };
            let entity = world.spawn((Client(connection), player, GoldPouch::new(100), Recovery::for_test(), object, Leveled::new(50, 50))).id();
            let write = writes.enqueue_wallet(&mut vitals, &tasks, id as i32, id, async move { stored }).unwrap();
            runtime.block_on(writes.enqueue(&tasks, id as i32, async {})).unwrap();
            let (result, hold) = write.into_parts();
            let run = Running { player: entity, character: id, gold: 50, items: false, coins: None, result, hold: Some(hold), paid: false };
            world.resource_mut::<Results>().running.push(run);
            let purse = |app: &App| app.world().get::<GoldPouch>(entity).unwrap().amount();
            for _ in 0..100 {
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert_eq!(purse(&app), 100, "{id}: still loading");
            assert_eq!(vitals.held(id), id != 2, "{id}");
            app.world_mut().entity_mut(entity).remove::<Recovery>();
            app.update();
            app.update();
            assert_eq!((purse(&app), vitals.held(id)), (expected, held), "{id}");
            app.world_mut().despawn(entity);
            assert!(!vitals.held(id));
        }
    }
}
