//! Organised fights: guild war, job robbery, arenas and fortress war. A system
//! that starts one puts both players on a side here and takes them off again.
//! `hostile_action_allowed` alone decides whether they may hurt each other.
use bevy::prelude::*;

/// Owner decision of 2026-12-23: the sides of a guild war, a job robbery, an
/// arena, capture the flag and a fortress war may fight without free PvP. Only
/// each other, only while it runs, outside towns, without loss of items or EXP.
/// False closes all of them at once.
pub(crate) const CONTESTS_OPEN: bool = true;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(dead_code)] // Each kind is used by the system of its name.
pub(crate) enum ContestKind {
    GuildWar,
    Job,
    Arena,
    Flag,
    Fortress,
}

/// One fight that a player takes part in. Players are opponents when kind and
/// `id` are equal and the sides differ.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Side {
    pub kind: ContestKind,
    pub id: u64,
    pub side: u64,
}

/// Not saved. Belongs to every player. A system may only touch its own kind.
#[derive(Component, Default, Clone, Debug)]
pub(crate) struct Contests(Vec<Side>);

#[allow(dead_code)] // Used by the systems that start fights.
impl Contests {
    /// Replaces an earlier entry with the same kind and id.
    #[cfg(test)]
    pub(crate) fn at_war(side: u64) -> Self {
        Self(vec![Side { kind: ContestKind::GuildWar, id: 1, side }])
    }

    pub(crate) fn join(&mut self, entry: Side) {
        self.leave(entry.kind, entry.id);
        self.0.push(entry);
    }

    pub(crate) fn leave(&mut self, kind: ContestKind, id: u64) {
        self.0.retain(|side| (side.kind, side.id) != (kind, id));
    }

    pub(crate) fn leave_all(&mut self, kind: ContestKind) {
        self.0.retain(|side| side.kind != kind);
    }

    /// The side in a contest, if this player is in it.
    pub(crate) fn side(&self, kind: ContestKind, id: u64) -> Option<u64> {
        self.0.iter().find(|side| (side.kind, side.id) == (kind, id)).map(|side| side.side)
    }

    pub(crate) fn takes_part_in(&self, kind: ContestKind) -> bool {
        self.0.iter().any(|side| side.kind == kind)
    }

    /// Opponents in a contest of this kind. For what belongs to a player, but
    /// takes part in one kind of contest only.
    pub(crate) fn opposes_in(&self, kind: ContestKind, other: &Self) -> bool {
        let of = |contests: &Self| Self(contests.0.iter().filter(|side| side.kind == kind).copied().collect());
        of(self).opposes(&of(other))
    }

    /// Whether both are on the same side of a contest of this kind.
    pub(crate) fn shares_side(&self, kind: ContestKind, other: &Self) -> bool {
        self.0.iter().any(|side| side.kind == kind && other.0.contains(side))
    }

    pub(crate) fn opposes(&self, other: &Self) -> bool {
        self.0
            .iter()
            .any(|a| other.0.iter().any(|b| (a.kind, a.id) == (b.kind, b.id) && a.side != b.side))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_other_sides_of_the_same_contest_are_opponents() {
        let on = |kind, id, side| {
            let mut contests = Contests::default();
            contests.join(Side { kind, id, side });
            contests
        };
        let red = on(ContestKind::Arena, 1, 1);
        assert!(red.opposes(&on(ContestKind::Arena, 1, 2)));
        assert!(!red.opposes(&red));
        assert!(!red.opposes(&on(ContestKind::Arena, 2, 2)));
        assert!(!red.opposes(&on(ContestKind::Flag, 1, 2)));
        assert!(!red.opposes(&Contests::default()));
        let mut gone = red.clone();
        gone.leave(ContestKind::Arena, 1);
        assert!(!gone.opposes(&on(ContestKind::Arena, 1, 2)));
    }
}
