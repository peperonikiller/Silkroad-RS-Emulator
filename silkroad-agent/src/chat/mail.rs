use crate::{
    comp::{net::Client, player::Player},
    ext::DbPool,
    input::PlayerInputEvent,
    tasks::TaskCreator,
};
use super::limits::{breaks_line, Throttle};
use bevy::prelude::{Entity, Local, MessageReader, Query, Res, Time};
use silkroad_protocol::mail::*;
use sqlx::{PgConnection, PgPool};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Unanswered requests per player.
const WAITING_LIMIT: usize = 8;
/// Players served at the same time, one request each.
const PARALLEL: usize = 4;
/// The window of the client says "Msg: 0 / 100".
const INBOX_LIMIT: i64 = 100;
/// Messages from one account that may sit in one inbox. Deleting them makes room.
const SENDER_LIMIT: i64 = 10;

/// Letters are kept for this long. Owner decision.
const KEPT_SECONDS: i64 = 30 * 24 * 60 * 60;

/// When a letter ends. One with an item that still waits is not deleted, so its
/// time starts over whenever it is shown.
pub(super) fn end_of(sent: i64, item_waits: bool) -> u32 {
    let from = if item_waits { chrono::Utc::now().timestamp() } else { sent };
    letter_date(from + KEPT_SECONDS)
}

/// Remove what is too old from one inbox. Nobody loses an item this way.
/// The client writes "No time limit" on letters of a guild (00EDB6D0), so they stay.
async fn sweep(db: &mut PgConnection, recipient: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM personal_mail WHERE recipient=$1 AND (item_ref IS NULL OR claimed) AND kind<>$3
         AND sent < now() - $2 * interval '1 second'",
    )
    .bind(recipient)
    .bind(KEPT_SECONDS)
    .bind(i16::from(GUILD))
    .execute(db)
    .await
    .map(|_| ())
}

/// The date of a letter from seconds since 1970.
fn letter_date(seconds: i64) -> u32 {
    chrono::DateTime::from_timestamp(seconds, 0).map_or(0, silkroad_protocol::spawn::pack_client_server_time)
}

