//! The two experience buffs that an apprentice shares with the guardian.
//!
//! Hunting fills the cumulated buff for a day. After an hour the apprentice
//! can pass it on: a fifth goes to the guardian and the rest comes back, both
//! as accumulated buffs. Each monster then uses up ten points and gives a
//! tenth more experience. All of it ends with the place in the academy.
//!
//! The database holds the points. What a session adds and uses is kept as a
//! difference and written every half minute, at a pass and at logout, in the
//! queue of the account. Two accounts can therefore change the same points.
use super::publish::Buffs;
use super::*;
use chrono::{DateTime, TimeDelta, Utc};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;
use tokio::sync::oneshot::error::TryRecvError;

/// From the guide: used up by one monster.
const POINTS_USED: u32 = 10;
/// The guide does not say what a monster adds. The same amount is a local
/// choice. An apprentice then gets the bonus for four of five monsters.
const POINTS_ADDED: u32 = 10;
/// A local limit for each buff.
const MOST_POINTS: u32 = 1_000_000;
const SAVE_EVERY: Duration = Duration::from_secs(30);

fn lifetime() -> TimeDelta {
    TimeDelta::minutes(ACADEMY_BUFF_MINUTES.into())
}

/// The client asks for the pass from this age on (0x866276).
fn age_to_pass() -> TimeDelta {
    TimeDelta::hours(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Own {
    pub started: DateTime<Utc>,
    pub points: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Share {
    pub source: u32,
    pub expires: DateTime<Utc>,
    pub points: u32,
}

/// As the database has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Held {
    pub own: Option<Own>,
    pub shares: Vec<Share>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Change {
    pub gained: u32,
    /// When the first of these points came.
    pub begun: Option<DateTime<Utc>>,
    /// By the member who passed the buff on.
    pub spent: BTreeMap<u32, u32>,
}

impl Change {
    fn is_empty(&self) -> bool {
        self.gained == 0 && self.spent.is_empty()
    }
}

#[derive(Debug)]
enum Work {
    Read,
    Save,
    Pass { guardian: u32 },
}

#[derive(Debug)]
pub(super) struct Outcome {
    pub held: Held,
    pub passed: bool,
}

type Job = (Work, Receiver<Result<Outcome, sqlx::Error>>);

struct Trainee {
    account: i32,
    academy: u32,
    apprentice: bool,
    here: bool,
    held: Option<Held>,
    /// Part of the running job, and what came after it.
    sent: Change,
    pending: Change,
    job: Option<Job>,
    /// Somebody else changed the points.
    outdated: bool,
    wants_pass: bool,
    next: Duration,
}

impl Trainee {
    fn own(&self) -> Option<Own> {
        let held = self.held.as_ref()?;
        let gained = self.sent.gained + self.pending.gained;
        match held.own {
            Some(own) => Some(Own { points: (own.points + gained).min(MOST_POINTS), ..own }),
            None => {
                let started = self.sent.begun.or(self.pending.begun)?;
                (gained > 0).then_some(Own { started, points: gained.min(MOST_POINTS) })
            },
        }
    }

    fn shares(&self, now: DateTime<Utc>) -> impl Iterator<Item = Share> + '_ {
        self.held.iter().flat_map(|held| &held.shares).filter_map(move |share| {
            let used = [&self.sent, &self.pending].iter().filter_map(|change| change.spent.get(&share.source)).sum();
            let points = share.points.saturating_sub(used);
            (points > 0 && share.expires > now).then_some(Share { points, ..*share })
        })
    }

    fn earn(&mut self, now: DateTime<Utc>) {
        if !self.apprentice || self.held.is_none() {
            return;
        }
        if self.own().is_some_and(|own| now - own.started >= lifetime() || own.points >= MOST_POINTS) {
            return;
        }
        self.pending.gained += POINTS_ADDED;
        self.pending.begun.get_or_insert(now);
    }

    /// The buff that ends first is used first, one for each monster.
    fn spend(&mut self, now: DateTime<Utc>) -> bool {
        let Some(share) = self.shares(now).min_by_key(|share| (share.expires, share.source)) else { return false };
        *self.pending.spent.entry(share.source).or_default() += share.points.min(POINTS_USED);
        true
    }
}

#[derive(Resource, Default)]
pub(crate) struct Training {
    trainees: HashMap<u32, Trainee>,
    who: HashMap<Entity, u32>,
    /// Owner and source of what was just passed on. The client names the source.
    pub(super) fresh: HashSet<(u32, u32)>,
}

impl Training {
    /// A monster gave experience to this player. Returns what the accumulated
    /// buff adds to it.
    pub(crate) fn hunted(&mut self, player: Entity, experience: u64) -> u64 {
        self.hunted_at(player, experience, Utc::now())
    }

    fn hunted_at(&mut self, player: Entity, experience: u64, now: DateTime<Utc>) -> u64 {
        let Some(trainee) = self.who.get(&player).and_then(|id| self.trainees.get_mut(id)) else { return 0 };
        if experience == 0 {
            return 0;
        }
        trainee.earn(now);
        if trainee.spend(now) { experience.div_ceil(10) } else { 0 }
    }

    /// `None` until the points have been read.
    pub(super) fn buffs(&self, character: u32, now: DateTime<Utc>) -> Option<Buffs> {
        let trainee = self.trainees.get(&character)?;
        trainee.held.as_ref()?;
        // The last minute counts as one. 0 would mean that it is over.
        let left = |until: DateTime<Utc>| {
            let seconds = (until - now).num_seconds().max(0) as u32;
            seconds.div_ceil(60).min(ACADEMY_BUFF_MINUTES)
        };
        Some(Buffs {
            own: trainee.own().map(|own| (left(own.started + lifetime()), own.points)),
            shares: trainee
                .shares(now)
                .map(|share| (share.source, (left(share.expires).max(1), share.points)))
                .collect(),
        })
    }

    #[cfg(test)]
    pub(super) fn hold_for_test(&mut self, player: Entity, character: u32, academy: u32, apprentice: bool, held: Held) {
        let trainee = Trainee { held: Some(held), here: true, ..Trainee::new(1, academy, apprentice) };
        self.trainees.insert(character, trainee);
        self.who.insert(player, character);
    }

    #[cfg(test)]
    pub(super) fn answer_for_test(&mut self, character: u32, outcome: Outcome) {
        let (send, result) = tokio::sync::oneshot::channel();
        assert!(send.send(Ok(outcome)).is_ok());
        self.trainees.get_mut(&character).unwrap().job.as_mut().expect("a running job").1 = result;
    }

    #[cfg(test)]
    pub(super) fn working_for_test(&self, character: u32) -> Option<&'static str> {
        self.trainees.get(&character)?.job.as_ref().map(|(work, _)| match work {
            Work::Read => "read",
            Work::Save => "save",
            Work::Pass { .. } => "pass",
        })
    }
}

impl Trainee {
    fn new(account: i32, academy: u32, apprentice: bool) -> Self {
        Trainee {
            account,
            academy,
            apprentice,
            here: false,
            held: None,
            sent: Change::default(),
            pending: Change::default(),
            job: None,
            outdated: false,
            wants_pass: false,
            next: Duration::ZERO,
        }
    }
}

async fn run(pool: PgPool, character: u32, change: Change, pass: bool, now: DateTime<Utc>) -> Result<Outcome, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let outcome = save(&mut tx, character, &change, pass, now).await?;
    tx.commit().await?;
    Ok(outcome)
}

