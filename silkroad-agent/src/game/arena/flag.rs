//! The flag of one match: who has it, where it lies and who is busy with it.
//! It knows no packets. [`Flag`] answers with [`News`], and `matches.rs` tells
//! the players.
use crate::comp::pos::Position;
use bevy::prelude::Entity;
use std::time::Duration;

/// The client draws a bar of this length (00A12B80).
pub(super) const HANDLING: Duration = Duration::from_secs(5);
/// "Within 60 seconds", `UIIT_MSG_FLAGWAR_PICKUP_FLAG_OURTEAM`.
pub(super) const CARRYING: Duration = Duration::from_secs(60);
/// Local choice. A dropped flag that nobody takes returns to the middle.
pub(super) const LYING: Duration = Duration::from_secs(30);
/// Local choice. In the battle arena a planted flag has scored and returns.
pub(super) const SCORED: Duration = Duration::from_secs(10);
/// Local choice, squared. Whoever walks farther has stopped taking or planting.
const STANDING: f32 = 20. * 20.;

/// What a player can click on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Thing {
    Centre,
    /// By team, 0 red and 1 blue.
    Pole(usize),
    Loose,
    Door(usize),
    Key(usize),
    Treasure(u32),
}

#[derive(Clone, Copy)]
enum State {
    Centre,
    Carried { by: Entity, until: Duration, at: Position },
    Loose { at: Position, until: Duration },
    Planted { team: usize, until: Option<Duration> },
}

#[derive(Clone, Copy)]
struct Busy {
    player: Entity,
    team: usize,
    from: Position,
    until: Duration,
    planting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum News {
    /// Began to take or to plant the flag.
    Busy(Entity),
    HasFlag(Entity),
    TakingElsewhere(Entity),
    PlacingElsewhere(Entity),
    Taken(Entity),
    Planted(Entity),
    Dropped,
}

pub(super) struct Flag {
    state: State,
    busy: Option<Busy>,
    /// "Capture the Flag": a planted flag stays until the others take it.
    stays: bool,
}

impl Flag {
    pub(super) fn new(stays: bool) -> Self {
        Self { state: State::Centre, busy: None, stays }
    }

    pub(super) fn carrier(&self) -> Option<Entity> {
        match self.state {
            State::Carried { by, .. } => Some(by),
            _ => None,
        }
    }

    /// The team whose pole has the flag.
    pub(super) fn planted(&self) -> Option<usize> {
        match self.state {
            State::Planted { team, .. } => Some(team),
            _ => None,
        }
    }

    pub(super) fn in_centre(&self) -> bool {
        matches!(self.state, State::Centre)
    }

    pub(super) fn lies_at(&self) -> Option<Position> {
        match self.state {
            State::Loose { at, .. } => Some(at),
            _ => None,
        }
    }

    pub(super) fn click(&mut self, thing: Thing, player: Entity, team: usize, at: Position, now: Duration) -> Option<News> {
        let planting = match (self.state, thing) {
            (State::Carried { by, .. }, Thing::Pole(pole)) if by == player && pole == team => true,
            (State::Carried { by, .. }, _) if by == player => return Some(News::HasFlag(player)),
            (State::Carried { .. }, Thing::Pole(pole)) if pole == team && self.busy.is_some() => {
                return Some(News::PlacingElsewhere(player));
            },
            (State::Centre, Thing::Centre) | (State::Loose { .. }, Thing::Loose) => false,
            (State::Planted { team: owner, .. }, Thing::Pole(pole)) if owner == pole && pole != team => false,
            _ => return None,
        };
        match self.busy {
            Some(busy) if busy.player == player => None,
            Some(_) => Some(News::TakingElsewhere(player)),
            None => {
                self.busy = Some(Busy { player, team, from: at, until: now + HANDLING, planting });
                Some(News::Busy(player))
            },
        }
    }

    /// Where this player is now.
    pub(super) fn track(&mut self, player: Entity, here: Position) {
        if self.busy.is_some_and(|busy| busy.player == player && busy.from.gap_to(&here) > STANDING) {
            self.busy = None;
        }
        if let State::Carried { by, at, .. } = &mut self.state {
            if *by == player {
                *at = here;
            }
        }
    }

    /// The player has died or gone.
    pub(super) fn lose(&mut self, player: Entity, now: Duration) -> Option<News> {
        self.busy = self.busy.filter(|busy| busy.player != player);
        match self.state {
            State::Carried { by, at, .. } if by == player => {
                (self.state, self.busy) = (State::Loose { at, until: now + LYING }, None);
                Some(News::Dropped)
            },
            _ => None,
        }
    }