fn operation(c: &Command) -> u8 {
    match c {
        Command::Check => 1,
        Command::Open { .. } => 2,
        Command::Send { .. } => 3,
        Command::Delete { .. } => 4,
        Command::List => 5,
        Command::Sync { .. } => 6,
    }
}
fn failed(op: u8) -> Outcome {
    Outcome::Fail { op, error: 0xdc12 }
}
fn valid(s: &str, limit: usize) -> bool {
    !s.trim().is_empty()
        && s.encode_utf16().count() <= limit
        && !s.chars().any(|c| c.is_control() && !matches!(c, '\r' | '\n'))
}
/// Names and subjects appear in lists, where a line break could fake an entry.
fn valid_line(s: &str, limit: usize) -> bool {
    valid(s, limit) && !s.contains(breaks_line)
}
type Delivery = Vec<(i32, NewPost)>;
type Response = Result<(Outcome, Delivery), sqlx::Error>;
async fn execute(
    db: &mut PgConnection,
    actor: i32,
    cmd: Command,
    delivery: &mut Delivery,
    // Lower case names of characters that block letters from the actor.
    refusing: &HashSet<String>,
) -> Result<Outcome, sqlx::Error> {
    let op = operation(&cmd);
    sweep(&mut *db, actor).await?;
    let data = match cmd {
        Command::Check => {
            let (n, unread): (i64, Option<bool>) =
                sqlx::query_as("SELECT count(*),bool_or(NOT opened) FROM personal_mail WHERE recipient=$1")
                    .bind(actor)
                    .fetch_one(db)
                    .await?;
            Data::Status {
                state: if unread == Some(true) { 2 } else { u8::from(n > 0) },
                total: n as u16,
            }
        },
        Command::List => {
            let messages=sqlx::query_as::<_,(i64,bool,String,String,i64,i16,Option<i32>,bool)>("SELECT id,opened,sender,subject,extract(epoch from sent)::bigint,kind,item_ref,claimed FROM personal_mail WHERE recipient=$1 ORDER BY id DESC LIMIT $2").bind(actor).bind(INBOX_LIMIT).fetch_all(db).await?;
            Data::Inbox {
                total: messages.len() as u16,
                more: messages.iter().filter(|letter| letter.5 == i16::from(GUILD)).count() as u8,
                rows: messages
                    .into_iter()
                    .map(|(id, opened, sender, subject, sent, kind, item, claimed)| Header {
                        kind: kind as u8,
                        id: id as u64,
                        flags: opened as u8 | ((claimed as u8) << 1),
                        sender,
                        subject,
                        sent: letter_date(sent),
                        expires: end_of(sent, item.is_some() && !claimed),
                        items: item.into_iter().map(|id| id as u32).collect(),
                    })
                    .collect(),
            }
        },
        Command::Open { id } => {
            let Some((body, item, amount)) = sqlx::query_as::<_, (String, Option<i32>, i16)>(
                "UPDATE personal_mail SET opened=true WHERE id=$1 AND recipient=$2 RETURNING body,item_ref,quantity",
            )
            .bind(id as i64)
            .bind(actor)
            .fetch_optional(db)
            .await?
            else {
                return Ok(failed(op));
            };
            Data::Message {
                id,
                body,
                attachments: item
                    .and_then(|r| super::attachment::item(r, amount))
                    .map(|it| crate::game::chest::build_item_content_data(&it))
                    .into_iter()
                    .collect(),
            }
        },
        Command::Send {
            kind,
            subject,
            body,
            recipients,
        } => {
            if !matches!(kind, PERSONAL | GUILD | ALLIANCE)
                || recipients.is_empty()
                || recipients.len() > 50
                || kind == PERSONAL && recipients.len() != 1
                || (!subject.is_empty() && !valid_line(&subject, 40))
                || !valid(&body, 512)
                || body.starts_with("$&^#")
                || recipients.iter().any(|n| !valid_line(n, 16))
            {
                return Ok(failed(op));
            }
            // Serialize mailbox capacity checks and guild membership changes in the same order.
            sqlx::query("SELECT pg_advisory_xact_lock(781036721)")
                .execute(&mut *db)
                .await?;
            let mut failed_names = Vec::new();
            let mut seen = std::collections::HashSet::new();
            for name in recipients {
                if !seen.insert(name.to_lowercase()) {
                    continue;
                }
                // The same answer as for an unknown name.
                if refusing.contains(&name.to_lowercase()) {
                    failed_names.push(Rejected { name: name.into(), error: 0xdc12 });
                    continue;
                }
                // This lock never waits for one that a trade or a block list
                // holds, so the order of the names does not matter.
                let target = sqlx::query_as::<_, (i32, String, bool)>(
                    "SELECT r.id,s.charname,$3=3 AND EXISTS (SELECT 1 FROM local_guild_member gm
                      JOIN local_guild_member own USING(guild_id) WHERE gm.character_id=s.id AND own.character_id=r.id)
                  FROM characters s JOIN characters r ON r.server_id=s.server_id
                  WHERE s.id=$1 AND lower(r.charname)=lower($2) AND r.deletion_end IS NULL
                  AND CASE $3 WHEN 1 THEN true
                  WHEN 2 THEN EXISTS (SELECT 1 FROM local_guild_member gm JOIN local_guild_member dest USING(guild_id)
                      WHERE gm.character_id=s.id AND dest.character_id=r.id)
                  ELSE EXISTS (SELECT 1 FROM local_guild_member gm
                      JOIN local_alliance_guild mine ON mine.guild_id=gm.guild_id
                      JOIN local_alliance_guild ally ON ally.alliance_id=mine.alliance_id
                      JOIN local_guild_member dest ON dest.guild_id=ally.guild_id AND dest.grade=3
                      WHERE gm.character_id=s.id AND dest.character_id=r.id) END FOR KEY SHARE OF r",
                )
                .bind(actor)
                .bind(name.as_str())
                .bind(i32::from(kind))
                .fetch_optional(&mut *db)
                .await?;
                let Some((recipient, sender, own_guild)) = target else {
                    failed_names.push(Rejected { name: name.into(), error: 0xdc12 });
                    continue;
                };
                // The alliance list of the client names the own master too, who
                // gets no letter of this kind. That is no failure to report.
                if own_guild {
                    continue;
                }
                sweep(&mut *db, recipient).await?;
                let Some((id, sent)) = sqlx::query_as::<_, (i64, i64)>(
                    "INSERT INTO personal_mail(recipient,sender,subject,body,kind,sender_id)
                   SELECT $1,$2,$3,$4,$5,$6 WHERE (SELECT count(*) FROM personal_mail WHERE recipient=$1)<$7
                   AND (SELECT count(*) FROM personal_mail m WHERE m.recipient=$1 AND m.item_ref IS NULL
                     AND m.sender_id IN (SELECT alt.id FROM characters me
                       JOIN characters alt ON alt.user_id=me.user_id AND alt.server_id=me.server_id WHERE me.id=$6))<$8
                   RETURNING id,extract(epoch from sent)::bigint",
                )
                .bind(recipient)
                .bind(&sender)
                .bind(&subject)
                .bind(&body)
                .bind(kind as i16)
                .bind(actor)
                .bind(INBOX_LIMIT)
                .bind(SENDER_LIMIT)
                .fetch_optional(&mut *db)
                .await?
                else {
                    failed_names.push(Rejected { name: name.into(), error: 0xdc13 });
                    continue;
                };
                delivery.push((
                    recipient,
                    NewPost {
                        result: 1,
                        header: Header {
                            kind,
                            id: id as u64,
                            flags: 0,
                            sender,
                            subject: subject.clone(),
                            sent: letter_date(sent),
                            expires: end_of(sent, false),
                            items: vec![],
                        },
                    },
                ));
            }
            if delivery.is_empty() {
                return Ok(failed(op));
            }
            Data::Sent {
                kind,
                sent: delivery.len() as u8,
                failed: failed_names,
            }
        },
        Command::Delete { ids } => {
            if ids.is_empty() || ids.len() > INBOX_LIMIT as usize {
                return Ok(failed(op));
            }
            let mut results = vec![];
            for id in ids {
                // The client leaves out letters whose item nobody took, unless the player ticked
                // that they may go too (00ED8E67).
                let n = sqlx::query("DELETE FROM personal_mail WHERE id=$1 AND recipient=$2")
                .bind(id as i64)
                .bind(actor)
                .execute(&mut *db)
                .await?
                .rows_affected();
                results.push(Deleted { id, result: n as u16 });
            }
            Data::Deleted { results, extra: vec![] }
        },
        Command::Sync { ids } => {
            if ids.len() > 100 {
                return Ok(failed(op));
            }
            let owned = sqlx::query_scalar::<_, i64>("SELECT id FROM personal_mail WHERE recipient=$1")
                .bind(actor)
                .fetch_all(db)
                .await?;
            Data::Synced {
                total: owned.len() as u16,
                states: ids
                    .into_iter()
                    .map(|id| State {
                        id,
                        exists: owned.contains(&(id as i64)) as u8,
                    })
                    .collect(),
            }
        },
    };
    Ok(Outcome::Ok { data })
}
/// The kinds of letters.
const PERSONAL: u8 = 1;
/// To members of the own guild.
const GUILD: u8 = 2;
/// To the masters of the allied guilds. Any member can write them.
const ALLIANCE: u8 = 3;

