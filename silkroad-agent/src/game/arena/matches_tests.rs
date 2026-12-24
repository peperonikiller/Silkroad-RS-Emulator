use super::*;
use silkroad_protocol::battle_arena::ArenaType;

const FIGHT: Duration = Duration::from_secs(300);
const RANDOM: Game = Game::Battle(ArenaType::Random);

struct Play {
    game: Match,
    now: Duration,
    players: Vec<Entity>,
}

impl Play {
    /// Everybody has entered and loaded, and the fight has begun.
    fn fighting(game: Game, sizes: [usize; 2]) -> Self {
        let mut play = Self::called(game, sizes);
        play.wait(CALL);
        play.load();
        play.wait(WAITING);
        assert!(play.game.is_fighting());
        play
    }

    fn called(game: Game, sizes: [usize; 2]) -> Self {
        let mut world = bevy::prelude::World::new();
        let players: Vec<_> = (0..sizes[0] + sizes[1]).map(|_| world.spawn_empty().id()).collect();
        let members: Vec<_> = (1..).zip(&players).map(|(id, &p)| Member::new(p, id as i32, id, id, format!("p{id}"))).collect();
        let (red, blue) = members.split_at(sizes[0]);
        let game = Match::new(1, game, 0, [red.to_vec(), blue.to_vec()], FIGHT, Duration::ZERO, &mut Vec::new());
        Self { game, now: Duration::ZERO, players }
    }

    fn wait(&mut self, time: Duration) -> (bool, Vec<Act>) {
        self.now += time;
        let mut acts = Vec::new();
        (self.game.step(self.now, &mut acts), acts)
    }

    fn load(&mut self) {
        for player in self.players.clone() {
            self.game.arrived(player, self.now, &mut Vec::new());
        }
    }

    fn kill(&mut self, victim: usize, killer: usize) -> Vec<Act> {
        let mut acts = Vec::new();
        self.game.fell(self.players[victim], Some(self.players[killer]), self.now, &mut acts);
        acts
    }

    fn leave(&mut self, player: usize) -> Vec<Act> {
        let mut acts = Vec::new();
        self.game.drop_out(self.players[player], &mut acts);
        acts
    }

    fn results(&self, acts: &[Act]) -> Vec<(usize, Outcome, [u8; 2], u8)> {
        let index = |player| self.players.iter().position(|p| *p == player).unwrap();
        acts.iter()
            .filter_map(|act| match act {
                Act::Finished { member, outcome, rounds, place, .. } => Some((index(member.player), *outcome, *rounds, *place)),
                _ => None,
            })
            .collect()
    }
}

fn count(acts: &[Act], test: impl Fn(&Act) -> bool) -> usize {
    acts.iter().filter(|act| test(act)).count()
}

#[test]
fn a_battle_runs_from_the_call_to_the_way_home() {
    let mut play = Play::called(RANDOM, [1, 1]);
    assert_eq!(count(&play.wait(CALL).1, |act| matches!(act, Act::Enter { .. })), 2);
    play.load();
    play.wait(WAITING);
    let gained = play.kill(1, 0);
    let points = BattleArenaEvent::Notice(BattleArenaNotice::PointsGained { points: 6 });
    assert!(gained.contains(&Act::Battle(play.players[0], points)));
    let score = gained.iter().find_map(|act| match act {
        Act::Battle(_, BattleArenaEvent::Notice(BattleArenaNotice::Score { blue, red, rows })) => Some((*blue, *red, rows.clone())),
        _ => None,
    });
    let (blue, red, rows) = score.unwrap();
    assert_eq!((blue, red, rows[0].team, rows[0].score), (0, 6, 1, 6));
    // The dead player comes back once and can be killed again.
    assert!(play.kill(1, 0).is_empty(), "one death counts once");
    assert_eq!(count(&play.wait(REVIVAL).1, |act| matches!(act, Act::Restart { .. })), 1);
    assert_eq!(count(&play.wait(Duration::ZERO).1, |act| matches!(act, Act::Restart { .. })), 0);
    let (running, acts) = play.wait(FIGHT);
    assert!(running && !play.game.is_fighting());
    assert_eq!(play.results(&acts).iter().map(|r| r.1).collect::<Vec<_>>(), [Outcome::Win, Outcome::Loss]);
    let (running, acts) = play.wait(RESULT);
    assert_eq!((running, count(&acts, |act| matches!(act, Act::Home(_)))), (false, 2));
}

#[test]
fn only_kills_of_the_other_team_during_the_fight_score() {
    let mut play = Play::fighting(RANDOM, [2, 1]);
    play.kill(1, 0);
    play.kill(0, 0);
    let players = play.players.clone();
    play.game.fell(players[2], None, play.now, &mut Vec::new());
    assert_eq!(play.game.scores(), [0, 0]);
    let (_, acts) = play.wait(FIGHT);
    assert!(play.results(&acts).iter().all(|result| result.1 == Outcome::Draw));
    play.kill(2, 0);
    assert_eq!(play.game.scores(), [0, 0], "the match is over");
}

#[test]
fn whoever_leaves_a_running_match_loses_and_the_others_win() {
    for game in [RANDOM, Game::Party(0), Game::Solo(0)] {
        let sizes = if game.is_solo() { [2, 0] } else { [1, 1] };
        let mut play = Play::fighting(game, sizes);
        let acts = play.leave(1);
        assert_eq!(play.results(&acts)[0].1, Outcome::Loss);
        assert!(play.leave(1).is_empty(), "nobody leaves twice");
        let (_, acts) = play.wait(Duration::ZERO);
        assert_eq!(play.results(&acts).iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), [(0, Outcome::Win)], "{game:?}");
    }
}

