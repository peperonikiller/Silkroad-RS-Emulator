//! Staff-only audit trail. Never save chat, raw arguments, reply text or packet payloads.
use crate::{comp::player::Player, ext::DbPool, server_plugin::ServerId, tasks::TaskCreator};
use bevy::{ecs::system::SystemParam, prelude::*};

#[derive(Message, Clone)]
pub(super) struct Entry {
    actor: i32,
    operator: String,
    kind: String,
    subject: String,
    review: bool,
    at: chrono::DateTime<chrono::Utc>,
}

#[derive(SystemParam)]
pub(crate) struct Journal<'w, 's> {
    players: Query<'w, 's, &'static Player>,
    records: MessageWriter<'w, Entry>,
}

impl Journal<'_, '_> {
    pub(crate) fn record(
        &mut self,
        actor: Entity,
        action: &'static str,
        result: &'static str,
        subject: &str,
        review: bool,
    ) {
        let Ok(player) = self.players.get(actor) else { return };
        if !player.user.permissions.can_open_console() {
            return;
        }
        let character = &player.character.name;
        let target = if subject.is_empty() {
            character.as_str()
        } else {
            subject
        };
        self.records.write(Entry {
            actor: player.user.id,
            operator: format!("{} · {}", player.user.username, character),
            kind: format!("GM · {action} · {result}"),
            subject: target.chars().filter(|c| !c.is_control()).take(128).collect(),
            review,
            at: chrono::Utc::now(),
        });
    }
}

async fn store(db: &sqlx::PgPool, shard: i32, entries: &[Entry]) -> Result<(), sqlx::Error> {
    let mut insert = sqlx::QueryBuilder::new(
        "INSERT INTO road_admin_action(logged,shard,actor,operator_name,kind,subject,gm_review) ",
    );
    insert.push_values(entries, |mut row, v| {
        row.push_bind(v.at)
            .push_bind(shard)
            .push_bind(v.actor)
            .push_bind(&v.operator)
            .push_bind(&v.kind)
            .push_bind(&v.subject)
            .push_bind(v.review);
    });
    insert.build().execute(db).await?;
    Ok(())
}

pub(super) fn persist(
    mut records: MessageReader<Entry>,
    db: Res<DbPool>,
    tasks: Res<TaskCreator>,
    server: Res<ServerId>,
) {
    if records.is_empty() {
        return;
    }
    let entries: Vec<_> = records.read().cloned().collect();
    let db = sqlx::PgPool::clone(&db);
    let shard = i32::from(server.0);
    tasks.spawn(async move {
        for batch in entries.chunks(500) {
            if let Err(error) = store(&db, shard, batch).await {
                tracing::error!(code = ?error.as_database_error().and_then(|e| e.code()), count = batch.len(),
                    "Could not save GM history. Check portal history.sql provisioning");
            }
        }
    });
}

/// For tests of commands outside this module.
#[cfg(test)]
pub(crate) fn test_journal(app: &mut App) {
    app.add_message::<Entry>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_only_staff_and_keeps_command_details_bounded() {
        let mut app = App::new();
        let mut gm = Player::for_test("[GM]Audit");
        gm.user.username = "operator".into();
        gm.user.permissions = gm.user.permissions.for_character(true, "[GM]Audit");
        let staff = app.world_mut().spawn(gm).id();
        let user = app.world_mut().spawn(Player::for_test("[GM]Fake")).id();
        app.add_message::<Entry>()
            .add_systems(Update, move |mut history: Journal| {
                for e in [staff, user] {
                    history.record(
                        e,
                        "Make item",
                        "Queued",
                        &format!("100 × test\n{}", "z".repeat(200)),
                        true,
                    );
                    history.record(e, "Invisible", "Off", "", false);
                }
            });
        app.update();
        let list: Vec<_> = app.world_mut().resource_mut::<Messages<Entry>>().drain().collect();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].operator, "operator · [GM]Audit");
        assert_eq!(list[0].kind, "GM · Make item · Queued");
        assert!(list[0].review && !list[0].subject.contains('\n'));
        assert_eq!(list[0].subject.chars().count(), 128);
        assert_eq!(list[1].subject, "[GM]Audit");
        assert!(!list[1].review);
    }

    #[tokio::test]
    #[ignore = "requires DATABASE_URL and a temporary table"]
    async fn writes_only_to_the_selected_shard() -> Result<(), sqlx::Error> {
        let db = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await?;
        sqlx::raw_sql("SET search_path TO pg_temp; CREATE TEMP TABLE road_admin_action (
            logged timestamptz, shard integer, actor integer, operator_name text, kind text, subject text, gm_review boolean
        )").execute(&db).await?;
        let row = Entry {
            actor: 7,
            operator: "staff · GM".into(),
            kind: "GM · Make item · Queued".into(),
            subject: "100 × Mage's item".into(),
            review: true,
            at: chrono::Utc::now(),
        };
        store(&db, 2, &[row.clone(), row.clone()]).await?;
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM road_admin_action WHERE shard=2 AND actor=7 AND gm_review AND subject=$1",
        )
        .bind(row.subject)
        .fetch_one(&db)
        .await?;
        assert_eq!(count, 2);
        Ok(())
    }
}