/// Write the difference, pass the buff on if asked to, and read what is left.
pub(super) async fn save(
    db: &mut PgConnection,
    character: u32,
    change: &Change,
    pass: bool,
    now: DateTime<Utc>,
) -> Result<Outcome, sqlx::Error> {
    let id = character as i32;
    if pass || !change.is_empty() {
        store::lock(db).await?;
    }
    if change.gained > 0 {
        // Nothing is added for a member who has left meanwhile.
        sqlx::query(
            "INSERT INTO local_academy_training(character_id,started,points)
             SELECT character_id,$2::timestamptz,least($3::int,$4::int) FROM local_academy_member WHERE character_id=$1 AND role=2
             ON CONFLICT(character_id) DO UPDATE SET points=least(local_academy_training.points+$3::int,$4::int)",
        )
        .bind(id)
        .bind(change.begun.unwrap_or(now))
        .bind(change.gained as i32)
        .bind(MOST_POINTS as i32)
        .execute(&mut *db)
        .await?;
    }
    for (&source, &points) in &change.spent {
        let gone = sqlx::query("DELETE FROM local_academy_share WHERE character_id=$1 AND source=$2 AND points<=$3")
            .bind(id)
            .bind(source as i32)
            .bind(points as i32)
            .execute(&mut *db)
            .await?;
        if gone.rows_affected() == 0 {
            sqlx::query("UPDATE local_academy_share SET points=points-$3 WHERE character_id=$1 AND source=$2")
                .bind(id)
                .bind(source as i32)
                .bind(points as i32)
                .execute(&mut *db)
                .await?;
        }
    }
    let passed = pass && hand_over(db, id, now).await?;
    let own: Option<(DateTime<Utc>, i32)> =
        sqlx::query_as("SELECT started,points FROM local_academy_training WHERE character_id=$1")
            .bind(id)
            .fetch_optional(&mut *db)
            .await?;
    let shares: Vec<(i32, DateTime<Utc>, i32)> = sqlx::query_as(
        "SELECT source,expires,points FROM local_academy_share WHERE character_id=$1 AND expires>$2 ORDER BY source",
    )
    .bind(id)
    .bind(now)
    .fetch_all(&mut *db)
    .await?;
    let held = Held {
        own: own.map(|(started, points)| Own { started, points: points as u32 }),
        shares: shares
            .into_iter()
            .map(|(source, expires, points)| Share { source: source as u32, expires, points: points as u32 })
            .collect(),
    };
    Ok(Outcome { held, passed })
}

