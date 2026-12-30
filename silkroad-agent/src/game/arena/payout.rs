//! Coins and experience of a finished match.
use super::matches::Outcome;
use super::teams::{Game, Rule};
use silkroad_protocol::battle_arena::ArenaType;

pub(super) const ARENA_COIN: &str = "ITEM_ETC_ARENA_COIN";
pub(super) const PARTY_COIN: &str = "ITEM_ETC_SURVIVAL_ARENA_PARTY_COIN";
pub(super) const SOLO_COIN: &str = "ITEM_ETC_SURVIVAL_ARENA_SOLO_COIN";

fn by_outcome<T>(outcome: Outcome, [win, draw, loss]: [T; 3]) -> T {
    match outcome {
        Outcome::Win => win,
        Outcome::Draw => draw,
        Outcome::Loss => loss,
    }
}

/// The survival amounts stand in `refsurvivalpvprewards.txt`, the same for all
/// sizes. It has no draw for the last man standing, so that counts like a loss.
/// The battle arena has no amounts in the client. Players of the official game
/// reported these in 2010, and SRO Codex has the same.
pub(super) fn coins(game: Game, outcome: Outcome) -> Option<(&'static str, u8)> {
    let (code, amounts) = match game {
        Game::Party(_) => (PARTY_COIN, [10, 5, 3]),
        Game::Solo(_) => (SOLO_COIN, [10, 3, 3]),
        Game::STYRIA | Game::Capture => return None,
        Game::Battle(ArenaType::Guild | ArenaType::Job, _) => (ARENA_COIN, [7, 2, 2]),
        Game::Battle(..) => (ARENA_COIN, [5, 1, 1]),
    };
    Some((code, by_outcome(outcome, amounts)))
}

/// `BATTLE_ARENA_REWARD_*` in `gameworldconfigdata.txt`. SRO Codex reads them as
/// kills of an ordinary monster of the own level.
pub(super) fn kills(game: Game, size: usize, outcome: Outcome) -> f32 {
    let score = [[15., 5., 3.], [20., 7., 3.], [25., 8., 4.]];
    let flag = [[20., 7., 3.], [25., 8., 4.], [30., 10., 5.]];
    let table = match game {
        Game::Battle(_, Rule::Score) => score,
        Game::Battle(_, Rule::Flag) => flag,
        _ => return 0.,
    };
    table.get(size).map_or(0., |row| by_outcome(outcome, *row))
}

#[test]
fn coins_and_experience_follow_the_tables() {
    let random = |rule| Game::Battle(ArenaType::Random, rule);
    assert_eq!(coins(random(Rule::Flag), Outcome::Win), Some((ARENA_COIN, 5)));
    assert_eq!(coins(Game::Battle(ArenaType::Job, Rule::Score), Outcome::Loss), Some((ARENA_COIN, 2)));
    assert_eq!(coins(Game::Party(2), Outcome::Draw), Some((PARTY_COIN, 5)));
    assert_eq!(coins(Game::Solo(0), Outcome::Win), Some((SOLO_COIN, 10)));
    assert_eq!([Game::STYRIA, Game::Capture].map(|game| coins(game, Outcome::Win)), [None, None]);
    assert_eq!(kills(random(Rule::Score), 0, Outcome::Win), 15.);
    assert_eq!(kills(random(Rule::Flag), 2, Outcome::Draw), 10.);
    assert_eq!([Game::STYRIA, Game::Capture, Game::Party(1)].map(|game| kills(game, 1, Outcome::Win)), [0.; 3]);
}
