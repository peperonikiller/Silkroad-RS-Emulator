//! The fight on a battlefield (7588) and its waves.
use super::door::{Door, VisitorReadOnlyItem};
use super::stone::GuardianStone;
use super::{Instances, MapCopy, Stage};
use crate::comp::monster::Monster;
use crate::comp::pos::Position;
use crate::comp::Health;
use crate::event::SpawnMonster;
use crate::input::PlayerInputEvent;
use bevy::prelude::*;
use silkroad_game_base::SpawningState;
use silkroad_protocol::dungeon::{
    codes, BattlefieldEnd, BattlefieldNews, BattlefieldNotice, BattlefieldReply, BattlefieldRequest,
};
use silkroad_protocol::item_chest::ItemChestNotify;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::oneshot::{error::TryRecvError, Receiver};

/// Monsters appear a little after they are ordered. Until then no wave is won.
const APPEARING: Duration = Duration::from_secs(3);
/// The texts of 3592 name these times. GAMEWORLD_PLAY_END_TIME of these worlds is 5 minutes too.
const TIME_TO_BEGIN: Duration = Duration::from_secs(5 * 60);
const TIME_AFTER_VICTORY: Duration = Duration::from_secs(3 * 60);
/// The text says "shortly". Local choice: the same time as after a defeat.
const TIME_AFTER_DEFEAT: Duration = Duration::from_secs(10);
/// `ITEM_ETC_ARENA_COIN`. An announcement of 2012 gives one for a victory. `spoils` has the rest.
const ARENA_COIN: (i32, &str) = (27465, "ITEM_ETC_ARENA_COIN");