/// From this level on a guild can send letters to its members (SRO_GGW_GDG_PAPER).
const GUILD_LETTER_LEVEL: i16 = 3;
/// And from this one to the masters of its allies. 0xed9ddc checks the same.
const ALLIANCE_LETTER_LEVEL: i16 = 4;

async fn guild_may_write(db: &mut PgConnection, actor: i32, level: i16) -> Result<bool, sqlx::Error> {
    // The level stays the same until the letters are stored.
    sqlx::query("SELECT pg_advisory_xact_lock(781036721)").execute(&mut *db).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM local_guild_member m JOIN local_guild g ON g.id=m.guild_id
         WHERE m.character_id=$1 AND g.level>=$2)",
    )
    .bind(actor)
    .bind(level)
    .fetch_one(db)
    .await
}

async fn apply(pool: PgPool, actor: i32, cmd: Command, block_lists: bool, guild_levels: bool) -> Response {
    let mut tx = pool.begin().await?;
    let mut delivery = Vec::new();
    let refusing = match &cmd {
        Command::Send { recipients, .. } if block_lists && recipients.len() <= 50 => {
            crate::game::block_list::refusing_letters(&mut tx, actor, recipients).await?
        },
        _ => HashSet::new(),
    };
    let allowed = match cmd {
        Command::Send { kind: GUILD, .. } if guild_levels => guild_may_write(&mut tx, actor, GUILD_LETTER_LEVEL).await?,
        // Without the switch there are no alliances.
        Command::Send { kind: ALLIANCE, .. } => {
            guild_levels && guild_may_write(&mut tx, actor, ALLIANCE_LETTER_LEVEL).await?
        },
        _ => true,
    };
    if !allowed {
        return Ok((failed(operation(&cmd)), delivery));
    }
    let out = execute(&mut tx, actor, cmd, &mut delivery, &refusing).await?;
    tx.commit().await?;
    Ok((out, delivery))
}
struct Active {
    player: Entity,
    character: i32,
    op: u8,
    result: Receiver<Response>,
}
/// Players take turns, so a full queue of one player delays the others by at
/// most one request each. Requests of one player run in order.
pub(super) struct Queue {
    waiting: HashMap<Entity, VecDeque<(i32, Command)>>,
    turns: VecDeque<Entity>,
    active: Vec<Active>,
    sends: Throttle,
    boxes: Boxes,
}

