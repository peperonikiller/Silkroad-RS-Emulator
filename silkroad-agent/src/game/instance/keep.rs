//! Ends copies and sends home whoever may not be in one.
use super::data::on_the_map;
use super::door::Door;
use super::MapCopy;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::game::party::Parties;
use bevy::prelude::*;
use silkroad_protocol::world::GameNotification;
use std::collections::HashMap;
use std::time::Duration;

/// Local choice. Long enough for a slow loading screen.
const EMPTY_TIME: Duration = Duration::from_secs(5 * 60);
/// How long to look for late things and old calls after the last copy closed.
const SWEEP_TIME: Duration = Duration::from_secs(60);
/// GAMEWORLD_DISAPPEARANCE_TIME of these worlds in the game data.
const WARNINGS: [u8; 4] = [30, 20, 10, 5];

impl MapCopy {
    fn warning(&mut self, now: Duration) -> Option<u8> {
        let left = self.closes_at.saturating_sub(now);
        // The shortest one that is due, so that nobody reads four at once.
        let due = WARNINGS.into_iter().rfind(|&minutes| left <= Duration::from_secs(u64::from(minutes) * 60))?;
        (u64::from(due) < self.warned).then(|| {
            self.warned = due.into();
            due
        })
    }

    /// Whoever left the party leaves its copy too. When the party is gone, the
    /// players inside may finish.
    fn stranger(&self, player: Entity, parties: &Parties) -> bool {
        self.party.and_then(|party| parties.roster(party)).is_some_and(|(members, _)| !members.contains(&player))
    }
}

pub(super) fn keep(
    mut door: Door,
    things: Query<(Entity, &Position), Without<Player>>,
    online: Query<(), With<Player>>,
    mut commands: Commands,
) {
    let now = door.now();
    let mut inside: HashMap<u32, Vec<(Entity, bool, bool)>> = HashMap::new();
    for row in &door.players {
        let number = row.position.copy_number();
        if number != 0 {
            inside.entry(number).or_default().push((row.entity, row.recovering, on_the_map(row.position)));
        }
    }
    if !door.instances.copies.is_empty() {
        door.instances.sweep_until = now + SWEEP_TIME;
    } else if inside.is_empty() && now >= door.instances.sweep_until {
        return;
    }
    let mut messages = Vec::new();
    door.instances.copies.retain(|number, copy| {
        if inside.contains_key(number) {
            copy.empty_since = None;
        }
        let empty_since = if inside.contains_key(number) { now } else { *copy.empty_since.get_or_insert(now) };
        if let Some(minutes) = copy.warning(now) {
            messages.push((*number, minutes));
        }
        now < copy.closes_at && now < empty_since + EMPTY_TIME
    });
    for (number, minutes) in messages {
        for (player, ..) in inside.get(&number).into_iter().flatten() {
            if let Ok(row) = door.players.get(*player) {
                row.client.send(GameNotification::DungeonCloses { minutes });
            }
        }
    }
    for (number, players) in inside {
        for (player, recovering, on_the_map) in players {
            // A player on a loading screen is looked at again when it is over.
            if recovering {
                continue;
            }
            match door.instances.copies.get(&number) {
                Some(copy) if !copy.stranger(player, &door.parties) => {
                    if !on_the_map {
                        door.send_to_entrance(player);
                    }
                },
                _ => door.send_home(player, |_| {}),
            }
        }
    }
    let instances = &mut *door.instances;
    // Also what was still on its way when the copy ended.
    for (thing, place) in &things {
        if place.copy_number() != 0 && !instances.copies.contains_key(&place.copy_number()) {
            commands.entity(thing).try_despawn();
        }
    }
    instances.calls.retain(|call| now < call.expires_at);
    instances.called_at.retain(|&player, _| online.contains(player));
}
