//! A click on the building in front of the Pharaoh's Tomb. Its B045 shows the entries that are
//! left today for each depth, so the answer waits for the database.
use super::{entries, tomb};
use crate::comp::exp::Leveled;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::config::GameConfig;
use crate::ext::{DbPool, Navmesh};
use crate::game::chest::AccountChest;
use crate::game::quest::QuestSession;
use crate::game::recovery::ReturnGate;
use crate::game::target::{gate_menu, OpenShop, ShopTransition, Target, MAX_TARGET_DISTANCE};
use crate::game::withdrawal::ClientWindows;
use crate::tasks::TaskCreator;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::world::{TargetEntityError, TargetEntityResponse, TargetEntityResult};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// The client sends no other click before the answer, so a slow database must not hold it for long.
const LONGEST_WAIT: Duration = Duration::from_secs(3);

/// For gates 165, 166 and 167 in this order.
type Left = [u8; tomb::DEPTHS.len()];

pub(crate) struct Click {
    pub(crate) unique_id: u32,
    gate: Entity,
    asked_at: Duration,
    left: Receiver<Result<Left, sqlx::Error>>,
}

/// One click for each player. Every 7045 gets one B045, so whoever takes a click out answers it.
#[derive(Resource, Default)]
pub(crate) struct Clicks(HashMap<Entity, Click>);

#[derive(SystemParam)]
pub(crate) struct TombClicks<'w> {
    clicks: Option<ResMut<'w, Clicks>>,
    tasks: Option<Res<'w, TaskCreator>>,
    pool: Option<Res<'w, DbPool>>,
}

impl TombClicks<'_> {
    pub(crate) fn take(&mut self, player: Entity) -> Option<Click> {
        self.clicks.as_mut()?.0.remove(&player)
    }

    pub(crate) fn waits_for(&self, player: Entity) -> Option<u32> {
        Some(self.clicks.as_ref()?.0.get(&player)?.unique_id)
    }

    /// `earlier` is the click before this one. For the same building its question goes on.
    /// False if nobody can answer.
    pub(crate) fn wait(
        &mut self, player: Entity, character: u32, (unique_id, gate): (u32, Entity), earlier: Option<Click>, now: Duration,
    ) -> bool {
        let (Some(clicks), Some(tasks), Some(pool)) = (&mut self.clicks, &self.tasks, &self.pool) else {
            return false;
        };
        let click = earlier.filter(|click| click.gate == gate).unwrap_or_else(|| {
            let pool = (***pool).clone();
            let gates = tomb::DEPTHS.each_ref().map(|depth| depth.gate);
            let left = tasks.create_task(async move { entries::left_at(&pool, character, gates).await });
            Click { unique_id, gate, asked_at: now, left }
        });
        clicks.0.insert(player, click);
        true
    }
}

pub(crate) fn refuse(client: &Client) {
    client.send(TargetEntityResponse::new(TargetEntityResult::failure(TargetEntityError::InvalidTarget)));
}

/// Sends the B045 of the clicks whose entries were read.
pub(crate) fn answer_clicks(
    mut clicks: ResMut<Clicks>,
    mut players: Query<(
        &Client, &Position, &Player, &Leveled, Option<&mut AccountChest>, Option<&mut QuestSession>,
    )>,
    gates: Query<(&Position, &ReturnGate)>,
    navmesh: Res<Navmesh>,
    settings: Res<GameConfig>,
    time: Res<Time<Real>>,
    mut cmd: Commands,
) {
    clicks.0.retain(|&player, click| {
        let Ok((client, here, state, level, chest, quests)) = players.get_mut(player) else {
            return false;
        };
        let left = match click.left.try_recv() {
            Err(TryRecvError::Empty) if time.elapsed().saturating_sub(click.asked_at) < LONGEST_WAIT => return true,
            Ok(Ok(left)) => left,
            failed => {
                tracing::warn!(?failed, "Could not read the entries of the Pharaoh's Tomb");
                refuse(client);
                return false;
            },
        };
        let gate = gates.get(click.gate).ok().filter(|(place, _)| {
            state.character.state == SpawningState::Finished && place.gap_to(here) < MAX_TARGET_DISTANCE
        });
        let Some((_, gate)) = gate else {
            refuse(client);
            return false;
        };
        let menu = gate_menu(gate, level.current_level(), &navmesh, &settings);
        // Entries from tickets are the second number. There are none.
        let reply = TargetEntityResult::success_teleport_gate(click.unique_id, menu, gate.has_tax.then_some(0))
            .with_tomb_entries(left.map(|free| (free, 0)).to_vec());
        client.send(TargetEntityResponse::new(reply));
        // Nothing that opened since the click stays behind the new menu.
        if let Some(mut chest) = chest {
            chest.set_open_npc(None);
        }
        if let Some(mut quests) = quests {
            quests.end_conversation();
        }
        ClientWindows::dialogue_shown(&mut cmd, player);
        cmd.entity(player).try_remove::<(OpenShop, ShopTransition)>().try_insert(Target::new(click.gate));
        false
    });
}

#[cfg(test)]
impl Clicks {
    /// Puts this receiver in place of the database.
    pub(super) fn answer_for_test(&mut self, player: Entity, left: Receiver<Result<Left, sqlx::Error>>) {
        self.0.get_mut(&player).unwrap().left = left;
    }

    pub(super) fn waiting(&self) -> usize {
        self.0.len()
    }
}