/// The letters that each client holds. The official client adds every header it gets to its box and
/// asks for the list only while it holds fewer letters than there are (00EDD90B, 00ED7EFD). A letter
/// that it already got would appear twice. It empties the box at logout (0070E580) and starts the next
/// visit with `Check`. A client that never sends `Check` always gets the whole list.
#[derive(Default)]
struct Boxes(HashMap<Entity, HashSet<u64>>);
impl Boxes {
    fn start(&mut self, player: Entity) {
        self.0.insert(player, HashSet::new());
    }
    fn announced(&mut self, player: Entity, id: u64) {
        if let Some(held) = self.0.get_mut(&player) {
            held.insert(id);
        }
    }
    /// Takes the letters out of an answer that the client already holds.
    fn only_new(&mut self, player: Entity, answer: &mut Outcome) {
        if let (Some(held), Outcome::Ok { data: Data::Inbox { rows, .. } }) = (self.0.get_mut(&player), answer) {
            rows.retain(|row| held.insert(row.id));
        }
    }
}
impl Default for Queue {
    fn default() -> Self {
        Queue {
            waiting: HashMap::new(),
            turns: VecDeque::new(),
            active: Vec::new(),
            // A burst of five letters, then one every ten seconds.
            sends: Throttle::new(5, Duration::from_secs(10)),
            boxes: Boxes::default(),
        }
    }
}
impl Queue {
    fn accept(&mut self, player: Entity, account: i32, character: i32, cmd: Command, now: Duration) -> bool {
        let waiting = self.waiting.get(&player).map_or(0, VecDeque::len);
        if waiting >= WAITING_LIMIT || matches!(cmd, Command::Send { .. }) && !self.sends.allow(account, now) {
            return false;
        }
        if waiting == 0 {
            self.turns.push_back(player);
        }
        self.waiting.entry(player).or_default().push_back((character, cmd));
        true
    }
    fn next(&mut self) -> Option<(Entity, i32, Command)> {
        if self.active.len() >= PARALLEL {
            return None;
        }
        let turn = self
            .turns
            .iter()
            .position(|player| self.active.iter().all(|job| job.player != *player))?;
        let player = self.turns.remove(turn)?;
        let jobs = self.waiting.get_mut(&player)?;
        let (character, cmd) = jobs.pop_front()?;
        if jobs.is_empty() {
            self.waiting.remove(&player);
        } else {
            self.turns.push_back(player);
        }
        Some((player, character, cmd))
    }
}
pub(super) fn handle(
    mut q: Local<Queue>,
    mut requests: MessageReader<PlayerInputEvent<MailRequest>>,
    players: Query<(Entity, &Client, &Player)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
    config: Res<crate::config::GameConfig>,
    time: Res<Time>,
) {
    for e in requests.read() {
        if let Ok((_, client, p)) = players.get(e.player) {
            let cmd = e.input.command.clone();
            if matches!(cmd, Command::Check) {
                q.boxes.0.retain(|player, _| players.contains(*player));
                q.boxes.start(e.player);
            }
            if !q.accept(e.player, p.user.id, p.character.id as i32, cmd, time.elapsed()) {
                client.send(MailReply {
                    result: failed(operation(&e.input.command)),
                });
            }
        }
    }
    let Queue { active, boxes, .. } = &mut *q;
    active.retain_mut(|job| {
        let mut result = match job.result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Ok((r, delivery))) => {
                for (recipient, post) in delivery {
                    if let Some((player, client, _)) = players.iter().find(|(_, _, p)| {
                        p.character.id as i32 == recipient
                            && p.character.state == silkroad_game_base::SpawningState::Finished
                    }) {
                        boxes.announced(player, post.header.id);
                        client.send(post);
                    }
                }
                r
            },
            _ => failed(job.op),
        };
        if let Ok((_, client, p)) = players.get(job.player) {
            if p.character.id as i32 == job.character {
                boxes.only_new(job.player, &mut result);
                client.send(MailReply { result });
            }
        }
        false
    });
    while let Some((player, character, cmd)) = q.next() {
        q.active.push(Active {
            player,
            character,
            op: operation(&cmd),
            result: tasks.create_task(apply(
                (**pool).clone(),
                character,
                cmd,
                config.systems.block_list,
                // Without the switch no guild can rise above level 1.
                config.systems.guild_extras,
            )),
        });
    }
}

