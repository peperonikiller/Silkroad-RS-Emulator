use super::super::super::fixture::received;
use super::super::sheet::{Person, Sheet};
use super::super::tests::{app, ask, master, MANAGER};
use super::*;
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

/// Three members at the manager who know each other's roster.
fn members(app: &mut App) -> [(Entity, DetachedPeer); 3] {
    let people: BTreeMap<u32, Person> = [1, 2, 3]
        .map(|id| (id, Person { name: format!("P{id}"), contribution: 0, title: String::new() }))
        .into();
    [1, 2, 3].map(|id| {
        let member = master(app, id, 9, 0.0);
        let sheet = Sheet { guild: 9, people: people.clone(), ..default() };
        app.world_mut().resource_mut::<Queue>().remember_sheet(member.0, sheet);
        member
    })
}

/// Replaces the answer of the database.
fn opened(app: &mut App, player: Entity, answer: Opened) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    tx.send(answer).unwrap();
    app.world_mut().resource_mut::<Openings>().waiting = vec![(player, 9, rx)];
    app.update();
}

fn wait(app: &mut App, time: Duration) {
    app.world_mut().resource_mut::<Time>().advance_by(time);
    app.update();
}

fn changes(peer: &DetachedPeer) -> Vec<ElectionChange> {
    received(peer)
}

fn code(result: &GuildAck) -> u16 {
    match result {
        GuildAck::Failure { error } => *error,
        GuildAck::Success => 0,
    }
}

#[test]
fn a_vote_runs_from_the_start_to_the_stored_result() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (two, two_peer), (three, three_peer)] = members(&mut app);
    ask(&mut app, one, ElectionRequest { npc: MANAGER + 1 });
    assert_eq!(code(&received::<ElectionReply>(&one_peer)[0].result), TOO_FAR);
    ask(&mut app, one, ElectionRequest { npc: MANAGER });
    assert_eq!(app.world().resource::<Openings>().waiting.len(), 1);
    ask(&mut app, two, ElectionRequest { npc: MANAGER });
    assert_eq!(code(&received::<ElectionReply>(&two_peer)[0].result), NO_ELECTION, "one at a time");
    opened(&mut app, one, Ok(vec![1, 2, 3]));
    let started = [ElectionChange::Started { key: 1, kind: MASTER_VOTE, remaining_ms: 600_000 }];
    assert_eq!(code(&received::<ElectionReply>(&one_peer)[0].result), 0);
    assert_eq!((changes(&two_peer), changes(&three_peer)), (started.to_vec(), started.to_vec()));

    // Only a member with the window open can vote.
    let vote = |candidate| VoteRequest { npc: MANAGER, key: 1, candidate };
    ask(&mut app, two, vote(1));
    assert_eq!(code(&received::<VoteReply>(&two_peer)[0].result), NO_VOTE);
    ask(&mut app, two, BallotRequest { key: 2 });
    assert_eq!(received::<BallotReply>(&two_peer), [BallotReply::Failure { error: NO_VOTE }]);
    for (player, peer) in [(one, &one_peer), (two, &two_peer)] {
        ask(&mut app, player, BallotRequest { key: 1 });
        let candidates = [1, 2, 3].map(|member| Candidate { member, votes: 0 }).to_vec();
        let success = BallotReply::Success { key: 1, remaining_ms: 600_000, candidates };
        assert_eq!(received::<BallotReply>(peer), [success]);
    }
    ask(&mut app, two, vote(3));
    assert_eq!(code(&received::<VoteReply>(&two_peer)[0].result), NO_VOTE, "no such candidate");

    // A changed vote moves, a repeated one tells nobody.
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(9));
    for (player, candidate, change) in [
        (one, 1, Some((NO_CANDIDATE, 1))),
        (two, 0, Some((NO_CANDIDATE, 1))),
        (two, 1, Some((0, 2))),
        (two, 1, None),
    ] {
        ask(&mut app, player, vote(candidate));
        let expected: Vec<_> = change
            .map(|(from, votes)| ElectionChange::Voted { key: 1, from, to: candidate, votes })
            .into_iter()
            .collect();
        assert_eq!((changes(&one_peer), changes(&two_peer)), (expected.clone(), expected));
    }
    assert!(changes(&three_peer).is_empty(), "the window is closed");

    wait(&mut app, Duration::from_secs(51));
    let minutes = [ElectionChange::Remaining { key: 1, remaining_ms: 540_000 }];
    assert_eq!((changes(&one_peer), changes(&three_peer)), (minutes.to_vec(), vec![]));

    // Two of three is more than half. The result is told once it is stored.
    app.world_mut().resource_mut::<Time>().advance_by(DURATION);
    app.update();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut queue = app.world_mut().resource_mut::<Queue>();
    let closing = &mut queue.elections.get_mut(&9).unwrap().closing;
    assert_eq!(closing.as_ref().unwrap().0, 2);
    *closing = Some((2, rx));
    for peer in [&one_peer, &two_peer, &three_peer] {
        while peer.sent().is_some() {}
    }
    ask(&mut app, one, vote(0));
    assert_eq!(code(&received::<VoteReply>(&one_peer)[0].result), NO_VOTE, "too late");
    tx.send(true).unwrap();
    app.update();
    let elected = ElectionChange::Ended { key: 1, verdict: Verdict::Elected { member: 2 } };
    assert_eq!((changes(&one_peer), changes(&three_peer)), (vec![elected], vec![elected]));
    assert!(app.world().resource::<Queue>().elections.is_empty());
    let _ = three;
}

#[test]
fn a_vote_without_a_majority_or_without_the_database_is_cancelled() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (_two, two_peer), _three] = members(&mut app);
    opened(&mut app, one, Err(NO_ELECTION));
    assert_eq!(code(&received::<ElectionReply>(&one_peer)[0].result), NO_ELECTION);
    assert!(two_peer.sent().is_none());
    let cancelled = |key| ElectionChange::Ended { key, verdict: Verdict::Cancelled };

    opened(&mut app, one, Ok(vec![1, 2, 3]));
    wait(&mut app, DURATION);
    assert_eq!(changes(&two_peer).last(), Some(&cancelled(1)));

    // A winner that cannot be stored does not win.
    opened(&mut app, one, Ok(vec![1, 2, 3]));
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.elections.get_mut(&9).unwrap().votes = [(1, 1), (2, 1)].into();
    wait(&mut app, DURATION);
    let started = std::time::Instant::now();
    while !app.world().resource::<Queue>().elections.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
    assert_eq!(changes(&two_peer).last(), Some(&cancelled(2)));
}

#[test]
fn a_client_with_another_roster_never_hears_of_the_vote() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (_two, two_peer), _three] = members(&mut app);
    // Member 4 joined, and no client knows that yet.
    opened(&mut app, one, Ok(vec![1, 2, 3, 4]));
    assert!(changes(&one_peer).is_empty() && changes(&two_peer).is_empty());
    ask(&mut app, one, BallotRequest { key: 1 });
    assert_eq!(received::<BallotReply>(&one_peer), [BallotReply::Failure { error: NO_VOTE }]);
}

#[test]
fn more_than_half_of_all_members_decide() {
    let mut election = Election::new(1, vec![5, 6, 7, 8], Duration::ZERO);
    assert_eq!(election.winner(), None);
    for voter in [5, 6] {
        assert!(election.vote(voter, 2).is_some());
    }
    assert_eq!(election.winner(), None, "two of four");
    assert!(election.vote(9, 2).is_none(), "joined later");
    election.vote(7, 2);
    assert_eq!(election.winner(), Some(7));
}
