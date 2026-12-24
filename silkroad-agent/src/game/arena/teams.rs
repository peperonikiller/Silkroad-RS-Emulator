//! Who fights whom: from the waiting list to two teams or one solo field.
use super::maps::{Map, BATTLE, SURVIVAL};
use bevy::prelude::Entity;
use silkroad_protocol::battle_arena::ArenaType;
use silkroad_protocol::survival_arena::{PARTY, SOLO};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Game {
    Battle(ArenaType),
    /// The matching type is 0 to 2 for both.
    Party(u8),
    Solo(u8),
}

impl Game {
    pub(super) fn survival(kind: u8, matching: u8) -> Option<Self> {
        match kind {
            _ if usize::from(matching) >= SURVIVAL.len() => None,
            PARTY => Some(Self::Party(matching)),
            SOLO => Some(Self::Solo(matching)),
            _ => None,
        }
    }

    /// Kind and matching type as the survival packets name them.
    pub(super) fn wire(self) -> Option<(u8, u8)> {
        match self {
            Self::Battle(_) => None,
            Self::Party(matching) => Some((PARTY, matching)),
            Self::Solo(matching) => Some((SOLO, matching)),
        }
    }

    pub(super) fn is_solo(self) -> bool {
        matches!(self, Self::Solo(_))
    }

    pub(super) fn needs_party(self) -> bool {
        matches!(self, Self::Party(_) | Self::Battle(ArenaType::Party))
    }

    /// How many survivors win a solo match.
    pub(super) fn target(self) -> usize {
        match self {
            Self::Solo(matching) => 1 << matching,
            _ => 0,
        }
    }

    pub(super) fn map(self, size: usize) -> &'static Map {
        match self {
            Self::Battle(_) => &BATTLE[size],
            Self::Party(_) | Self::Solo(_) => &SURVIVAL[size],
        }
    }

    /// Party and solo matches of one matching type share a map.
    pub(super) fn same_map(self, size: usize, other: Self, other_size: usize) -> bool {
        size == other_size && matches!(self, Self::Battle(_)) == matches!(other, Self::Battle(_))
    }
}

/// One registration: a single player, or a party with its leader first.
#[derive(Clone, Debug)]
pub(super) struct Unit {
    pub game: Game,
    pub members: Vec<Entity>,
    pub levels: u32,
    pub since: Duration,
}

/// Units of one match, as indices into the waiting list.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Lineup {
    pub size: usize,
    /// Solo matches use only the first list.
    pub teams: [Vec<usize>; 2],
}

/// Spread units over two sides. The largest go first, each to the smaller side,
/// and to the weaker one if both are equal. What does not fit stays out.
fn split(units: &[(usize, &Unit)], team_size: usize) -> [Vec<usize>; 2] {
    let mut order: Vec<_> = units.to_vec();
    order.sort_by_key(|(_, unit)| std::cmp::Reverse((unit.members.len(), unit.levels)));
    let mut teams = [Vec::new(), Vec::new()];
    let mut sums = [(0, 0); 2];
    for (index, unit) in order {
        let side = usize::from(sums[1] < sums[0]);
        if sums[side].0 + unit.members.len() <= team_size {
            sums[side].0 += unit.members.len();
            sums[side].1 += unit.levels;
            teams[side].push(index);
        }
    }
    teams
}

fn count(teams: &[Vec<usize>; 2], units: &[Unit]) -> [usize; 2] {
    [0, 1].map(|side: usize| teams[side].iter().map(|&unit| units[unit].members.len()).sum())
}

/// Matches of the battle arena once its registration has ended. `free` tells
/// which maps are empty. Whoever is left over finds no match.
pub(super) fn battles(units: &[Unit], mut free: [bool; 3]) -> Vec<Lineup> {
    let mut waiting: Vec<usize> =
        units.iter().enumerate().filter(|(_, unit)| matches!(unit.game, Game::Battle(_))).map(|(i, _)| i).collect();
    let mut found = Vec::new();
    loop {
        let players: usize = waiting.iter().map(|&i| units[i].members.len()).sum();
        let fits = |size: &usize| players <= 2 * BATTLE[*size].team_size;
        let open = || (0..BATTLE.len()).filter(|&size| free[size]);
        let Some(size) = open().find(fits).or_else(|| open().last()) else { return found };
        let candidates: Vec<_> = waiting.iter().map(|&i| (i, &units[i])).collect();
        let teams = split(&candidates, BATTLE[size].team_size);
        if teams.iter().any(Vec::is_empty) {
            return found;
        }
        waiting.retain(|i| !teams.iter().flatten().any(|taken| taken == i));
        free[size] = false;
        found.push(Lineup { size, teams });
    }
}