    pub(super) fn step(&mut self, now: Duration) -> Option<News> {
        let over = match self.state {
            State::Carried { until, .. } | State::Loose { until, .. } | State::Planted { until: Some(until), .. } => until <= now,
            _ => false,
        };
        if over {
            let carried = self.carrier().is_some();
            (self.state, self.busy) = (State::Centre, None);
            return carried.then_some(News::Dropped);
        }
        let busy = self.busy.filter(|busy| busy.until <= now)?;
        self.busy = None;
        if busy.planting {
            self.state = State::Planted { team: busy.team, until: (!self.stays).then_some(now + SCORED) };
            Some(News::Planted(busy.player))
        } else {
            self.state = State::Carried { by: busy.player, until: now + CARRYING, at: busy.from };
            Some(News::Taken(busy.player))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silkroad_game_base::{GlobalPosition, Heading};

    fn at(x: f32) -> Position {
        Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
    }

    fn secs(secs: u64) -> Duration {
        Duration::from_secs(secs)
    }

    fn players() -> [Entity; 3] {
        let mut world = bevy::prelude::World::new();
        [0; 3].map(|_| world.spawn_empty().id())
    }

    /// Red has just taken the flag from the middle, at second 5.
    fn taken(stays: bool) -> (Flag, [Entity; 3]) {
        let (mut flag, players) = (Flag::new(stays), players());
        assert_eq!(flag.click(Thing::Centre, players[0], 0, at(0.), secs(0)), Some(News::Busy(players[0])));
        assert_eq!(flag.step(secs(4)), None);
        assert_eq!(flag.step(secs(5)), Some(News::Taken(players[0])));
        assert_eq!(flag.carrier(), Some(players[0]));
        (flag, players)
    }

    #[test]
    fn a_planted_flag_returns_or_stays() {
        for stays in [false, true] {
            let (mut flag, [red, blue, _]) = taken(stays);
            assert_eq!(flag.click(Thing::Pole(1), red, 0, at(0.), secs(6)), Some(News::HasFlag(red)), "not their pole");
            assert_eq!(flag.click(Thing::Pole(0), red, 0, at(0.), secs(6)), Some(News::Busy(red)));
            assert_eq!(flag.step(secs(11)), Some(News::Planted(red)));
            assert_eq!(flag.planted(), Some(0));
            flag.step(secs(21));
            assert_eq!((flag.planted().is_some(), flag.in_centre()), (stays, !stays));
            // The others may take it from the pole, the owners may not.
            if stays {
                assert_eq!(flag.click(Thing::Pole(0), red, 0, at(0.), secs(22)), None);
                assert_eq!(flag.click(Thing::Pole(0), blue, 1, at(0.), secs(22)), Some(News::Busy(blue)));
                assert_eq!(flag.step(secs(27)), Some(News::Taken(blue)));
            }
        }
    }

    #[test]
    fn walking_away_or_dying_stops_what_a_player_does() {
        let (mut flag, [red, blue, mate]) = (Flag::new(false), players());
        flag.click(Thing::Centre, red, 0, at(0.), secs(0));
        assert_eq!(flag.click(Thing::Centre, blue, 1, at(0.), secs(1)), Some(News::TakingElsewhere(blue)));
        assert_eq!(flag.click(Thing::Centre, red, 0, at(0.), secs(1)), None, "a second click changes nothing");
        flag.track(red, at(15.));
        flag.track(red, at(25.));
        assert_eq!(flag.step(secs(9)), None);
        assert_eq!(flag.click(Thing::Centre, blue, 1, at(0.), secs(9)), Some(News::Busy(blue)));
        assert_eq!(flag.lose(blue, secs(10)), None);
        assert_eq!(flag.step(secs(20)), None);
        assert!(flag.in_centre());
        // Somebody else waits for the pole.
        let (mut flag, [red, _, _]) = taken(false);
        assert_eq!(flag.click(Thing::Pole(0), mate, 0, at(0.), secs(6)), None);
        flag.click(Thing::Pole(0), red, 0, at(0.), secs(6));
        assert_eq!(flag.click(Thing::Pole(0), mate, 0, at(0.), secs(6)), Some(News::PlacingElsewhere(mate)));
    }

    #[test]
    fn a_dead_carrier_leaves_the_flag_where_they_fell() {
        let (mut flag, [red, blue, _]) = taken(true);
        flag.track(red, at(700.));
        assert_eq!(flag.lose(red, secs(9)), Some(News::Dropped));
        assert_eq!(flag.lose(red, secs(9)), None, "once");
        assert_eq!(flag.lies_at().unwrap().position().0.x, 10_700.);
        assert_eq!(flag.click(Thing::Centre, blue, 1, at(700.), secs(10)), None);
        assert_eq!(flag.click(Thing::Loose, blue, 1, at(700.), secs(10)), Some(News::Busy(blue)));
        assert_eq!(flag.step(secs(15)), Some(News::Taken(blue)));
        assert_eq!(flag.lose(blue, secs(16)), Some(News::Dropped));
        assert_eq!(flag.step(secs(46)), None);
        assert!(flag.in_centre(), "nobody took it");
    }

    #[test]
    fn nobody_keeps_the_flag_longer_than_a_minute() {
        let (mut flag, [red, ..]) = taken(true);
        flag.click(Thing::Pole(0), red, 0, at(0.), secs(62));
        assert_eq!(flag.step(secs(64)), None);
        assert_eq!(flag.step(secs(65)), Some(News::Dropped));
        assert!(flag.in_centre());
        assert_eq!(flag.step(secs(70)), None, "too late to plant");
    }
}