async fn hand_over(db: &mut PgConnection, apprentice: i32, now: DateTime<Utc>) -> Result<bool, sqlx::Error> {
    let taken: Option<(i32, i32)> = sqlx::query_as(
        "DELETE FROM local_academy_training t USING local_academy_member a, local_academy_member g
          WHERE t.character_id=$1 AND a.character_id=t.character_id AND a.role=2
            AND g.academy_id=a.academy_id AND g.role=0 AND t.started<=$2
         RETURNING t.points,g.character_id",
    )
    .bind(apprentice)
    .bind(now - age_to_pass())
    .fetch_optional(&mut *db)
    .await?;
    let Some((points, guardian)) = taken else { return Ok(false) };
    let fifth = points / 5;
    for (owner, part) in [(guardian, fifth), (apprentice, points - fifth)] {
        if part == 0 {
            continue;
        }
        // The client has one icon for each source. More points join the old
        // ones and the time starts again, which is a local choice.
        sqlx::query(
            "INSERT INTO local_academy_share AS s(character_id,source,expires,points) VALUES($1,$2,$3,$4)
             ON CONFLICT(character_id,source) DO UPDATE SET expires=excluded.expires,
               points=CASE WHEN s.expires<=$5 THEN excluded.points ELSE least(s.points+excluded.points,$6) END",
        )
        .bind(owner)
        .bind(apprentice)
        .bind(now + lifetime())
        .bind(part)
        .bind(now)
        .bind(MOST_POINTS as i32)
        .execute(&mut *db)
        .await?;
    }
    Ok(true)
}

