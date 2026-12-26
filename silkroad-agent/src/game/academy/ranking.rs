//! The daily honor ranking. The database decides it once for each day, the
//! agent answers from memory. Grades and buffs follow from the place.
use super::*;
use crate::comp::pos::Position;
use crate::world::EntityLookup;
use sqlx::{PgConnection, PgPool};

/// "more than 10 points of evaluation points", from the client's guide.
const EVALUATION_NEEDED: i32 = 10;
const PLACES: i64 = 50;
/// How often the agent looks for a new day. Names, levels and guilds in the
/// list are as old as this. Local choice.
const REFRESH: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Ranked {
    pub character: u32,
    pub row: AcademyRank,
}

#[derive(Resource, Default)]
pub(crate) struct Ranking {
    loaded: bool,
    pub(super) rows: Vec<Ranked>,
}

// The Guardian row always loads com_honor_level_%d.ddj, even without a
// leaderboard place. Use the remaining star texture for unranked academies.
// Buffs use rank_of (zero without a place), never this display value.
pub(super) const UNRANKED_BADGE: u8 = 5;

/// Map leaderboard position to the client's honor texture.
pub(super) fn grade(rank: usize) -> u8 {
    match rank {
        1..=5 => 1,
        6..=15 => 2,
        16..=30 => 3,
        31..=50 => 4,
        _ => UNRANKED_BADGE,
    }
}

impl Ranking {
    #[cfg(test)]
    pub(super) fn for_test(rows: Vec<Ranked>) -> Self {
        Ranking { loaded: true, rows }
    }

    /// 0 without a place.
    pub(super) fn rank_of(&self, character: u32) -> usize {
        self.rows.iter().find(|ranked| ranked.character == character).map_or(0, |ranked| ranked.row.rank as usize)
    }

    pub(super) fn grade_of(&self, character: u32) -> u8 {
        grade(self.rank_of(character))
    }

    /// The database has already done the same.
    pub(super) fn forget(&mut self, character: u32) {
        self.rows.retain(|ranked| ranked.character != character);
    }
}

/// The grade that an academy shows is the one of its guardian.
pub(super) fn grade_for(ranking: &Ranking, group: &Group) -> u8 {
    group.guardian().map_or(UNRANKED_BADGE, |guardian| ranking.grade_of(guardian.character))
}

async fn read(pool: PgPool, today: chrono::NaiveDate) -> Result<Vec<Ranked>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let rows = settle(&mut tx, today).await?;
    tx.commit().await?;
    Ok(rows)
}

/// Make the ranking of a new day, once, and read it. A day that passed while
/// the server was down is not made up for.
pub(super) async fn settle(db: &mut PgConnection, today: chrono::NaiveDate) -> Result<Vec<Ranked>, sqlx::Error> {
    let known: Option<chrono::NaiveDate> =
        sqlx::query_scalar("SELECT day FROM local_academy_ranking_day").fetch_optional(&mut *db).await?;
    if known.is_none_or(|day| day < today) {
        store::lock(db).await?;
        // Whoever held the lock before may have done it.
        let started = sqlx::query(
            "INSERT INTO local_academy_ranking_day(day) VALUES($1)
             ON CONFLICT(one_row) DO UPDATE SET day=excluded.day WHERE local_academy_ranking_day.day<excluded.day",
        )
        .bind(today)
        .execute(&mut *db)
        .await?;
        if started.rows_affected() == 1 {
            sqlx::query("DELETE FROM local_academy_ranking").execute(&mut *db).await?;
            sqlx::query(
                "INSERT INTO local_academy_ranking(rank,character_id)
                 SELECT row_number() OVER best,s.character_id FROM local_academy_standing s
                   JOIN local_academy_member m ON m.character_id=s.character_id AND m.role=0
                   JOIN characters c ON c.id=s.character_id AND c.deletion_end IS NULL
                  WHERE s.evaluation>$1
                 WINDOW best AS (ORDER BY s.evaluation DESC,s.graduates DESC,s.character_id)
                  ORDER BY 1 LIMIT $2",
            )
            .bind(EVALUATION_NEEDED)
            .bind(PLACES)
            .execute(&mut *db)
            .await?;
        }
    }
    let rows: Vec<(i16, i32, String, i16, i16, i32, Option<String>)> = sqlx::query_as(
        "SELECT r.rank,c.id,c.charname,c.level,c.max_level,coalesce(s.graduates,0),g.name
           FROM local_academy_ranking r JOIN characters c ON c.id=r.character_id
           LEFT JOIN local_academy_standing s ON s.character_id=c.id
           LEFT JOIN local_guild_member gm ON gm.character_id=c.id LEFT JOIN local_guild g ON g.id=gm.guild_id
          ORDER BY r.rank",
    )
    .fetch_all(&mut *db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(rank, character, name, level, max_level, graduates, guild)| Ranked {
            character: character as u32,
            row: AcademyRank {
                rank: rank as u32,
                grade: grade(rank as usize),
                name,
                level: level as u8,
                max_level: max_level as u8,
                graduates: graduates as u32,
                guild: guild.unwrap_or_default(),
            },
        })
        .collect())
}

pub(super) fn refresh(
    config: Res<GameConfig>,
    mut ranking: ResMut<Ranking>,
    mut reading: Local<Option<Receiver<Result<Vec<Ranked>, sqlx::Error>>>>,
    mut next: Local<Duration>,
    time: Res<Time<Real>>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    use tokio::sync::oneshot::error::TryRecvError;
    if let Some(result) = reading.as_mut() {
        match result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(rows)) => *ranking = Ranking { loaded: true, rows },
            Ok(Err(error)) => tracing::error!(%error, "The honor ranking was not read"),
            Err(TryRecvError::Closed) => {},
        }
        *reading = None;
    }
    if config.systems.academy && time.elapsed() >= *next {
        *next = time.elapsed() + REFRESH;
        // The guide says 12:00 AM. The clock of the server decides, as for events.
        let today = chrono::Local::now().date_naive();
        *reading = Some(tasks.create_task(read((**pool).clone(), today)));
    }
}

pub(super) fn serve(
    config: Res<GameConfig>,
    ranking: Res<Ranking>,
    players: Query<PartyPeer>,
    lookup: Res<EntityLookup>,
    npcs: Query<(&Position, &NPC)>,
    mut requests: MessageReader<PlayerInputEvent<AcademyRankingRequest>>,
) {
    // One answer for each player and frame, whatever a client sends.
    let mut wanted: HashMap<Entity, u32> = requests.read().map(|event| (event.player, event.input.npc)).collect();
    for (player, npc) in wanted.drain() {
        let Ok(peer) = players.get(player) else { continue };
        if !config.systems.academy || peer.player.character.state != SpawningState::Finished {
            continue;
        }
        let keeper = lookup.get_entity_for_id(npc).and_then(|npc| npcs.get(npc).ok()).is_some_and(|(place, npc)| {
            npc.option_mask & (1 << NPC_MENU_BIT_HONOR_RANKING) != 0
                && place.gap_to(peer.position) < MAX_TARGET_DISTANCE
        });
        peer.client.send(if keeper && ranking.loaded {
            AcademyRanking::Success { rows: ranking.rows.iter().map(|ranked| ranked.row.clone()).collect() }
        } else {
            AcademyRanking::Failure { reason: reason::FAILED }
        });
    }
}