#[cfg(test)]
mod queue_tests {
    use super::*;
    use bevy::prelude::World;

    fn letter() -> Command {
        Command::Send {
            kind: 1,
            subject: String::new(),
            body: "hello".into(),
            recipients: vec!["Reader".into()],
        }
    }

    fn start(q: &mut Queue) -> Option<(Entity, i32, Command)> {
        let (player, character, cmd) = q.next()?;
        q.active.push(Active {
            player,
            character,
            op: operation(&cmd),
            result: tokio::sync::oneshot::channel().1,
        });
        Some((player, character, cmd))
    }

    #[test]
    fn players_take_turns_and_keep_their_own_order() {
        let mut world = World::new();
        let [a, b, c] = std::array::from_fn(|_| world.spawn_empty().id());
        let mut q = Queue::default();
        for id in 0..WAITING_LIMIT as u64 {
            assert!(q.accept(a, 1, 1, Command::Open { id }, Duration::ZERO));
        }
        assert!(!q.accept(a, 1, 1, Command::List, Duration::ZERO), "one player cannot queue more");
        assert!(q.accept(b, 2, 2, Command::List, Duration::ZERO));
        assert!(q.accept(c, 3, 3, Command::Check, Duration::ZERO));
        // One request each at a time, even with free capacity.
        assert_eq!(std::iter::from_fn(|| start(&mut q)).map(|job| job.0).collect::<Vec<_>>(), [a, b, c]);
        for expected in 1..WAITING_LIMIT as u64 {
            q.active.clear();
            assert!(matches!(start(&mut q), Some((who, 1, Command::Open { id })) if who == a && id == expected));
        }
        q.active.clear();
        assert!(start(&mut q).is_none());
        assert!(q.waiting.is_empty() && q.turns.is_empty());
    }

    #[test]
    fn a_client_gets_each_letter_once_per_visit() {
        let mut world = World::new();
        let [official, other] = std::array::from_fn(|_| world.spawn_empty().id());
        let mut boxes = Boxes::default();
        let listed = |boxes: &mut Boxes, player, ids: &[u64]| {
            let header = |id: &u64| Header {
                kind: 1,
                id: *id,
                flags: 0,
                sender: String::new(),
                subject: String::new(),
                sent: 0,
                expires: 0,
                items: vec![],
            };
            let rows = ids.iter().map(header).collect();
            let mut answer = Outcome::Ok { data: Data::Inbox { total: ids.len() as u16, more: 0, rows } };
            boxes.only_new(player, &mut answer);
            let Outcome::Ok { data: Data::Inbox { total, rows, .. } } = answer else { unreachable!() };
            assert_eq!(usize::from(total), ids.len(), "the client compares its box with all letters");
            rows.into_iter().map(|row| row.id).collect::<Vec<_>>()
        };
        boxes.start(official);
        boxes.announced(official, 3);
        boxes.announced(other, 3);
        assert_eq!(listed(&mut boxes, official, &[3, 2, 1]), [2, 1]);
        assert_eq!(listed(&mut boxes, official, &[4, 3, 2, 1]), [4]);
        boxes.start(official);
        assert_eq!(listed(&mut boxes, official, &[4, 3]), [4, 3]);
        assert_eq!(listed(&mut boxes, other, &[3, 2]), [3, 2]);
        assert_eq!(listed(&mut boxes, other, &[3, 2]), [3, 2]);
    }

