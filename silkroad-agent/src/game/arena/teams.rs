//! Who fights whom: from the waiting list to two teams or one solo field.
use super::maps::{Map, BATTLE, CAVE, FLAG, SURVIVAL};
use bevy::prelude::Entity;
use silkroad_protocol::battle_arena::{ArenaType, REGISTER_FLAG, REGISTER_SCORE, RULE_FLAG, RULE_SCORE};
use silkroad_protocol::survival_arena::{PARTY, SOLO};
use std::time::Duration;

/// What the battle arena is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    Score,
    Flag,
    Styria,
}

impl Rule {
    pub(super) const ALL: [Self; 2] = [Self::Score, Self::Flag];

    pub(super) fn of(number: u8) -> Option<Self> {
        match number {
            silkroad_protocol::battle_arena::REGISTER_STYRIA => Some(Self::Styria),
            REGISTER_SCORE => Some(Self::Score),
            REGISTER_FLAG => Some(Self::Flag),
            _ => None,
        }
    }

    pub(super) fn mask(self) -> u16 {
        match self {
            Self::Styria => silkroad_protocol::battle_arena::RULE_STYRIA,
            Self::Score => RULE_SCORE,
            Self::Flag => RULE_FLAG,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Game {
    Battle(ArenaType, Rule),
    /// The event "Capture the Flag".
    Capture,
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
            Self::Battle(..) | Self::Capture => None,
            Self::Party(matching) => Some((PARTY, matching)),
            Self::Solo(matching) => Some((SOLO, matching)),
        }
    }

    pub(super) const STYRIA: Self = Self::Battle(ArenaType::Styria, Rule::Styria);

    pub(super) fn is_battle(self) -> bool {
        matches!(self, Self::Battle(..))
    }

    pub(super) fn has_flag(self) -> bool {
        matches!(self, Self::Battle(_, Rule::Flag) | Self::Capture)
    }

    pub(super) fn is_solo(self) -> bool {
        matches!(self, Self::Solo(_))
    }

    pub(super) fn needs_party(self) -> bool {
        matches!(self, Self::Party(_) | Self::Battle(ArenaType::Party, _))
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
            Self::Battle(_, Rule::Styria) => &super::maps::STYRIA,
            Self::Battle(_, Rule::Score) => &BATTLE[size],
            Self::Battle(_, Rule::Flag) => &FLAG[size],
            Self::Capture => &CAVE,
            Self::Party(_) | Self::Solo(_) => &SURVIVAL[size],
        }
    }

    /// Party and solo matches of one matching type share a map.
    pub(super) fn same_map(self, size: usize, other: Self, other_size: usize) -> bool {
        std::ptr::eq(self.map(size), other.map(other_size))
    }
}

