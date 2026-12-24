//! Native login snapshot only. Matching and graduation use separate messages.
use super::academy::Directory;
use crate::comp::{exp::Leveled, net::Client, player::Player};
use bevy::prelude::*;
use silkroad_protocol::{
    academy::{APPRENTICE, ASSISTANT, GUARDIAN},
    academy_roster::{AcademyMember, AcademyRoster},
};
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

#[derive(Component)]
pub(crate) struct InitialRoster(pub Receiver<Result<Option<AcademyRoster>, sqlx::Error>>);

pub(crate) async fn load(pool: sqlx::PgPool, actor: i32) -> Result<Option<AcademyRoster>, sqlx::Error> {
    // One snapshot, scoped by the signed-in character, never a client-provided academy ID.
    let rows = sqlx::query_as::<_, (i32, i32, i32, String, i16, i16, i16)>(
        "SELECT a.id, c.id, c.character_type, c.charname, m.role, m.entry_level, c.level
         FROM characters me JOIN academy_member own ON own.character_id=me.id
         JOIN academy a ON a.id=own.academy_id
         JOIN academy_member m ON m.academy_id=a.id
         JOIN characters c ON c.id=m.character_id AND c.server_id=me.server_id
         WHERE me.id=$1 AND me.deletion_end IS NULL AND c.deletion_end IS NULL
           AND (m.role=3)=(m.character_id=a.guardian)
         ORDER BY m.role DESC, c.id LIMIT 9",
    )
    .bind(actor)
    .fetch_all(&pool)
    .await?;
    let mut packet = AcademyRoster::default();
    let mut counts = [0; 3];
    for (academy, id, model, name, role, entry, level) in rows {
        // 1.696 7144B0 assigns rank titles using role and current level.
        let rank = match role {
            r if r == i16::from(GUARDIAN) => 0,
            r if r == i16::from(ASSISTANT) => 1,
            r if r == i16::from(APPRENTICE) => 2,
            _ => return Ok(None),
        };
        counts[rank as usize] += 1;
        packet.academy_id = academy as u32;
        packet.members.push(AcademyMember {
            academy_id: academy as u32,
            character_id: id as u32,
            model: model as u32,
            name,
            rank,
            entry_level: entry as u8,
            level: level as u8,
            offline: true,
            ..Default::default()
        });
    }
    if counts[0] != 1
        || counts[1] > 2
        || counts[2] > 5
        || !packet.members.iter().any(|m| m.character_id == actor as u32)
    {
        return Ok(None);
    }
    Ok(Some(packet))
}

pub(super) fn deliver(
    mut commands: Commands,
    mut directory: ResMut<Directory>,
    mut known: ResMut<super::academy::Known>,
    mut pending: Query<(Entity, &Client, &Player, &mut InitialRoster)>,
    online: Query<(&Player, &Leveled)>,
) {
    for (entity, client, player, mut rx) in &mut pending {
        let result = rx.0.try_recv();
        if matches!(result, Err(TryRecvError::Empty)) {
            continue;
        }
        commands.entity(entity).try_remove::<InitialRoster>();
        let mut packet = match result {
            Ok(Ok(Some(packet))) => packet,
            Ok(Err(e)) => {
                tracing::warn!(error=%e,"Academy login roster unavailable");
                continue;
            },
            _ => continue,
        };
        if player.character.state != silkroad_game_base::SpawningState::Finished
            || !packet
                .members
                .iter()
                .any(|m| m.character_id == player.character.id as u32)
        {
            continue;
        }
        for member in &mut packet.members {
            if let Some((_, level)) = online.iter().find(|(p, _)| {
                p.character.id as u32 == member.character_id
                    && p.character.state == silkroad_game_base::SpawningState::Finished
            }) {
                member.offline = false;
                member.level = level.current_level();
            }
        }
        if packet.members.iter().any(|m| m.rank == 0 && m.character_id == player.character.id as u32) {
            commands.entity(entity).insert(super::honor::Guardian(packet.academy_id));
        }
        known.rosters.insert(entity, packet.members.iter().map(|m|m.character_id).collect());
        directory.0.insert(entity, packet.academy_id);
        tracing::info!(members = packet.members.len(), "Sending native Academy login roster");
        client.send(packet);
    }
}