    #[test]
    fn a_flood_of_letters_is_refused_without_blocking_reading() {
        let mut world = World::new();
        let player = world.spawn_empty().id();
        let mut q = Queue::default();
        let mut sent = 0;
        for second in 0..60 {
            for _ in 0..20 {
                sent += usize::from(q.accept(player, 1, 1, letter(), Duration::from_secs(second)));
            }
            assert!(q.accept(player, 1, 1, Command::List, Duration::from_secs(second)));
            q.waiting.clear();
            q.turns.clear();
        }
        assert_eq!(sent, 5 + 5);
    }

    /// 00EDC8DA to 00EDC973 take the end apart like this and count the time
    /// from now. Up to three days are red, and nothing is left of a past date.
    /// 00EDCDD9 reads the hour of the arrival from the same bits.
    #[test]
    fn letters_carry_dates_that_the_window_can_read() {
        let read = |date: u32| {
            let field = |shift: u32, bits: u32| date >> shift & ((1 << bits) - 1);
            chrono::NaiveDate::from_ymd_opt(2000 + field(0, 6) as i32, field(6, 4), field(10, 5))
                .and_then(|day| day.and_hms_opt(field(15, 5), field(20, 6), field(26, 6)))
        };
        // 2026-12-25 04:05:06
        let sent = read(letter_date(1_798_171_506)).expect("the arrival is a date");
        assert_eq!(sent.to_string(), "2026-12-25 04:05:06");
        let end = read(end_of(1_798_171_506, false)).expect("the end is a date");
        assert_eq!((end - sent).num_days(), 30);
        // An item that waits holds its letter back.
        let waits = read(end_of(0, true)).expect("the end is a date");
        assert!((29..=30).contains(&(waits - chrono::Utc::now().naive_utc()).num_days()));
    }

