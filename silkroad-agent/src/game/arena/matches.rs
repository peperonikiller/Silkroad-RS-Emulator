//! One match from the call to the way home. It knows no world: it answers
//! events with [`Act`]s, and `world.rs` carries them out.
use super::teams::Game;
use bevy::prelude::Entity;
use silkroad_definitions::Region;
use silkroad_protocol::battle_arena::{BattleArenaEvent, BattleArenaNotice, BattleResult, RankRow, RANK_ROWS};
use silkroad_protocol::survival_arena::{FightStart, Standing, SurvivalEvent};
use std::time::Duration;

/// The client announces both teleports with these seconds.
pub(super) const CALL: Duration = Duration::from_secs(10);
/// Fixed by the timer that the client starts in the safe place.
pub(super) const WAITING: Duration = Duration::from_secs(60);
/// Local choice. Time to read the result, and the pause between two rounds.
pub(super) const RESULT: Duration = Duration::from_secs(10);
/// Local choice. Dead players of the battle arena return to their start.
pub(super) const REVIVAL: Duration = Duration::from_secs(10);
/// `MSG_ARENA_JOIN_WINDOW_DESCRIPTION_SCORE` of the client.
const KILL_POINTS: u32 = 6;
/// Local choice. Best of three between parties, a single one in a solo match.
const ROUNDS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Win,
    Draw,
    Loss,
}

impl Outcome {
    pub(super) fn survival(self) -> u8 {
        match self {
            Self::Win => 0,
            Self::Draw => 1,
            Self::Loss => 2,
        }
    }