/// One registration: a single player, or a party or guild with its leader first.
#[derive(Clone, Debug)]
pub(super) struct Unit {
    pub game: Game,
    pub members: Vec<Entity>,
    pub levels: u32,
    pub since: Duration,
    /// The team that a job belongs to.
    pub side: Option<usize>,
    pub guild: Option<u32>,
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

/// The two largest guilds that wait. A side never mixes guilds.
fn guilds(units: &[(usize, &Unit)], team_size: usize) -> [Vec<usize>; 2] {
    let mut order: Vec<_> = units.iter().filter(|(_, unit)| unit.members.len() <= team_size).collect();
    order.sort_by_key(|(_, unit)| std::cmp::Reverse((unit.members.len(), unit.levels)));
    [0, 1].map(|side: usize| order.get(side).map(|(index, _)| *index).into_iter().collect())
}

/// Hunters against thieves. Whoever registered first plays, and no side has
/// more than one player above the other.
fn jobs(units: &[(usize, &Unit)], team_size: usize) -> [Vec<usize>; 2] {
    let of = |side| units.iter().filter(move |(_, unit)| unit.side == Some(side)).map(|(index, _)| *index);
    let least = of(0).count().min(of(1).count());
    // Nobody plays against an empty side.
    let most = if least == 0 { 0 } else { team_size.min(least + 1) };
    [0, 1].map(|side| of(side).take(most).collect())
}

/// Matches of the battle arena once its registration has ended. All units have
/// the same type, `free` tells which maps are empty. Whoever is left over finds
/// no match.
#[cfg(test)]
fn battles(units: &[Unit], rule: Rule, free: [bool; 3]) -> Vec<Lineup> {
    limited_battles(units, rule, free, 1, usize::MAX)
}
pub(super) fn limited_battles(units: &[Unit], rule: Rule, mut free: [bool; 3], min: usize, max: usize) -> Vec<Lineup> {
    let ours = |unit: &Unit| matches!(unit.game, Game::Battle(_, own) if own == rule);
    let mut waiting: Vec<usize> = units.iter().enumerate().filter(|(_, unit)| ours(unit)).map(|(i, _)| i).collect();
    let Some(Game::Battle(kind, _)) = waiting.first().map(|&first| units[first].game) else { return Vec::new() };
    let form: fn(&[(usize, &Unit)], usize) -> [Vec<usize>; 2] = match kind {
        ArenaType::Guild => guilds,
        ArenaType::Styria => return Vec::new(),
        ArenaType::Job => jobs,
        ArenaType::Random | ArenaType::Party => split,
    };
    let room = |size: usize| Game::Battle(kind, rule).map(size).team_size.min(max);
    let mut found = Vec::new();
    loop {
        let candidates: Vec<_> = waiting.iter().map(|&i| (i, &units[i])).collect();
        // The smallest map that takes everybody, or else the largest.
        let everybody = count(&form(&candidates, usize::MAX), units);
        let needed = match kind {
            ArenaType::Random | ArenaType::Party => everybody.iter().sum::<usize>().div_ceil(2),
            _ => everybody[0].max(everybody[1]),
        };
        let open = || (0..BATTLE.len()).filter(|&size| free[size]);
        let Some(size) = open().find(|&size| needed <= room(size)).or_else(|| open().last()) else { return found };
        let teams = form(&candidates, room(size));
        if count(&teams, units).iter().any(|n| *n < min) {
            return found;
        }
        waiting.retain(|i| !teams.iter().flatten().any(|taken| taken == i));
        free[size] = false;
        found.push(Lineup { size, teams });
    }
}

/// "Players of similar levels", as the announcement of 2008 says: the closest
/// levels that fill the map. The others hear that they do not play.
#[cfg(test)]
fn capture(units: &[Unit]) -> Option<Lineup> {
    limited_capture(units, CAVE.team_size)
}
pub(super) fn limited_capture(units: &[Unit], cap: usize) -> Option<Lineup> {
    let mut waiting: Vec<_> = units
        .iter()
        .enumerate()
        .filter(|(_, unit)| unit.game == Game::Capture)
        .collect();
    waiting.sort_by_key(|(_, unit)| unit.levels);
    let size = waiting.len().min(2 * cap.min(CAVE.team_size));
    if size < 2 {
        return None;
    }
    let closest = waiting.windows(size).min_by_key(|group| group[size - 1].1.levels - group[0].1.levels)?;
    Some(Lineup { size: 0, teams: split(closest, CAVE.team_size) })
}

/// The next survival match of this game, if there are enough players. The
/// longest waiting go first. A match that is not full starts after `patience`.
#[cfg(test)]
fn survival(units: &[Unit], game: Game, now: Duration, patience: Duration) -> Option<Lineup> {
    limited_survival(units, game, now, patience, 1, usize::MAX)
}
pub(super) fn limited_survival(
    units: &[Unit],
    game: Game,
    now: Duration,
    patience: Duration,
    min: usize,
    max: usize,
) -> Option<Lineup> {
    let (_, matching) = game.wire()?;
    let size = usize::from(matching);
    let map = game.map(size);
    let mut waiting: Vec<_> = units.iter().enumerate().filter(|(_, unit)| unit.game == game).collect();
    waiting.sort_by_key(|(_, unit)| unit.since);
    let waited = now.saturating_sub(waiting.first()?.1.since) >= patience;
    if game.is_solo() {
        let capacity = map.solo_size().min(max);
        waiting.truncate(capacity);
        let enough = waiting.len() >= min.max(2 * game.target()) && (waiting.len() == capacity || waited);
        return enough.then(|| Lineup {
            size,
            teams: [waiting.iter().map(|(i, _)| *i).collect(), Vec::new()],
        });
    }
    let capacity = map.team_size.min(max);
    if capacity < min {
        return None;
    }
    let teams = split(&waiting, capacity);
    let [red, blue] = count(&teams, units);
    let full = red == capacity && blue == capacity;
    let fair = red >= min && blue >= min && red.abs_diff(blue) <= 1;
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
            side: None,
            guild: None,
        };
        sizes.iter().enumerate().map(unit).collect()
    }

    const RANDOM: Game = Game::Battle(ArenaType::Random, Rule::Score);

    #[test]
    fn the_battle_map_grows_with_the_number_of_players() {
        for (players, size, teams) in [(2, 0, [1, 1]), (5, 0, [3, 2]), (16, 0, [8, 8]), (17, 1, [9, 8]), (40, 2, [20, 20])] {
            let units = units(RANDOM, &vec![1; players]);
            let found = battles(&units, Rule::Score, [true; 3]);
            assert_eq!(found.len(), 1);
            assert_eq!((found[0].size, count(&found[0].teams, &units)), (size, teams), "{players}");
        }
        assert!(battles(&units(RANDOM, &[1]), Rule::Score, [true; 3]).is_empty());
        assert!(battles(&units(RANDOM, &[1, 1]), Rule::Score, [false; 3]).is_empty(), "every map is in use");
        assert!(battles(&[], Rule::Score, [true; 3]).is_empty());
    }

    #[test]
    fn too_many_players_fill_several_maps() {
        let units = units(RANDOM, &[1; 80]);
        let found = battles(&units, Rule::Score, [true; 3]);
        assert_eq!(found.iter().map(|lineup| lineup.size).collect::<Vec<_>>(), [2, 0]);
        let mut players: Vec<_> = found.iter().flat_map(|lineup| lineup.teams.iter().flatten()).collect();
        players.sort();
        players.dedup();
        assert_eq!(players.len(), 80, "nobody is in two teams");
    }

    #[test]
    fn a_party_stays_together() {
        let units = units(Game::Battle(ArenaType::Party, Rule::Score), &[4, 8, 4]);
        let found = battles(&units, Rule::Score, [true; 3]);
        assert_eq!(found[0].teams, [vec![1], vec![0, 2]]);
        assert_eq!(count(&found[0].teams, &units), [8, 8]);
    }

    #[test]
    fn stronger_players_are_spread_over_both_teams() {
        let mut units = units(RANDOM, &[1; 4]);
        for (unit, level) in units.iter_mut().zip([100, 90, 20, 10]) {
            unit.levels = level;
        }
        let teams = &battles(&units, Rule::Score, [true; 3])[0].teams;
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
    fn each_rule_has_its_own_matches_and_maps() {
        let mut all = units(RANDOM, &[1; 6]);
        let flag = Game::Battle(ArenaType::Random, Rule::Flag);
        all[4].game = flag;
        all[5].game = flag;
        assert_eq!(battles(&all, Rule::Flag, [true; 3])[0].teams, [vec![4], vec![5]]);
        assert_eq!(count(&battles(&all, Rule::Score, [true; 3])[0].teams, &all), [2, 2]);
        assert!(!flag.same_map(0, RANDOM, 0) && flag.same_map(0, flag, 0));
        assert!(!Game::Capture.same_map(0, flag, 0));
        assert!(battles(&all[..5], Rule::Flag, [true; 3]).is_empty(), "nobody to play against");
    }

    #[test]
    fn a_guild_is_one_side() {
        let guild = Game::Battle(ArenaType::Guild, Rule::Score);
        let all = units(guild, &[9, 16, 10]);
        let found = battles(&all, Rule::Score, [true; 3]);
        assert_eq!(found, [Lineup { size: 1, teams: [vec![1], vec![2]] }], "the third guild has no opponent");
        let small = battles(&all, Rule::Score, [true, false, false]);
        assert!(small.is_empty(), "nobody is left at home");
        assert_eq!(battles(&units(guild, &[2, 3, 2, 2]), Rule::Score, [true; 3]).len(), 2);
    }

    #[test]
    fn hunters_meet_thieves_in_almost_equal_numbers() {
        let mut all = units(Game::Battle(ArenaType::Job, Rule::Flag), &[1; 7]);
        for (index, unit) in all.iter_mut().enumerate() {
            unit.side = Some(usize::from(index >= 5));
        }
        let found = battles(&all, Rule::Flag, [true; 3]);
        assert_eq!(found, [Lineup { size: 0, teams: [vec![0, 1, 2], vec![5, 6]] }]);
        assert!(battles(&all[..5], Rule::Flag, [true; 3]).is_empty(), "only hunters");
    }

    #[test]
    fn the_flag_event_takes_the_closest_levels() {
        let mut all = units(Game::Capture, &[1; 18]);
        for (index, unit) in all.iter_mut().enumerate() {
            unit.levels = if index < 2 { 20 } else { 100 };
        }
        let found = capture(&all).unwrap();
        assert_eq!(count(&found.teams, &all), [8, 8]);
        assert!(!found.teams.iter().flatten().any(|&index| index < 2));
        assert!(capture(&all[..1]).is_none() && capture(&units(RANDOM, &[1; 4])).is_none());
        assert_eq!(count(&capture(&all[..2]).unwrap().teams, &all), [1, 1]);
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