    #[test]
    fn list_text_cannot_contain_line_breaks_but_letters_can() {
        assert!(valid("Hello\r\nsee you", 512));
        assert!(!valid_line("Hello\r\nsee you", 40));
        assert!(!valid_line("Hello\u{2028}see you", 40));
        assert!(valid_line("안녕하세요 привет", 40));
        assert!(!valid("beep\u{7}", 512));
    }
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
async fn personal_mail_is_private() -> Result<(), sqlx::Error> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters(id int primary key,server_id int,charname text,deletion_end timestamp,user_id int);INSERT INTO characters VALUES(1,1,'Sender',NULL,1),(2,1,'Reader',NULL,2),(3,2,'Other',NULL,3);CREATE TEMP TABLE personal_mail(id bigserial primary key,recipient int,sender text,subject text,body text,sent timestamptz default now(),opened boolean default false,kind smallint default 1,item_ref int,quantity smallint default 1,claimed boolean default false,sender_id int);CREATE TEMP TABLE local_guild_member(character_id int,guild_id int,grade smallint DEFAULT 1);INSERT INTO local_guild_member VALUES (1,7),(2,7);CREATE TEMP TABLE local_alliance_guild(guild_id int,alliance_id int);CREATE TEMP TABLE local_guild(id int,level smallint);INSERT INTO local_guild VALUES(7,2)").execute(&mut *tx).await?;
    async fn execute(db: &mut PgConnection, actor: i32, cmd: Command) -> Result<Outcome, sqlx::Error> {
        let mut delivery = Vec::new();
        let result = self::execute(db, actor, cmd, &mut delivery, &HashSet::new()).await?;
        if matches!(
            &result,
            Outcome::Ok {
                data: Data::Sent { .. }
            }
        ) {
            let (to, post) = delivery.pop().unwrap();
            assert_eq!(to, 2);
            assert_eq!(post.header.sender, "Sender");
        } else {
            assert!(delivery.is_empty());
        }
        Ok(result)
    }
    let send = |name: &str| Command::Send {
        kind: 1,
        subject: String::new(),
        body: "hello".into(),
        recipients: vec![name.into()],
    };
    assert!(matches!(
        execute(&mut tx, 1, send("Other")).await?,
        Outcome::Fail { .. }
    ));
    assert!(matches!(
        execute(&mut tx, 1, send("reader")).await?,
        Outcome::Ok {
            data: Data::Sent { sent: 1, .. }
        }
    ));
    let Outcome::Ok {
        data: Data::Inbox { rows, .. },
    } = execute(&mut tx, 2, Command::List).await?
    else {
        panic!()
    };
    let id = rows[0].id;
    assert_eq!(rows[0].sender, "Sender");
    assert!(matches!(
        execute(&mut tx, 1, Command::Open { id }).await?,
        Outcome::Fail { .. }
    ));
    execute(&mut tx, 1, Command::Delete { ids: vec![id] }).await?;
    assert!(matches!(
        execute(&mut tx, 2, Command::Check).await?,
        Outcome::Ok {
            data: Data::Status { state: 2, .. }
        }
    ));
    assert!(
        matches!(execute(&mut tx,2,Command::Open{id}).await?,Outcome::Ok{data:Data::Message{body,..}} if body=="hello")
    );
    assert!(matches!(
        execute(&mut tx, 2, Command::Check).await?,
        Outcome::Ok {
            data: Data::Status { state: 1, .. }
        }
    ));
    execute(&mut tx, 2, Command::Delete { ids: vec![id] }).await?;
    assert!(matches!(
        execute(&mut tx, 2, Command::Check).await?,
        Outcome::Ok {
            data: Data::Status { total: 0, .. }
        }
    ));
    assert!(!guild_may_write(&mut tx, 1, GUILD_LETTER_LEVEL).await?);
    sqlx::query("UPDATE local_guild SET level=3").execute(&mut *tx).await?;
    assert!(guild_may_write(&mut tx, 1, GUILD_LETTER_LEVEL).await?);
    assert!(!guild_may_write(&mut tx, 1, ALLIANCE_LETTER_LEVEL).await?);
    assert!(!guild_may_write(&mut tx, 3, GUILD_LETTER_LEVEL).await?);
    let mut delivered = vec![];
    let request = Command::Send {
        kind: 2,
        subject: "Notice".into(),
        body: "Hello".into(),
        recipients: vec!["Reader".into(), "READER".into(), "Other".into(), "Outsider".into()],
    };
    sqlx::query("INSERT INTO characters VALUES(4,1,'Outsider',NULL,4),(5,1,'Second',NULL,1)")
        .execute(&mut *tx)
        .await?;
    let result = self::execute(&mut tx, 1, request, &mut delivered, &HashSet::new()).await?;
    assert!(matches!(result,Outcome::Ok{data:Data::Sent{sent:1,kind:2,failed}} if failed.len()==2));
    assert_eq!(delivered.len(), 1);
    assert_eq!(delivered[0].1.header.kind, GUILD);
    let mail = delivered[0].1.header.id;
    sqlx::query("UPDATE personal_mail SET item_ref=42 WHERE id=$1")
        .bind(mail as i64)
        .execute(&mut *tx)
        .await?;
    execute(&mut tx, 3, Command::Delete { ids: vec![mail] }).await?;
    assert!(matches!(
        execute(&mut tx, 2, Command::Check).await?,
        Outcome::Ok {
            data: Data::Status { total: 1, .. }
        }
    ));
    // A letter goes after 30 days, but not while its item waits and not one of a guild.
    sqlx::query("UPDATE personal_mail SET kind=1,sent=now()-interval '31 days' WHERE id=$1").bind(mail as i64).execute(&mut *tx).await?;
    sqlx::raw_sql(
        "INSERT INTO personal_mail(recipient,sender,subject,body,sent,kind) VALUES
           (2,'Old','','',now()-interval '31 days',1),(2,'New','','',now()-interval '29 days',1),
           (3,'Else','','',now()-interval '31 days',1),(2,'Guild','','',now()-interval '31 days',2)",
    )
    .execute(&mut *tx)
    .await?;
    execute(&mut tx, 2, Command::Check).await?;
    let left: Vec<String> =
        sqlx::query_scalar("SELECT sender FROM personal_mail ORDER BY id").fetch_all(&mut *tx).await?;
    assert_eq!(left, ["Sender", "New", "Else", "Guild"]);
    let listed = execute(&mut tx, 2, Command::List).await?;
    assert!(matches!(listed, Outcome::Ok { data: Data::Inbox { total: 3, more: 1, .. } }));
    // Its owner may delete it with the item.
    let deleted = execute(&mut tx, 2, Command::Delete { ids: vec![mail] }).await?;
    assert!(matches!(deleted, Outcome::Ok { data: Data::Deleted { results, .. } } if results[0].result == 1));
    sqlx::raw_sql("DELETE FROM personal_mail WHERE sender IN ('New','Else','Guild')").execute(&mut *tx).await?;
    // Two characters of one account share a limit. Others still get through.
    let mut accepted = 0;
    for _ in 0..SENDER_LIMIT {
        for sender in [1, 5] {
            let result = self::execute(&mut tx, sender, send("Reader"), &mut vec![], &HashSet::new()).await?;
            accepted += i64::from(matches!(result, Outcome::Ok { .. }));
        }
    }
    assert_eq!(accepted, SENDER_LIMIT);
    let result = self::execute(&mut tx, 4, send("Reader"), &mut vec![], &HashSet::new()).await?;
    assert!(matches!(result, Outcome::Ok { .. }));
    // The limit belongs to the account, whoever has the name now.
    sqlx::raw_sql(
        "DELETE FROM personal_mail WHERE sender_id=4; UPDATE characters SET charname='Renamed' WHERE id=1;
         UPDATE characters SET charname='Sender' WHERE id=4",
    )
    .execute(&mut *tx)
    .await?;
    let result = self::execute(&mut tx, 1, send("Reader"), &mut vec![], &HashSet::new()).await?;
    assert!(matches!(result, Outcome::Fail { .. }));
    let result = self::execute(&mut tx, 4, send("Reader"), &mut vec![], &HashSet::new()).await?;
    assert!(matches!(result, Outcome::Ok { .. }));
    // Someone who blocks the sender looks like someone who does not exist.
    sqlx::query("DELETE FROM personal_mail").execute(&mut *tx).await?;
    let mut delivered = vec![];
    let refusing = HashSet::from(["reader".to_string()]);
    let result = self::execute(&mut tx, 1, send("Reader"), &mut delivered, &refusing).await?;
    assert!(matches!(result, Outcome::Fail { error: 0xdc12, .. }) && delivered.is_empty());
    // A letter to the allies reaches their masters and nobody else.
    sqlx::raw_sql(
        "DELETE FROM personal_mail; DELETE FROM local_guild_member;
         INSERT INTO characters VALUES(10,1,'Own',NULL,10),(11,1,'Ally',NULL,11),(12,1,'Member',NULL,12),
           (13,1,'Foreign',NULL,13),(14,1,'Third',NULL,14);
         INSERT INTO local_guild VALUES(8,4),(9,4),(10,4);
         INSERT INTO local_guild_member VALUES(1,7,1),(10,7,3),(11,8,3),(12,8,2),(13,9,3),(14,10,3);
         INSERT INTO local_alliance_guild VALUES(7,1),(8,1),(10,1),(9,2)",
    )
    .execute(&mut *tx)
    .await?;
    let to_allies = |names: &[&str]| Command::Send {
        kind: ALLIANCE,
        subject: "Alliance".into(),
        body: "Hello".into(),
        recipients: names.iter().map(|&name| name.into()).collect(),
    };
    let names = ["Own", "Ally", "ALLY", "Member", "Foreign", "Outsider", "Third"];
    let mut delivered = vec![];
    let result = self::execute(&mut tx, 1, to_allies(&names), &mut delivered, &HashSet::new()).await?;
    let Outcome::Ok { data: Data::Sent { kind: ALLIANCE, sent: 2, failed } } = result else { panic!("{result:?}") };
    let refused: Vec<_> = failed.iter().map(|failure| failure.name.as_str()).collect();
    assert_eq!(refused, ["Member", "Foreign", "Outsider"]);
    assert_eq!(delivered.iter().map(|(to, _)| *to).collect::<Vec<_>>(), [11, 14]);
    assert!(delivered.iter().all(|(_, post)| post.header.kind == ALLIANCE));
    // Offline masters find it later. The own master alone is nobody to write to.
    let Outcome::Ok { data: Data::Inbox { rows, .. } } =
        self::execute(&mut tx, 11, Command::List, &mut vec![], &HashSet::new()).await?
    else {
        panic!()
    };
    assert_eq!((rows.len(), rows[0].kind), (1, ALLIANCE));
    for (actor, name) in [(1, "Own"), (4, "Ally"), (13, "Ally")] {
        let result = self::execute(&mut tx, actor, to_allies(&[name]), &mut vec![], &HashSet::new()).await?;
        assert!(matches!(result, Outcome::Fail { .. }), "{actor} to {name}");
    }
    tx.rollback().await
}