    fn battle(self) -> BattleResult {
        match self {
            Self::Win => BattleResult::Win,
            Self::Draw => BattleResult::Draw,
            Self::Loss => BattleResult::Lose,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Act {
    Battle(Entity, BattleArenaEvent),
    Survival(Entity, SurvivalEvent),
    /// Take the player to the arena. Who cannot go is dropped from the match.
    Enter { player: Entity, team: Option<usize>, place: usize },
    /// Bring the player back to the start, alive and with full HP and MP.
    Restart { player: Entity, team: Option<usize>, place: usize },
    /// The match cannot take place.
    CalledOff(Entity),
    Home(Entity),
    /// The match is over for this member. `rounds` and `place` are for the
    /// result window of the survival arena.
    Finished { member: Member, outcome: Outcome, rounds: [u8; 2], place: u8, quit: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Member {
    pub player: Entity,
    pub account: i32,
    pub character: u32,
    pub uid: u32,
    pub name: String,
    /// 0 red, 1 blue. Always 0 in a solo match.
    pub team: usize,
    pub place: usize,
    pub score: u32,
    pub alive: bool,
    /// Whether the client has loaded the arena.
    pub loaded: bool,
    revive_at: Option<Duration>,
}

impl Member {
    pub(super) fn new(player: Entity, account: i32, character: u32, uid: u32, name: String) -> Self {
        Self { player, account, character, uid, name, team: 0, place: 0, score: 0, alive: true, loaded: false, revive_at: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Called,
    Waiting,
    Fighting,
    Pause,
    Result,
}

pub(super) struct Match {
    pub id: u64,
    pub game: Game,
    pub size: usize,
    pub members: Vec<Member>,
    stage: Stage,
    until: Duration,
    fight: Duration,
    round: u8,
    wins: [u8; 2],
}

impl Match {
    /// `fight` is the longest time of the match or, for the survival arena, of
    /// one round.
    pub(super) fn new(
        id: u64, game: Game, size: usize, teams: [Vec<Member>; 2], fight: Duration, now: Duration, acts: &mut Vec<Act>,
    ) -> Self {
        let mut members = Vec::new();
        for (team, list) in teams.into_iter().enumerate() {
            members.extend(list.into_iter().enumerate().map(|(place, member)| Member { team, place, ..member }));
        }
        for member in &members {
            acts.push(match game {
                Game::Battle(kind) => {
                    Act::Battle(member.player, BattleArenaEvent::Notice(BattleArenaNotice::MovingSoon { kind }))
                },
                _ => Act::Survival(member.player, SurvivalEvent::MovingIn { seconds: CALL.as_secs() as u8 }),
            });
        }
        Self { id, game, size, members, stage: Stage::Called, until: now + CALL, fight, round: 1, wins: [0; 2] }
    }

    /// The side for `Contests`. In a solo match everybody is alone.
    pub(super) fn side(&self, member: &Member) -> u64 {
        if self.game.is_solo() { u64::from(member.character) } else { member.team as u64 }
    }

    /// Any place of its arena.
    pub(super) fn place(&self) -> Region {
        self.game.map(self.size).region()
    }

    pub(super) fn is_fighting(&self) -> bool {
        self.stage == Stage::Fighting
    }

    pub(super) fn member(&self, player: Entity) -> Option<&Member> {
        self.members.iter().find(|member| member.player == player)
    }

    fn team(&self, member: &Member) -> Option<usize> {
        (!self.game.is_solo()).then_some(member.team)
    }

    fn alive(&self, team: usize) -> usize {
        self.members.iter().filter(|member| member.alive && member.team == team).count()
    }

    fn left(&self, now: Duration) -> Duration {
        self.until.saturating_sub(now)
    }

    /// Red first.
    fn scores(&self) -> [u32; 2] {
        [0, 1].map(|team| self.members.iter().filter(|member| member.team == team).map(|member| member.score).sum())
    }

    pub(super) fn is_called(&self) -> bool {
        self.stage == Stage::Called
    }

    /// Whether anybody has an opponent left.
    fn has_opponents(&self) -> bool {
        if self.game.is_solo() {
            self.members.len() > self.game.target()
        } else {
            [0, 1].into_iter().all(|team| self.members.iter().any(|member| member.team == team))
        }
    }

    /// Returns false once the match is over and everybody is on the way home.
    pub(super) fn step(&mut self, now: Duration, acts: &mut Vec<Act>) -> bool {
        let due = now >= self.until;
        match self.stage {
            Stage::Called | Stage::Waiting if !self.has_opponents() && self.round == 1 => {
                for member in &self.members {
                    acts.push(Act::CalledOff(member.player));
                    if self.stage == Stage::Waiting {
                        acts.push(Act::Home(member.player));
                    }
                }
                return false;
            },
            Stage::Called if due => {
                self.wait(now);
                for member in &self.members {
                    acts.push(Act::Enter { player: member.player, team: self.team(member), place: member.place });
                }
            },
            Stage::Waiting | Stage::Pause if !self.has_opponents() => self.finish(now, acts),
            Stage::Waiting if due => self.begin(now, acts),
            Stage::Fighting => self.fight(now, due, acts),
            Stage::Pause if due => {
                self.round += 1;
                self.wait(now);
                for member in &mut self.members {
                    (member.alive, member.loaded) = (true, false);
                }
                for member in &self.members {
                    acts.push(Act::Restart { player: member.player, team: self.team(member), place: member.place });
                }
            },
            Stage::Result if due => {
                acts.extend(self.members.iter().map(|member| Act::Home(member.player)));
                return false;
            },
            _ => {},
        }
        true
    }

    fn wait(&mut self, now: Duration) {
        (self.stage, self.until) = (Stage::Waiting, now + WAITING);
    }

    fn begin(&mut self, now: Duration, acts: &mut Vec<Act>) {
        (self.stage, self.until) = (Stage::Fighting, now + self.fight);
        for member in self.members.iter().filter(|member| member.loaded) {
            self.show_fight(member, now, acts);
        }
        self.show_standing(acts);
    }

    fn show_fight(&self, member: &Member, now: Duration, acts: &mut Vec<Act>) {
        let (player, left) = (member.player, self.left(now));
        let team = member.team as u8;
        let seconds = left.as_secs() as u32;
        acts.push(match self.game {
            Game::Battle(kind) => {
                let total_ms = self.fight.as_millis() as u32;
                let elapsed_ms = total_ms.saturating_sub(left.as_millis() as u32);
                Act::Battle(
                    player,
                    if elapsed_ms == 0 {
                        BattleArenaEvent::Started { total_ms, elapsed_ms }
                    } else {
                        BattleArenaEvent::Notice(BattleArenaNotice::State { total_ms, elapsed_ms, kind, team })
                    },
                )
            },
            Game::Party(_) => Act::Survival(player, SurvivalEvent::Fight(FightStart::Party { team, seconds })),
            Game::Solo(_) => Act::Survival(player, SurvivalEvent::Fight(FightStart::Solo { seconds })),
        });
    }

    fn show_standing(&self, acts: &mut Vec<Act>) {
        if let Game::Battle(_) = self.game {
            let [red, blue] = self.scores();
            let mut best: Vec<_> = self.members.iter().collect();
            best.sort_by_key(|member| std::cmp::Reverse(member.score));
            let rows: Vec<_> = best
                .into_iter()
                .take(RANK_ROWS)
                // This list alone counts red as 1.
                .map(|member| RankRow { team: u8::from(member.team == 0), name: member.name.clone(), score: member.score })
                .collect();
            let score = BattleArenaEvent::Notice(BattleArenaNotice::Score { blue, red, rows });
            acts.extend(self.loaded().map(|member| Act::Battle(member.player, score.clone())));
            return;
        }
        let survivors = [0, 1].map(|team| self.alive(team) as u8);
        let standing = if self.game.is_solo() {
            Standing::Solo { survivors: survivors[0] }
        } else {
            Standing::Party { round: self.round, wins: self.wins, survivors }
        };
        self.tell(SurvivalEvent::Standing(standing), acts);
    }

    fn loaded(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|member| member.loaded)
    }

    fn tell(&self, event: SurvivalEvent, acts: &mut Vec<Act>) {
        acts.extend(self.loaded().map(|member| Act::Survival(member.player, event.clone())));
    }

    /// The client of this player has loaded the arena, for the first time or
    /// after a revival. It has forgotten its timer and its windows.
    pub(super) fn arrived(&mut self, player: Entity, now: Duration, acts: &mut Vec<Act>) {
        let Some(index) = self.members.iter().position(|member| member.player == player) else { return };
        self.members[index].loaded = true;
        let member = &self.members[index];
        let team = member.team as u8;
        match (self.stage, self.game) {
            (Stage::Waiting, Game::Battle(kind)) => {
                acts.push(Act::Battle(player, BattleArenaEvent::Entered { kind, team }));
            },
            (Stage::Waiting, _) => {
                acts.push(Act::Survival(player, SurvivalEvent::Waiting { team }));
                let millis = self.left(now).as_millis() as u32;
                acts.push(Act::Survival(player, SurvivalEvent::Timer { unknown: 0, millis }));
            },
            (Stage::Fighting, _) => {
                self.show_fight(member, now, acts);
                self.show_standing(acts);
            },
            _ => {},
        }
    }

    /// A member died. `killer` counts only if it plays for the other side.
    pub(super) fn fell(&mut self, player: Entity, killer: Option<Entity>, now: Duration, acts: &mut Vec<Act>) {
        // Before the teleport everybody still lives their own life. Entry asks
        // whether they are alive then.
        if self.stage == Stage::Called {
            return;
        }
        let fighting = self.stage == Stage::Fighting;
        let Some(index) = self.members.iter().position(|member| member.player == player && member.alive) else { return };
        self.members[index].alive = false;
        let team = self.members[index].team;
        if let Game::Battle(_) = self.game {
            self.members[index].revive_at = Some(now + REVIVAL);
            let scorer = self.members.iter_mut().find(|member| Some(member.player) == killer && member.team != team);
            if let Some(scorer) = scorer.filter(|_| fighting) {
                scorer.score += KILL_POINTS;
                let gained = BattleArenaNotice::PointsGained { points: KILL_POINTS };
                acts.push(Act::Battle(scorer.player, BattleArenaEvent::Notice(gained)));
                self.show_standing(acts);
            }
        } else if self.stage == Stage::Waiting {
            let member = &mut self.members[index];
            (member.alive, member.loaded) = (true, false);
            let team = (!self.game.is_solo()).then_some(team);
            acts.push(Act::Restart { player, team, place: self.members[index].place });
        } else if fighting {
            let place = self.alive(0) as u8 + 1;
            let fallen = &self.members[index];
            for member in self.loaded() {
                let own = self.game.is_solo() && member.player == player;
                let (entity, name) = (fallen.uid, fallen.name.clone());
                acts.push(Act::Survival(member.player, SurvivalEvent::Fallen { entity, name, rank: own.then_some(place) }));
            }
            self.show_standing(acts);
        }
    }

    /// The player has gone or was taken out. Once a match has begun, that is a
    /// loss, and what happens to the others is decided by the next step.
    pub(super) fn drop_out(&mut self, player: Entity, acts: &mut Vec<Act>) {
        let Some(index) = self.members.iter().position(|member| member.player == player) else { return };
        let member = self.members.remove(index);
        let begun = matches!(self.stage, Stage::Fighting | Stage::Pause) || (self.stage == Stage::Waiting && self.round > 1);
        if begun {
            let place = if self.game.is_solo() { self.alive(0) as u8 + 1 } else { 0 };
            acts.push(Act::Finished { member, outcome: Outcome::Loss, rounds: self.wins, place, quit: true });
            self.show_standing(acts);
        }
    }

    fn fight(&mut self, now: Duration, due: bool, acts: &mut Vec<Act>) {
        match self.game {
            Game::Battle(_) => {
                if due || !self.has_opponents() {
                    return self.finish(now, acts);
                }
                for index in 0..self.members.len() {
                    let member = &mut self.members[index];
                    if member.revive_at.is_some_and(|at| at <= now) {
                        (member.revive_at, member.alive, member.loaded) = (None, true, false);
                        let (player, team, place) = (member.player, Some(member.team), member.place);
                        acts.push(Act::Restart { player, team, place });
                    }
                }
            },
            Game::Solo(_) => {
                if due || self.alive(0) <= self.game.target() {
                    self.finish(now, acts);
                }
            },
            Game::Party(_) => {
                let [red, blue] = [self.alive(0), self.alive(1)];
                if !(due || red == 0 || blue == 0) {
                    return;
                }
                let winner = match red.cmp(&blue) {
                    std::cmp::Ordering::Greater => Some(0),
                    std::cmp::Ordering::Less => Some(1),
                    std::cmp::Ordering::Equal => None,
                };
                if let Some(winner) = winner {
                    self.wins[winner] += 1;
                }
                self.tell(
                    SurvivalEvent::RoundWinner { team: winner.map_or(SurvivalEvent::NOBODY, |team| team as u8) },
                    acts,
                );
                if self.round >= ROUNDS || self.wins.contains(&(ROUNDS / 2 + 1)) || !self.has_opponents() {
                    self.finish(now, acts);
                } else {
                    (self.stage, self.until) = (Stage::Pause, now + RESULT);
                    self.show_standing(acts);
                }
            },
        }
    }

    fn outcome(&self, member: &Member) -> Outcome {
        if self.game.is_solo() {
            return match (member.alive, self.alive(0) <= self.game.target()) {
                (true, true) => Outcome::Win,
                // The time ran out before the field was small enough.
                (true, false) => Outcome::Draw,
                _ => Outcome::Loss,
            };
        }
        let marks = match self.game {
            Game::Battle(_) => self.scores(),
            _ => self.wins.map(u32::from),
        };
        let others = 1 - member.team;
        if !self.members.iter().any(|other| other.team == others) {
            return Outcome::Win;
        }
        match marks[member.team].cmp(&marks[others]) {
            std::cmp::Ordering::Greater => Outcome::Win,
            std::cmp::Ordering::Equal => Outcome::Draw,
            std::cmp::Ordering::Less => Outcome::Loss,
        }
    }

    fn finish(&mut self, now: Duration, acts: &mut Vec<Act>) {
        (self.stage, self.until) = (Stage::Result, now + RESULT);
        for member in &self.members {
            let outcome = self.outcome(member);
            if let Game::Battle(kind) = self.game {
                let result = outcome.battle();
                acts.push(Act::Battle(member.player, BattleArenaEvent::Finished { kind, result, coins: 0, skill_exp: 0 }));
            }
            // 0 lets the client show the place of its own fall.
            let place = if member.alive { 1 } else { 0 };
            acts.push(Act::Finished { member: member.clone(), outcome, rounds: self.wins, place, quit: false });
        }
    }
}

#[cfg(test)]
#[path = "matches_tests.rs"]
mod tests;