/// The next survival match of this game, if there are enough players. The
/// longest waiting go first. A match that is not full starts after `patience`.
pub(super) fn survival(units: &[Unit], game: Game, now: Duration, patience: Duration) -> Option<Lineup> {
    let (_, matching) = game.wire()?;
    let size = usize::from(matching);
    let map = game.map(size);
    let mut waiting: Vec<_> = units.iter().enumerate().filter(|(_, unit)| unit.game == game).collect();
    waiting.sort_by_key(|(_, unit)| unit.since);
    let waited = now.saturating_sub(waiting.first()?.1.since) >= patience;
    if game.is_solo() {
        waiting.truncate(map.solo_size());
        let enough = waiting.len() == map.solo_size() || (waited && waiting.len() >= 2 * game.target());
        return enough.then(|| Lineup { size, teams: [waiting.iter().map(|(i, _)| *i).collect(), Vec::new()] });
    }
    let teams = split(&waiting, map.team_size);
    let [red, blue] = count(&teams, units);
    let full = red == map.team_size && blue == map.team_size;
    let fair = red > 0 && blue > 0 && red.abs_diff(blue) <= 1;
    (full || (waited && fair)).then_some(Lineup { size, teams })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(game: Game, sizes: &[usize]) -> Vec<Unit> {
        let unit = |(at, &size): (usize, &usize)| Unit {
            game,
            members: vec![Entity::PLACEHOLDER; size],
            levels: 0,
            since: Duration::from_secs(at as u64),
        };
        sizes.iter().enumerate().map(unit).collect()
    }

    const RANDOM: Game = Game::Battle(ArenaType::Random);

    #[test]
    fn the_battle_map_grows_with_the_number_of_players() {
        for (players, size, teams) in [(2, 0, [1, 1]), (5, 0, [3, 2]), (16, 0, [8, 8]), (17, 1, [9, 8]), (40, 2, [20, 20])] {
            let units = units(RANDOM, &vec![1; players]);
            let found = battles(&units, [true; 3]);
            assert_eq!(found.len(), 1);
            assert_eq!((found[0].size, count(&found[0].teams, &units)), (size, teams), "{players}");
        }
        assert!(battles(&units(RANDOM, &[1]), [true; 3]).is_empty());
        assert!(battles(&units(RANDOM, &[1, 1]), [false; 3]).is_empty(), "every map is in use");
        assert!(battles(&[], [true; 3]).is_empty());
    }

    #[test]
    fn too_many_players_fill_several_maps() {
        let units = units(RANDOM, &[1; 80]);
        let found = battles(&units, [true; 3]);
        assert_eq!(found.iter().map(|lineup| lineup.size).collect::<Vec<_>>(), [2, 0]);
        let mut players: Vec<_> = found.iter().flat_map(|lineup| lineup.teams.iter().flatten()).collect();
        players.sort();
        players.dedup();
        assert_eq!(players.len(), 80, "nobody is in two teams");
    }

    #[test]
    fn a_party_stays_together() {
        let units = units(Game::Battle(ArenaType::Party), &[4, 8, 4]);
        let found = battles(&units, [true; 3]);
        assert_eq!(found[0].teams, [vec![1], vec![0, 2]]);
        assert_eq!(count(&found[0].teams, &units), [8, 8]);
    }

    #[test]
    fn stronger_players_are_spread_over_both_teams() {
        let mut units = units(RANDOM, &[1; 4]);
        for (unit, level) in units.iter_mut().zip([100, 90, 20, 10]) {
            unit.levels = level;
        }
        let teams = &battles(&units, [true; 3])[0].teams;
        assert_eq!(*teams, [vec![0, 3], vec![1, 2]]);
    }

    #[test]
    fn a_survival_match_starts_full_or_after_waiting() {
        let patience = Duration::from_secs(120);
        let early = Duration::from_secs(60);
        let four = Game::Party(0);
        assert!(survival(&units(four, &[4, 4]), four, early, patience).is_some());
        assert!(survival(&units(four, &[4, 3]), four, early, patience).is_none());
        assert!(survival(&units(four, &[4, 3]), four, patience, patience).is_some());
        assert!(survival(&units(four, &[4, 2]), four, patience, patience).is_none(), "one side is much larger");
        assert!(survival(&units(four, &[4]), four, patience, patience).is_none());
        let big = Game::Party(2);
        assert!(survival(&units(big, &[8, 8, 8, 8]), big, early, patience).is_some());
        for (matching, least) in [(0, 2), (1, 4), (2, 8)] {
            let solo = Game::Solo(matching);
            assert!(survival(&units(solo, &vec![1; least - 1]), solo, patience, patience).is_none());
            assert!(survival(&units(solo, &vec![1; least]), solo, early, patience).is_none());
            let found = survival(&units(solo, &vec![1; least]), solo, patience, patience).unwrap();
            assert_eq!((found.size, found.teams[0].len()), (usize::from(matching), least));
        }
        let solo = Game::Solo(0);
        assert_eq!(survival(&units(solo, &[1; 20]), solo, early, patience).unwrap().teams[0].len(), 8);
        assert!(survival(&units(solo, &[1; 8]), four, patience, patience).is_none());
    }

    #[test]
    fn only_known_survival_games_exist() {
        assert_eq!(Game::survival(PARTY, 2), Some(Game::Party(2)));
        assert_eq!(Game::survival(SOLO, 0), Some(Game::Solo(0)));
        assert!([(0, 3), (2, 0), (255, 255)].into_iter().all(|(kind, matching)| Game::survival(kind, matching).is_none()));
        assert!(Game::Party(1).same_map(1, Game::Solo(1), 1));
        assert!(!RANDOM.same_map(1, Game::Solo(1), 1));
    }
}
