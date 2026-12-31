//! So-Ok cave. Only attack key guards seen in the character's own room.
//! 7045 selects a world object. The server checks distance, key ownership,
//! channel duration, map barriers and which character carries the flag.
use super::peer::CaptureView;
use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Action {
    Walk(i32, i32),
    Guard(u32),
    Select(u32),
    Wait,
}

#[derive(Clone, Copy, PartialEq)]
enum Objective {
    Key(u32),
    Flag,
    Pole,
}

#[derive(Default)]
pub struct Route {
    last: Option<(Action, Instant)>,
    leg: usize,
    goal: Option<Objective>,
    team: Option<u8>,
    departure: Option<Instant>,
}
pub fn walk(x: i32, z: i32) -> Vec<u8> {
    let mut req = vec![1];
    req.extend(0x8009u16.to_le_bytes());
    for n in [x, 0, z] {
        req.extend(n.to_le_bytes());
    }
    req
}
impl Route {
    pub fn next(&mut self, v: &CaptureView, who: &str, fighting: bool) -> Action {
        let Some(team) = v.team.filter(|_| fighting && v.result.is_none()) else {
            *self = Self::default();
            return Action::Wait;
        };
        if self.team != Some(team) {
            *self = Self {
                team: Some(team),
                ..Default::default()
            };
        }
        if v.busy.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return Action::Wait;
        }
        let red = team == 0;
        let x = if red { 1300 } else { 620 };
        let find = |model| {
            v.objects
                .iter()
                .filter(|(_, o)| o.0 == model)
                .min_by_key(|(id, _)| **id)
                .map(|(&id, &(_, x, z))| (id, x, z))
        };
        let mut room: Vec<_> = v
            .objects
            .iter()
            .filter(|(_, o)| (o.1 > 960) == red)
            .map(|(&id, &(model, x, z))| (model, id, x, z))
            .collect();
        room.sort_by_key(|&(_, id, a, b)| ((a - x).abs() + b.abs(), id));
        // Seeing a monster through the wall is not a clear line of approach.
        // Cross the two right-angle bends into the guard room before chasing.
        let age = self.departure.get_or_insert_with(Instant::now).elapsed();
        let bend = if red { 1760 } else { 160 };
        let action = if age < Duration::from_secs(12) {
            Action::Walk(bend, 0)
        } else if age < Duration::from_secs(19) {
            Action::Walk(bend, 200)
        } else if age < Duration::from_secs(32) {
            Action::Walk(x, 200)
        } else if !v.open {
            if let Some(&(_, id, a, b)) = room.iter().find(|o| o.0 == 24135) {
                self.seek(Objective::Key(id), id, &[(a, b)])
            } else if let Some(&(_, id, _, _)) = room.iter().find(|o| matches!(o.0, 24344..=24349)) {
                Action::Guard(id)
            } else {
                Action::Walk(x, 0)
            }
        } else if let Some(name) = &v.carrier {
            if name != who {
                return Action::Wait;
            }
            let pole = if red { 24138 } else { 24136 };
            // The pole can enter view during the return run. Keep the current
            // leg when that happens, and cross the doorway before selecting.
            self.seek(
                Objective::Pole,
                find(pole).map_or(0, |p| p.0),
                &[(x, -340), (x, -150), (x, 40)],
            )
        } else if v.planted.is_some() {
            Action::Wait
        } else {
            let (id, a, b) = find(24142).or_else(|| find(24141)).unwrap_or((0, 960, -340));
            self.seek(Objective::Flag, id, &[(x, 0), (x, -340), (a, b)])
        };
        // A poll between waypoints must not erase the last walk and restart the leg.
        if action == Action::Wait {
            return Action::Wait;
        }
        if self.last.is_some_and(|(old, t)| {
            old == action && (matches!(action, Action::Select(_)) || t.elapsed() < Duration::from_secs(2))
        }) {
            return Action::Wait;
        }
        self.last = Some((action, Instant::now()));
        action
    }
    // Walk through the narrow doorway before turning into the central hall.
    fn seek(&mut self, objective: Objective, id: u32, path: &[(i32, i32)]) -> Action {
        if self.goal != Some(objective) {
            self.goal = Some(objective);
            self.leg = 0;
            self.last = None;
        }
        if let Some((Action::Walk(..), when)) = self.last {
            if when.elapsed() < Duration::from_secs(12) {
                return Action::Wait;
            }
            self.leg += 1;
        }
        if let Some(&(x, z)) = path.get(self.leg) {
            return Action::Walk(x, z);
        }
        if id == 0
            || self
                .last
                .is_some_and(|(old, t)| old == Action::Select(id) && t.elapsed() >= Duration::from_secs(4))
        {
            self.leg = 0;
            return Action::Walk(path[0].0, path[0].1);
        }
        Action::Select(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timer_is_not_permission_to_attack_and_only_home_guards_are_targets() {
        let mut v = CaptureView {
            team: Some(0),
            ..Default::default()
        };
        v.notice(&[255, 14, 0, 0, 0, 0]);
        v.objects.insert(35, (24347, 620, 40));
        v.objects.insert(36, (24347, 1300, 40));
        let mut r = Route::default();
        assert_eq!(r.next(&v, "bot", false), Action::Wait);
        assert_eq!(r.next(&v, "bot", true), Action::Walk(1760, 0));
        r.departure = Some(Instant::now() - Duration::from_secs(14));
        assert_eq!(r.next(&v, "bot", true), Action::Walk(1760, 200));
        r.departure = Some(Instant::now() - Duration::from_secs(24));
        assert_eq!(r.next(&v, "bot", true), Action::Walk(1300, 200));
        r.departure = Some(Instant::now() - Duration::from_secs(33));
        assert_eq!(r.next(&v, "bot", true), Action::Guard(36));
        v.objects.insert(40, (24135, 1300, 40));
        assert_eq!(r.next(&v, "bot", true), Action::Walk(1300, 40));
        for _ in 0..4 {
            assert_eq!(r.next(&v, "bot", true), Action::Wait);
        }
        r.last.as_mut().unwrap().1 -= Duration::from_secs(13);
        assert_eq!(r.next(&v, "bot", true), Action::Select(40));
        v.notice(&[255, 11, 1, 0, 0, 0, 1, 0, 0]);
        assert!(!v.open);
        v.notice(&[255, 11, 1, 0, 0, 0, 0, 0, 0]);
        assert!(v.open);
    }
    #[test]
    fn blue_runner_waits_for_channel_then_returns_to_own_pole() {
        let mut v = CaptureView {
            team: Some(1),
            open: true,
            ..Default::default()
        };

        v.objects.insert(41, (24138, 1300, 200));
        let mut r = Route {
            team: Some(1),
            departure: Some(Instant::now() - Duration::from_secs(33)),
            ..Default::default()
        };
        v.notice(&[10, 1, 0, 0, 0]);
        assert_eq!(r.next(&v, "bot", true), Action::Wait);
        v.notice(&[255, 9, 3, 0, b'b', b'o', b't']);
        assert_eq!(r.next(&v, "other", true), Action::Wait);
        assert_eq!(r.next(&v, "bot", true), Action::Walk(620, -340));
        r.last.as_mut().unwrap().1 -= Duration::from_secs(13);
        assert_eq!(r.next(&v, "bot", true), Action::Walk(620, -150));
        v.objects.insert(40, (24136, 620, 200));
        assert_eq!(r.next(&v, "bot", true), Action::Wait);
        r.last.as_mut().unwrap().1 -= Duration::from_secs(13);
        assert_eq!(r.next(&v, "bot", true), Action::Walk(620, 40));
        r.last.as_mut().unwrap().1 -= Duration::from_secs(13);
        assert_eq!(r.next(&v, "bot", true), Action::Select(40));
        v.notice(&[255, 16, 1, 0, 0]);
        assert_eq!(r.next(&v, "bot", true), Action::Wait);
        assert_eq!(walk(620, -340).len(), 15);
    }
}
