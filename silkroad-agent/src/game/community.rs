//! Independent of title caps, client type and Discord availability.
use crate::comp::{
    gold::{GoldPouch, Tallied},
    monster::Monster,
    player::Player,
    GameEntity,
};
use crate::event::EntityDeath;
use crate::ext::DbPool;
use crate::server_plugin::ServerId;
use crate::tasks::TaskCreator;
use bevy::prelude::*;
use std::collections::BTreeMap;

#[derive(Component, Default)]
pub(crate) struct Cursor(Tallied);

#[derive(Resource, Default)]
pub(crate) struct Broadcasts(Vec<(Option<String>, String)>);

impl Broadcasts {
    #[cfg(test)]
    pub(crate) fn queued(&self) -> &[(Option<String>, String)] {
        &self.0
    }

    pub(crate) fn global(&mut self, name: &str, body: &str) {
        self.0.push((Some(name.to_owned()), body.to_owned()));
    }
    pub(crate) fn notice(&mut self, body: &str) {
        let lower = body.to_ascii_lowercase();
        if lower.contains("restart") || lower.contains("shutting down") || lower.contains("shutdown") {
            self.0.push((None, body.to_owned()));
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Broadcasts>()
        .add_systems(Update, count.after(super::damage::handle_damage))
        .add_systems(Last, send);
}

fn count(
    mut deaths: MessageReader<EntityDeath>,
    monsters: Query<&GameEntity, With<Monster>>,
    players: Query<(&Player, &GameEntity), Without<super::recovery::Recovery>>,
    mut wallets: Query<(&Player, &GoldPouch, &mut Cursor), Changed<GoldPouch>>,
    db: Res<DbPool>,
    tasks: Res<TaskCreator>,
) {
    let mut totals = BTreeMap::<i32, (i64, u64, u64)>::new();
    for death in deaths.read() {
        let Some(killer) = death.killer else { continue };
        let Ok((player, entity)) = players.get(killer.0) else {
            continue;
        };
        if *entity == killer.1 && monsters.get(death.died.0).ok() == Some(&death.died.1) {
            totals.entry(player.character.id as i32).or_default().0 += 1;
        }
    }
    for (player, pouch, mut cursor) in &mut wallets {
        let (earned, spent) = pouch.changes(&mut cursor.0);
        if earned != 0 || spent != 0 {
            let row = totals.entry(player.character.id as i32).or_default();
            row.1 = earned;
            row.2 = spent;
        }
    }
    if totals.is_empty() {
        return;
    }
    let pool = (**db).clone();
    tasks.spawn(async move {
        let mut rows = sqlx::QueryBuilder::<sqlx::Postgres>::new(
            "INSERT INTO character_activity AS a(character_id,kills,earned,spent) ",
        );
        rows.push_values(totals, |mut b, (id, (kills, earned, spent))| {
            b.push_bind(id)
                .push_bind(kills)
                .push_bind(earned.to_string())
                .push_unseparated("::numeric")
                .push_bind(spent.to_string())
                .push_unseparated("::numeric");
        });
        rows.push(
            " ON CONFLICT(character_id) DO UPDATE SET kills=a.kills+excluded.kills,
                    earned=a.earned+excluded.earned,spent=a.spent+excluded.spent",
        );
        if rows.build().execute(&pool).await.is_err() {
            warn!("Community counter write failed")
        }
    });
}

fn send(mut events: ResMut<Broadcasts>, server: Res<ServerId>, db: Res<DbPool>, tasks: Res<TaskCreator>) {
    if events.0.is_empty() {
        return;
    }
    let lines = std::mem::take(&mut events.0);
    let pool = (**db).clone();
    let shard = i32::from(server.0);
    tasks.spawn(async move {
        for (name, body) in lines {
            if sqlx::query(
                "INSERT INTO community_outbox(server_id,speaker,body)
                SELECT server_id,$2,$3 FROM community_relay WHERE server_id=$1 AND active_until>now()",
            )
            .bind(shard)
            .bind(name)
            .bind(body)
            .execute(&pool)
            .await
            .is_err()
            {
                warn!("Community broadcast unavailable");
            }
        }
    });
}

#[test]
fn only_restart_notices_are_relayed_as_status() {
    let mut events = Broadcasts::default();
    events.notice("Caravan departs in 10 minutes.");
    events.notice("Scheduled server restart in 1 minute.");
    events.global("Player", "restart");
    assert_eq!(events.0.len(), 2);
    assert!(events.0[0].0.is_none());
    assert_eq!(events.0[1].0.as_deref(), Some("Player"));
}