/// What the players in one copy are told (3592).
#[derive(Default)]
pub(super) struct News {
    begin_by: Duration,
    end: Option<BattlefieldEnd>,
    /// The victory still has to be paid, see `spoils`.
    pub(super) unpaid: bool,
    told: HashMap<Entity, Headline>,
    /// The database is counting the entries that these players have left.
    counting: Vec<(Entity, u32, Receiver<Result<HashMap<u32, u8>, sqlx::Error>>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Headline {
    Entries,
    News(BattlefieldNews),
}

impl News {
    pub(super) fn new(now: Duration) -> Self {
        Self { begin_by: now + TIME_TO_BEGIN, ..Self::default() }
    }
}

/// The leader begins. If they are not in this copy, anyone inside may, because
/// a leader who left cannot come back and the entries would be lost.
fn may_begin(door: &Door, player: Entity, number: u32, copy: &MapCopy) -> bool {
    let leader = copy.party.and_then(|party| door.parties.roster(party)).and_then(|(members, _)| members.first());
    leader.is_none_or(|&leader| {
        leader == player || !door.players.get(leader).is_ok_and(|row| row.stays_in(number))
    })
}

impl MapCopy {
    fn headline(&self) -> Option<Headline> {
        match self.stage {
            Stage::Waiting => Some(Headline::Entries),
            // At most 50 waves, see `MOST_WAVES`.
            Stage::Fighting { wave, .. } => Some(Headline::News(BattlefieldNews::Wave { number: wave as u8 + 1 })),
            Stage::Over => self.news.end.map(|end| Headline::News(BattlefieldNews::Ended(end))),
        }
    }

    fn end(&mut self, end: BattlefieldEnd, now: Duration) {
        let rest = if end == BattlefieldEnd::Won { TIME_AFTER_VICTORY } else { TIME_AFTER_DEFEAT };
        self.stage = Stage::Over;
        self.news.end = Some(end);
        self.news.unpaid = end == BattlefieldEnd::Won;
        self.closes_at = self.closes_at.min(now + rest);
        // The end itself names the time. A warning about 5 minutes would be wrong.
        self.warned = 0;
    }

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
                    for row in door.players.iter().filter(|row| hears(row, number)) {
                        row.client.send(BattlefieldNotice::new(BattlefieldNews::Began));
                    }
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
    stones: Query<(&Position, &Health), With<GuardianStone>>,
    time: Res<Time<Real>>,
    mut spawns: MessageWriter<SpawnMonster>,
) {
    let now = time.elapsed();
    for copy in instances.copies.values_mut().filter(|copy| copy.fight.is_some()) {
        if copy.stage == Stage::Waiting && now >= copy.news.begin_by {
            copy.end(BattlefieldEnd::NeverBegan, now);
        }
    }
    if !instances.copies.values().any(|copy| matches!(copy.stage, Stage::Fighting { .. })) {
        return;
    }
    let alive: HashSet<u32> =
        monsters.iter().filter(|(_, health)| !health.is_dead()).map(|(place, _)| place.copy_number()).collect();
    let fallen: HashSet<u32> =
        stones.iter().filter(|(_, health)| health.is_dead()).map(|(place, _)| place.copy_number()).collect();
    for (number, copy) in &mut instances.copies {
        let Stage::Fighting { wave, since } = copy.stage else { continue };
        if fallen.contains(number) {
            copy.end(BattlefieldEnd::StoneFell, now);
            continue;
        }
        let Some(fight) = &copy.fight else { continue };
        let elapsed = now.saturating_sub(since);
        let won = !alive.contains(number) && elapsed >= APPEARING;
        if wave + 1 == fight.waves.len() {
            if won {
                copy.end(BattlefieldEnd::Won, now);
            }
        } else if won || elapsed >= fight.waves[wave].time {
            copy.start_wave(wave + 1, now, &mut spawns);
        }
    }
}

/// A client on a loading screen would lose the message. It hears the news of the hour later.
fn hears(row: &VisitorReadOnlyItem, number: u32) -> bool {
    !row.recovering
        && row.position.copy_number() == number
        && row.player.character.state == SpawningState::Finished
}

/// Tells everybody inside once how things stand, also whoever arrives late.
pub(super) fn inform(mut door: Door) {
    let mut questions = Vec::new();
    let mut winners = Vec::new();
    let Door { players, instances, .. } = &mut door;
    if !instances.copies.values().any(|copy| copy.fight.is_some()) {
        return;
    }
    for row in players.iter() {
        let number = row.position.copy_number();
        if !hears(&row, number) {
            continue;
        }
        let Some(copy) = instances.copies.get_mut(&number).filter(|copy| copy.fight.is_some()) else { continue };
        let Some(headline) = copy.headline().filter(|headline| copy.news.told.get(&row.entity) != Some(headline)) else {
            continue;
        };
        copy.news.told.insert(row.entity, headline);
        match headline {
            Headline::News(news) => {
                row.client.send(BattlefieldNotice::new(news));
                if news == BattlefieldNews::Ended(BattlefieldEnd::Won) {
                    winners.push(row.player.user.id);
                    row.client.send(ItemChestNotify);
                }
            },
            Headline::Entries => questions.push((number, row.entity, row.player.character.id, copy.arena)),
        }
    }
    for account in winners {
        door.send_item(account, ARENA_COIN);
    }
    for (number, player, character, arena) in questions {
        let answer = door.read_entries(vec![character as i32], arena);
        if let Some(copy) = door.instances.copies.get_mut(&number) {
            copy.news.counting.push((player, character, answer));
        }
    }
    let Door { players, instances, .. } = &mut door;
    for (&number, copy) in &mut instances.copies {
        let waiting = copy.stage == Stage::Waiting;
        copy.news.counting.retain_mut(|(player, character, answer)| {
            let entries = match answer.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(Ok(left)) => left.get(character).copied(),
                failed => {
                    tracing::warn!(character, ?failed, "Could not read the entries that are left");
                    None
                },
            };
            // Once the battle runs, the text about its start is wrong.
            if let Some((entries, row)) = entries.filter(|_| waiting).zip(players.get(*player).ok()) {
                if hears(&row, number) {
                    row.client.send(BattlefieldNotice::new(BattlefieldNews::EntriesLeft { entries }));
                }
            }
            false
        });
    }
}

#[cfg(test)]
impl News {
    pub(super) fn answer_for_test(&mut self, left: HashMap<u32, u8>) {
        let (reply, answer) = tokio::sync::oneshot::channel();
        reply.send(Ok(left)).unwrap();
        self.counting[0].2 = answer;
    }
}
