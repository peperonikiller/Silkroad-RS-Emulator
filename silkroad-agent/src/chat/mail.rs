use crate::{
    comp::{net::Client, player::Player},
    ext::DbPool,
    input::PlayerInputEvent,
    tasks::TaskCreator,
};
use bevy::prelude::{Entity, Local, MessageReader, Query, Res};
use silkroad_protocol::mail::*;
use sqlx::{PgConnection, PgPool};
use std::collections::VecDeque;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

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
type Delivery = Vec<(i32, NewPost)>;
type Response = Result<(Outcome, Delivery), sqlx::Error>;
async fn execute(
    db: &mut PgConnection,
    actor: i32,
    cmd: Command,
    delivery: &mut Delivery,
) -> Result<Outcome, sqlx::Error> {
    let op = operation(&cmd);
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
            let messages=sqlx::query_as::<_,(i64,bool,String,String,i64,i16,Option<i32>,bool)>("SELECT id,opened,sender,subject,extract(epoch from sent)::bigint,kind,item_ref,claimed FROM personal_mail WHERE recipient=$1 ORDER BY id DESC LIMIT 30").bind(actor).fetch_all(db).await?;
            Data::Inbox {
                total: messages.len() as u16,
                more: 0,
                rows: messages
                    .into_iter()
                    .map(|(id, opened, sender, subject, sent, kind, item, claimed)| Header {
                        kind: kind as u8,
                        id: id as u64,
                        flags: opened as u8 | ((claimed as u8) << 1),
                        sender,
                        subject,
                        sent: sent as u32,
                        expires: 0,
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
            if !matches!(kind, 1 | 2)
                || recipients.is_empty()
                || recipients.len() > 50
                || kind == 1 && recipients.len() != 1
                || (!subject.is_empty() && !valid(&subject, 40))
                || !valid(&body, 512)
                || body.starts_with("$&^#")
                || recipients.iter().any(|n| !valid(n, 16))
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
                let target = sqlx::query_as::<_, (i32, String)>(
                    "SELECT r.id,s.charname FROM characters s JOIN characters r ON r.server_id=s.server_id
                  WHERE s.id=$1 AND lower(r.charname)=lower($2) AND r.deletion_end IS NULL
                  AND ($3 OR EXISTS (SELECT 1 FROM local_guild_member gm JOIN local_guild_member dest USING(guild_id)
                      WHERE gm.character_id=s.id AND dest.character_id=r.id)) FOR UPDATE OF r",
                )
                .bind(actor)
                .bind(&name)
                .bind(kind == 1)
                .fetch_optional(&mut *db)
                .await?;
                let Some((recipient, sender)) = target else {
                    failed_names.push(Rejected { name, error: 0xdc12 });
                    continue;
                };
                let Some((id, sent)) = sqlx::query_as::<_, (i64, i64)>(
                    "INSERT INTO personal_mail(recipient,sender,subject,body,kind)
                   SELECT $1,$2,$3,$4,$5 WHERE (SELECT count(*) FROM personal_mail WHERE recipient=$1)<30
                   RETURNING id,extract(epoch from sent)::bigint",
                )
                .bind(recipient)
                .bind(&sender)
                .bind(&subject)
                .bind(&body)
                .bind(kind as i16)
                .fetch_optional(&mut *db)
                .await?
                else {
                    failed_names.push(Rejected { name, error: 0xdc13 });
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
                            sent: sent as u32,
                            expires: 0,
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
            if ids.is_empty() || ids.len() > 30 {
                return Ok(failed(op));
            }
            let mut results = vec![];
            for id in ids {
                let n = sqlx::query(
                    "DELETE FROM personal_mail WHERE id=$1 AND recipient=$2 AND (item_ref IS NULL OR claimed)",
                )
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
async fn apply(pool: PgPool, actor: i32, cmd: Command) -> Response {
    let mut tx = pool.begin().await?;
    let mut delivery = Vec::new();
    let out = execute(&mut tx, actor, cmd, &mut delivery).await?;
    tx.commit().await?;
    Ok((out, delivery))
}
#[derive(Default)]
pub(super) struct Queue {
    jobs: VecDeque<(Entity, i32, Command)>,
    pending: Option<(Entity, i32, u8, Receiver<Response>)>,
}
pub(super) fn handle(
    mut q: Local<Queue>,
    mut requests: MessageReader<PlayerInputEvent<MailRequest>>,
    players: Query<(&Client, &Player)>,
    tasks: Res<TaskCreator>,
    pool: Res<DbPool>,
) {
    for e in requests.read() {
        if let Ok((client, p)) = players.get(e.player) {
            if q.jobs.len() >= 128 || q.jobs.iter().filter(|j| j.0 == e.player).count() >= 8 {
                client.send(MailReply {
                    result: failed(operation(&e.input.command)),
                });
                continue;
            }
            q.jobs
                .push_back((e.player, p.character.id as i32, e.input.command.clone()));
        }
    }
    if let Some((entity, id, op, rx)) = &mut q.pending {
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok((r, delivery))) => {
                for (recipient, post) in delivery {
                    if let Some((client, _)) = players.iter().find(|(_, p)| {
                        p.character.id as i32 == recipient
                            && p.character.state == silkroad_game_base::SpawningState::Finished
                    }) {
                        client.send(post);
                    }
                }
                r
            },
            _ => failed(*op),
        };
        if let Ok((client, p)) = players.get(*entity) {
            if p.character.id as i32 == *id {
                client.send(MailReply { result });
            }
        }
        q.pending = None;
    }
    if let Some((e, id, cmd)) = q.jobs.pop_front() {
        q.pending = Some((
            e,
            id,
            operation(&cmd),
            tasks.create_task(apply((**pool).clone(), id, cmd)),
        ))
    }
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
async fn personal_mail_is_private() -> Result<(), sqlx::Error> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql("CREATE TEMP TABLE characters(id int primary key,server_id int,charname text,deletion_end timestamp);INSERT INTO characters VALUES(1,1,'Sender',NULL),(2,1,'Reader',NULL),(3,2,'Other',NULL);CREATE TEMP TABLE personal_mail(id bigserial primary key,recipient int,sender text,subject text,body text,sent timestamptz default now(),opened boolean default false,kind smallint default 1,item_ref int,quantity smallint default 1,claimed boolean default false);CREATE TEMP TABLE local_guild_member(character_id int,guild_id int);INSERT INTO local_guild_member VALUES (1,7),(2,7)").execute(&mut *tx).await?;
    async fn execute(db: &mut PgConnection, actor: i32, cmd: Command) -> Result<Outcome, sqlx::Error> {
        let mut delivery = Vec::new();
        let result = self::execute(db, actor, cmd, &mut delivery).await?;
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
    let mut delivered = vec![];
    let request = Command::Send {
        kind: 2,
        subject: "Notice".into(),
        body: "Hello".into(),
        recipients: vec!["Reader".into(), "READER".into(), "Other".into(), "Outsider".into()],
    };
    sqlx::query("INSERT INTO characters VALUES(4,1,'Outsider',NULL)")
        .execute(&mut *tx)
        .await?;
    let result = self::execute(&mut tx, 1, request, &mut delivered).await?;
    assert!(matches!(result,Outcome::Ok{data:Data::Sent{sent:1,kind:2,failed}} if failed.len()==2));
    assert_eq!(delivered.len(), 1);
    let mail = delivered[0].1.header.id;
    sqlx::query("UPDATE personal_mail SET item_ref=42 WHERE id=$1")
        .bind(mail as i64)
        .execute(&mut *tx)
        .await?;
    execute(&mut tx, 2, Command::Delete { ids: vec![mail] }).await?;
    assert!(matches!(
        execute(&mut tx, 2, Command::Check).await?,
        Outcome::Ok {
            data: Data::Status { total: 1, .. }
        }
    ));
    tx.rollback().await
}