#[test]
fn a_match_without_opponents_is_called_off() {
    let mut play = Play::called(RANDOM, [1, 1]);
    assert!(play.leave(1).is_empty(), "nothing has been lost yet");
    let (running, acts) = play.wait(Duration::ZERO);
    assert_eq!((running, acts), (false, vec![Act::CalledOff(play.players[0])]));
    let mut play = Play::called(Game::Solo(1), [3, 0]);
    play.wait(CALL);
    play.leave(0);
    let (running, acts) = play.wait(Duration::ZERO);
    assert_eq!((running, count(&acts, |act| matches!(act, Act::Home(_)))), (false, 2));
    assert!(play.results(&acts).is_empty());
}

#[test]
fn parties_play_the_best_of_three_rounds() {
    let mut play = Play::fighting(Game::Party(0), [2, 2]);
    play.kill(2, 0);
    assert!(play.wait(REVIVAL).1.is_empty(), "nobody comes back during a round");
    play.kill(3, 0);
    let (_, acts) = play.wait(Duration::ZERO);
    assert_eq!(count(&acts, |act| matches!(act, Act::Survival(_, SurvivalEvent::RoundWinner { team: 0 }))), 4);
    assert!(!play.game.is_fighting());
    assert_eq!(count(&play.wait(RESULT).1, |act| matches!(act, Act::Restart { .. })), 4);
    play.load();
    play.wait(WAITING);
    // The time decides the second round by the number of survivors.
    play.kill(3, 0);
    let (_, acts) = play.wait(FIGHT);
    let results = play.results(&acts);
    assert_eq!(results[0], (0, Outcome::Win, [2, 0], 1));
    assert_eq!((results[2].1, results[3].1), (Outcome::Loss, Outcome::Loss));
}

#[test]
fn equal_survivors_give_nobody_the_round() {
    let mut play = Play::fighting(Game::Party(0), [1, 1]);
    for round in 1..=3 {
        let (_, acts) = play.wait(FIGHT);
        let nobody = SurvivalEvent::RoundWinner { team: SurvivalEvent::NOBODY };
        assert_eq!(count(&acts, |act| matches!(act, Act::Survival(_, event) if *event == nobody)), 2);
        if round == 3 {
            assert!(play.results(&acts).iter().all(|r| r.1 == Outcome::Draw && r.2 == [0, 0]));
        } else {
            play.wait(RESULT);
            play.load();
            play.wait(WAITING);
        }
    }
}

#[test]
fn the_last_ones_standing_win_a_solo_match() {
    let mut play = Play::fighting(Game::Solo(1), [4, 0]);
    let acts = play.kill(3, 0);
    let place = |acts: &[Act], to: Entity| {
        acts.iter().find_map(|act| match act {
            Act::Survival(player, SurvivalEvent::Fallen { rank, .. }) if *player == to => Some(*rank),
            _ => None,
        })
    };
    assert_eq!(place(&acts, play.players[3]), Some(Some(4)));
    assert_eq!(place(&acts, play.players[0]), Some(None), "others hear only the name");
    assert!(play.wait(Duration::ZERO).1.is_empty());
    play.kill(2, 0);
    let (_, acts) = play.wait(Duration::ZERO);
    let results: Vec<_> = play.results(&acts).iter().map(|r| (r.1, r.3)).collect();
    assert_eq!(results, [(Outcome::Win, 1), (Outcome::Win, 1), (Outcome::Loss, 0), (Outcome::Loss, 0)]);
}

#[test]
fn time_ends_a_solo_match_without_a_winner() {
    let mut play = Play::fighting(Game::Solo(0), [3, 0]);
    play.kill(2, 0);
    let (_, acts) = play.wait(FIGHT);
    let results: Vec<_> = play.results(&acts).iter().map(|r| r.1).collect();
    assert_eq!(results, [Outcome::Draw, Outcome::Draw, Outcome::Loss]);
}

#[test]
fn a_death_before_the_fight_costs_nothing() {
    let mut play = Play::called(Game::Party(0), [1, 1]);
    play.wait(CALL);
    play.load();
    assert_eq!(count(&play.kill(1, 0), |act| matches!(act, Act::Restart { .. })), 1);
    play.wait(WAITING);
    assert!(play.wait(Duration::ZERO).1.is_empty() && play.game.is_fighting());
}

#[test]
fn a_death_during_the_call_does_not_count_in_the_match() {
    for game in [RANDOM, Game::Party(0), Game::Solo(0)] {
        let sizes = if game.is_solo() { [2, 0] } else { [1, 1] };
        let mut play = Play::called(game, sizes);
        assert!(play.kill(1, 0).is_empty());
        // Revived in town before the teleport.
        play.wait(CALL);
        play.load();
        play.wait(WAITING);
        let (running, acts) = play.wait(Duration::ZERO);
        assert!(running && play.game.is_fighting() && acts.is_empty(), "{game:?}");
        assert!(play.game.members.iter().all(|member| member.alive));
    }
}

#[test]
fn a_late_client_still_gets_its_timer() {
    let mut play = Play::called(RANDOM, [1, 1]);
    play.wait(CALL);
    play.wait(WAITING);
    play.now += Duration::from_secs(10);
    let mut acts = Vec::new();
    play.game.arrived(play.players[1], play.now, &mut acts);
    let state = BattleArenaNotice::State { total_ms: 300_000, elapsed_ms: 10_000, kind: ArenaType::Random, team: 1 };
    assert_eq!(acts[0], Act::Battle(play.players[1], BattleArenaEvent::Notice(state)));
}
