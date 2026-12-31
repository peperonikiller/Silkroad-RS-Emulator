//! Hunting GP is earned, never withdrawn from a player's SP balance.
use super::{store, Change, Directory, Player, Queue, Saves, Settled};
use crate::game::exp::HuntingSp;
use bevy::prelude::*;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

pub(super) fn credit(
    mut gains: ResMut<HuntingSp>,
    players: Query<&Player>,
    directory: Res<Directory>,
    mut saves: Saves,
    mut queue: ResMut<Queue>,
    mut pending: Local<Vec<(u32, Receiver<Settled>)>>,
) {
    pending.retain_mut(|(guild, result)| {
        match result.try_recv() {
            Err(TryRecvError::Empty) => return true,
            Ok(Settled::Saved(saved)) => queue.sync(saved.guilds),
            Ok(Settled::Refused(_)) => (), // Left the guild or reached the cap.
            Ok(Settled::Unknown) | Err(TryRecvError::Closed) => {
                // Never retry a delta after a lost commit acknowledgement.
                tracing::warn!(guild = *guild, "Guild hunting award unconfirmed");
                queue.sync(vec![*guild as i32]);
            }
        }
        false
    });
    for (entity, points) in gains.0.drain() {
        let Some(&(guild, _)) = directory.0.get(&entity) else { continue };
        let Ok(player) = players.get(entity) else { continue };
        let amount = points.min(super::rules::MAX_POINTS as u32) as i32;
        let run = store::run((**saves.pool).clone(), player.character.id as i32, guild as i32, Change::Hunt(amount));
        pending.push((guild, saves.progression.enqueue(&saves.tasks, player.user.id, run)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::exp::{Experienced, Leveled, SP};
    use crate::comp::{EntityReference, GameEntity};
    use crate::config::GameConfig;
    use crate::game::exp::{receive_experience, LevelUpEvent, ReceiveExperienceEvent};

    #[test]
    fn cap_level_hunters_keep_personal_sp_and_only_kills_credit_whole_points() {
        let mut app = App::new();
        let mut cfg = GameConfig { max_level: 110, ..default() };
        cfg.systems.guild_extras = true;
        app.insert_resource(cfg)
            .init_resource::<HuntingSp>()
            .add_message::<ReceiveExperienceEvent>()
            .add_message::<LevelUpEvent>()
            .add_systems(Update, receive_experience);
        let mut player = |id| {
            let entity = app.world_mut().spawn((Leveled::new(110, 110), Experienced::new(0, 399), SP::new(2))).id();
            EntityReference(entity, GameEntity { unique_id: id, ref_id: 1 })
        };
        let a = player(1);
        let b = player(2);
        let monster = EntityReference(app.world_mut().spawn_empty().id(), GameEntity { unique_id: 3, ref_id: 2 });
        for (target, source, sp) in [(a, Some(monster), 1), (b, Some(monster), 401), (a, Some(monster), 1199), (a, None, 800)] {
            app.world_mut().write_message(ReceiveExperienceEvent { source, target, exp: 0, sp });
        }
        app.update();
        assert_eq!(app.world().get::<SP>(a.0).unwrap().current(), 7);
        assert_eq!(app.world().get::<Experienced>(a.0).unwrap().sp_experience(), 399);
        let ledger = &app.world().resource::<HuntingSp>().0;
        assert_eq!((ledger[&a.0], ledger[&b.0]), (3, 2));
        app.world_mut().resource_mut::<HuntingSp>().0.clear();
        app.update();
        assert!(app.world().resource::<HuntingSp>().0.is_empty());
    }
}
