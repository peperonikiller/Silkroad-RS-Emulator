//! The fight on a battlefield (7588) and its waves.
use super::door::Door;
use super::{MapCopy, Instances, Stage};
use crate::comp::monster::Monster;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::event::SpawnMonster;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::dungeon::{codes, BattlefieldReply, BattlefieldRequest};
use std::collections::HashSet;
use std::time::Duration;

/// Monsters appear a little after they are ordered. Until then no wave is won.
const APPEARING: Duration = Duration::from_secs(3);
/// GAMEWORLD_PLAY_END_TIME of these worlds in the game data.
const TIME_TO_LEAVE: Duration = Duration::from_secs(5 * 60);

/// The leader begins. If they are not in this copy, anyone inside may, because
/// a leader who left cannot come back and the entries would be lost.
fn may_begin(door: &Door, player: Entity, number: u32, copy: &MapCopy) -> bool {
    let leader = copy.party.and_then(|party| door.parties.roster(party)).and_then(|(members, _)| members.first());
    leader.is_none_or(|&leader| {
        leader == player || !door.players.get(leader).is_ok_and(|row| row.stays_in(number))
    })
}

impl MapCopy {
    fn start_wave(&mut self, wave: usize, now: Duration, spawns: &mut MessageWriter<SpawnMonster>) {
        self.stage = Stage::Fighting { wave, since: now };
        let waves = self.fight.as_ref().map_or(&[][..], |fight| &fight.waves);
        for &(ref_id, location) in waves.get(wave).into_iter().flat_map(|wave| &wave.monsters) {
            spawns.write(SpawnMonster { ref_id, location, beside: Some(self.anchor), spawner: None, rarity: None });
        }
    }
}

pub(super) fn requests(
    mut requests: MessageReader<PlayerInputEvent<BattlefieldRequest>>,
    mut door: Door,
    mut spawns: MessageWriter<SpawnMonster>,
) {
    let mut left = HashSet::new();
    for request in requests.read() {
        let player = request.player;
        let now = door.now();
        let Ok(row) = door.players.get(player) else { continue };
        let number = row.position.copy_number();
        let battlefield = door.instances.copies.get(&number).is_some_and(|copy| copy.fight.is_some());
        if row.recovering || row.health.is_dead() || left.contains(&player) || !battlefield {
            continue;
        }
        match request.input {
            BattlefieldRequest::Begin => {
                let fail = |code| row.client.send(BattlefieldReply::failure(BattlefieldReply::BEGIN, code));
                let allowed = door.instances.copies.get(&number).is_some_and(|copy| may_begin(&door, player, number, copy));
                let Some(copy) = door.instances.copies.get_mut(&number) else { continue };
                if !allowed {
                    fail(codes::battlefield::NOT_LEADER);
                } else if copy.stage != Stage::Waiting {
                    fail(codes::battlefield::ALREADY_STARTED);
                } else {
                    copy.start_wave(0, now, &mut spawns);
                    row.client.send(BattlefieldReply::success(BattlefieldReply::BEGIN));
                }
            },
            BattlefieldRequest::Return { npc } => {
                if door.npc_near(player, npc).is_some() {
                    left.insert(player);
                    door.send_home(player, |client| client.send(BattlefieldReply::success(BattlefieldReply::RETURN)));
                }
            },
        }
    }
}

pub(super) fn waves(
    mut instances: ResMut<Instances>,
    monsters: Query<(&Position, &Health), With<Monster>>,
    time: Res<Time<Real>>,
    mut spawns: MessageWriter<SpawnMonster>,
) {
    let now = time.elapsed();
    if !instances.copies.values().any(|copy| matches!(copy.stage, Stage::Fighting { .. })) {
        return;
    }
    let alive: HashSet<u32> =
        monsters.iter().filter(|(_, health)| !health.is_dead()).map(|(place, _)| place.copy_number()).collect();
    for (number, copy) in &mut instances.copies {
        let Stage::Fighting { wave, since } = copy.stage else { continue };
        let Some(fight) = &copy.fight else { continue };
        let elapsed = now.saturating_sub(since);
        let won = !alive.contains(number) && elapsed >= APPEARING;
        if wave + 1 == fight.waves.len() {
            if won {
                copy.stage = Stage::Over;
                copy.closes_at = copy.closes_at.min(now + TIME_TO_LEAVE);
            }
        } else if won || elapsed >= fight.waves[wave].time {
            copy.start_wave(wave + 1, now, &mut spawns);
        }
    }
}
