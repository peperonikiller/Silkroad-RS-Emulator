//! The fight on a battlefield (7588) and its waves.
use super::door::Door;
use super::{MapCopy, Instances, Stage};
use crate::comp::monster::Monster;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::event::SpawnMonster;
use crate::game::party::Parties;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_protocol::dungeon::{codes, BattlefieldReply, BattlefieldRequest};
use std::collections::HashSet;
use std::time::Duration;

/// Monsters appear a little after they are ordered. Until then no wave is won.
const APPEARING: Duration = Duration::from_secs(3);
/// GAMEWORLD_PLAY_END_TIME of these worlds in the game data.
const TIME_TO_LEAVE: Duration = Duration::from_secs(5 * 60);

impl MapCopy {
    /// Without its party everybody who is left may begin.
    fn may_begin(&self, player: Entity, parties: &Parties) -> bool {
        self.party.and_then(|party| parties.roster(party)).is_none_or(|(members, _)| members.first() == Some(&player))
    }

    fn start_wave(&mut self, wave: usize, now: Duration, spawns: &mut MessageWriter<SpawnMonster>) {
        self.stage = Stage::Fighting { wave, since: now };
        for &(ref_id, location) in self.fight.waves.get(wave).into_iter().flat_map(|wave| &wave.monsters) {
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
        if row.recovering || row.health.is_dead() || left.contains(&player) || !door.instances.copies.contains_key(&number) {
            continue;
        }
        match request.input {
            BattlefieldRequest::Begin => {
                let fail = |code| row.client.send(BattlefieldReply::failure(BattlefieldReply::BEGIN, code));
                let instances = &mut *door.instances;
                let Some(copy) = instances.copies.get_mut(&number) else { continue };
                if !copy.may_begin(player, &door.parties) {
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
        let elapsed = now.saturating_sub(since);
        let won = !alive.contains(number) && elapsed >= APPEARING;
        if wave + 1 == copy.fight.waves.len() {
            if won {
                copy.stage = Stage::Over;
                copy.closes_at = copy.closes_at.min(now + TIME_TO_LEAVE);
            }
        } else if won || elapsed >= copy.fight.waves[wave].time {
            copy.start_wave(wave + 1, now, &mut spawns);
        }
    }
}