pub(super) fn serve(
    config: Res<GameConfig>,
    academies: Res<Academies>,
    mut training: ResMut<Training>,
    players: Query<PartyPeer>,
    mut requests: MessageReader<PlayerInputEvent<AcademyPassBuff>>,
    mut store: Store,
    time: Res<Time<Real>>,
) {
    let wishes: HashSet<Entity> = requests.read().map(|event| event.player).collect();
    if !config.systems.academy {
        *training = Training::default();
        return;
    }
    let Training { trainees, who, fresh } = &mut *training;
    who.clear();
    trainees.values_mut().for_each(|trainee| trainee.here = false);
    for peer in &players {
        let id = peer.player.character.id;
        if peer.player.character.state != SpawningState::Finished || !academies.known.contains_key(&peer.entity) {
            // Not looked up, or on the way to another map. Nothing is known to have ended.
            if let Some(trainee) = trainees.get_mut(&id) {
                trainee.here = true;
            }
            continue;
        }
        let seat = academies.of(id).and_then(|group| Some((group.id, group.seat(id)?.role)));
        let Some((academy, role)) = seat else {
            trainees.remove(&id);
            continue;
        };
        if trainees.get(&id).is_some_and(|trainee| trainee.academy != academy) {
            trainees.remove(&id);
        }
        let apprentice = role == AcademyRole::Apprentice;
        let trainee = trainees.entry(id).or_insert_with(|| Trainee::new(peer.player.user.id, academy, apprentice));
        trainee.here = true;
        trainee.apprentice = apprentice;
        trainee.wants_pass |= apprentice && wishes.contains(&peer.entity);
        who.insert(peer.entity, id);
    }

    let mut received = Vec::new();
    for (&id, trainee) in trainees.iter_mut() {
        let Some((_, result)) = &mut trainee.job else { continue };
        let result = match result.try_recv() {
            Err(TryRecvError::Empty) => continue,
            Err(TryRecvError::Closed) => None,
            Ok(Ok(outcome)) => Some(outcome),
            Ok(Err(error)) => {
                tracing::error!(%error, character = id, "Academy buffs were not saved");
                None
            },
        };
        let (work, _) = trainee.job.take().expect("a finished job");
        // After a failure it is not known what was stored, so it is read again.
        trainee.sent = Change::default();
        trainee.held = None;
        if let Some(outcome) = result {
            trainee.held = Some(outcome.held);
            if let (Work::Pass { guardian }, true) = (work, outcome.passed) {
                received.push((id, id));
                received.push((guardian, id));
            }
        }
    }
    for (owner, source) in received {
        if let Some(trainee) = trainees.get_mut(&owner) {
            trainee.outdated |= owner != source;
            fresh.insert((owner, source));
        }
    }

    let now = Utc::now();
    let elapsed = time.elapsed();
    for (&id, trainee) in trainees.iter_mut().filter(|(_, trainee)| trainee.job.is_none()) {
        let mut work = None;
        if std::mem::take(&mut trainee.wants_pass) && trainee.own().is_some_and(|own| now - own.started >= age_to_pass()) {
            let guardian = academies.of(id).and_then(Group::guardian).map(|seat| seat.character);
            let here = |id: u32| players.iter().find(|peer| peer.player.character.id == id);
            if let Some(guardian) = guardian.filter(|&guardian| here(guardian).is_some()) {
                work = Some(Work::Pass { guardian });
            } else if let Some(peer) = here(id) {
                peer.client.send(AcademyShares::GuardianOffline);
            }
        }
        let due = elapsed >= trainee.next;
        let work = match work {
            Some(work) => work,
            None if !trainee.pending.is_empty() && (due || !trainee.here) => Work::Save,
            None if trainee.here && (trainee.outdated || trainee.held.is_none() && due) => Work::Read,
            None => continue,
        };
        trainee.outdated = false;
        trainee.next = elapsed + SAVE_EVERY;
        trainee.sent = std::mem::take(&mut trainee.pending);
        let pass = matches!(work, Work::Pass { .. });
        let task = run((**store.pool).clone(), id, trainee.sent.clone(), pass, now);
        trainee.job = Some((work, store.writes.enqueue(&store.tasks, trainee.account, task)));
    }
    trainees.retain(|_, trainee| trainee.here || trainee.job.is_some() || !trainee.pending.is_empty());
    fresh.retain(|(owner, _)| trainees.contains_key(owner));
}

#[cfg(test)]
#[path = "training_tests.rs"]
mod tests;
