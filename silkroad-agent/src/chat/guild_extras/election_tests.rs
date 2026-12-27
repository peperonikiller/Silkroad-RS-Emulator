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
        .map(|id| (id, Person { name: format!("P{id}"), contribution: 0, title: String::new(), role: 0 }))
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

/// Replaces the answer of the running transfer.
fn crowned(app: &mut App, answer: Crowned) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    tx.send(answer).unwrap();
    let mut queue = app.world_mut().resource_mut::<Queue>();
    let closing = queue.elections.get_mut(&9).unwrap().closing.as_mut().unwrap();
    assert_eq!(closing.member, 2);
    assert!(matches!(closing.state, Transfer::Running(_)));
    closing.state = Transfer::Running(rx);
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
    opened(&mut app, one, Ok(Roll::of(&[1, 2, 3])));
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

    // Both votes went to the same member. The result is told once it is stored.
    app.world_mut().resource_mut::<Time>().advance_by(DURATION);
    app.update();
    for peer in [&one_peer, &two_peer, &three_peer] {
        while peer.sent().is_some() {}
    }
    ask(&mut app, one, vote(0));
    assert_eq!(code(&received::<VoteReply>(&one_peer)[0].result), NO_VOTE, "too late");
    crowned(&mut app, Crowned::Done);
    let elected = ElectionChange::Ended { key: 1, verdict: Verdict::Elected { member: 2 } };
    assert_eq!((changes(&one_peer), changes(&three_peer)), (vec![elected], vec![elected]));
    assert!(app.world().resource::<Queue>().elections.is_empty());
    let _ = three;
}

#[test]
fn a_vote_without_a_majority_or_a_winner_who_left_is_cancelled() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (_two, two_peer), _three] = members(&mut app);
    opened(&mut app, one, Err(NO_ELECTION));
    assert_eq!(code(&received::<ElectionReply>(&one_peer)[0].result), NO_ELECTION);
    assert!(two_peer.sent().is_none());
    let cancelled = |key| ElectionChange::Ended { key, verdict: Verdict::Cancelled };

    opened(&mut app, one, Ok(Roll::of(&[1, 2, 3])));
    wait(&mut app, DURATION);
    assert_eq!(changes(&two_peer).last(), Some(&cancelled(1)));

    // The winner is not in the guild any more.
    opened(&mut app, one, Ok(Roll::of(&[1, 2, 3])));
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.elections.get_mut(&9).unwrap().votes = [(1, 1), (2, 1)].into();
    wait(&mut app, DURATION);
    crowned(&mut app, Crowned::Refused);
    assert_eq!(changes(&two_peer).last(), Some(&cancelled(2)));
    assert!(app.world().resource::<Queue>().elections.is_empty());
}

#[test]
fn an_open_storage_delays_a_decided_vote_but_never_cancels_it() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (_two, two_peer), _three] = members(&mut app);
    opened(&mut app, one, Ok(Roll::of(&[1, 2, 3])));
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.elections.get_mut(&9).unwrap().votes = [(1, 1), (2, 1)].into();
    wait(&mut app, DURATION);
    for peer in [&one_peer, &two_peer] {
        while peer.sent().is_some() {}
    }
    // The old master keeps the room open for the whole lease of five minutes.
    for _ in 0..60 {
        crowned(&mut app, Crowned::Waiting);
        wait(&mut app, RETRY / 2);
        let queue = app.world().resource::<Queue>();
        assert!(queue.votes(9), "guild commands stay closed");
        assert!(matches!(queue.elections[&9].closing.as_ref().unwrap().state, Transfer::At(_)));
        ask(&mut app, one, ElectionRequest { npc: MANAGER });
        assert_eq!(code(&received::<ElectionReply>(&one_peer)[0].result), NO_ELECTION);
        wait(&mut app, RETRY / 2);
    }
    // A broken connection leaves the result open as well.
    let (tx, rx) = tokio::sync::oneshot::channel::<Crowned>();
    drop(tx);
    let mut queue = app.world_mut().resource_mut::<Queue>();
    queue.elections.get_mut(&9).unwrap().closing.as_mut().unwrap().state = Transfer::Running(rx);
    app.update();
    wait(&mut app, RETRY);
    assert!(changes(&two_peer).is_empty(), "no result was told so far");
    crowned(&mut app, Crowned::Done);
    let elected = ElectionChange::Ended { key: 1, verdict: Verdict::Elected { member: 2 } };
    assert_eq!(changes(&two_peer), [elected]);
}

#[test]
fn a_decided_vote_goes_on_after_a_restart() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let _members = members(&mut app);
    app.update();
    assert!(!matches!(app.world().resource::<Openings>().resume, Resume::Finished));
    let read = |app: &mut App, answer| {
        let (tx, rx) = tokio::sync::oneshot::channel();
        assert!(tx.send(answer).is_ok());
        app.world_mut().resource_mut::<Openings>().resume = Resume::Reading(rx);
        app.update();
    };
    read(&mut app, None);
    assert!(matches!(app.world().resource::<Openings>().resume, Resume::At(_)), "reads again after an error");
    read(&mut app, Some(vec![(9, 2, vec![1, 2, 3])]));
    assert!(matches!(app.world().resource::<Openings>().resume, Resume::Finished));
    assert!(app.world().resource::<Queue>().votes(9));
    crowned(&mut app, Crowned::Done);
    assert!(app.world().resource::<Queue>().elections.is_empty());
}

#[test]
fn a_client_with_another_roster_never_hears_of_the_vote() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (_two, two_peer), _three] = members(&mut app);
    // Member 4 joined, and no client knows that yet.
    opened(&mut app, one, Ok(Roll::of(&[1, 2, 3, 4])));
    assert!(changes(&one_peer).is_empty() && changes(&two_peer).is_empty());
    ask(&mut app, one, BallotRequest { key: 1 });
    assert_eq!(received::<BallotReply>(&one_peer), [BallotReply::Failure { error: NO_VOTE }]);
}

#[test]
fn sixty_percent_of_the_votes_decide() {
    let mut election = Election::new(1, Roll::of(&[5, 6, 7, 8, 9]), Duration::ZERO);
    assert_eq!(election.winner(), None, "nobody voted");
    for (voter, to, winner) in [(5, 2, Some(7)), (6, 1, None), (7, 2, Some(7)), (8, 1, None), (9, 2, Some(7))] {
        assert!(election.vote(voter, to).is_some());
        assert_eq!(election.winner(), winner);
    }
    assert!(election.vote(10, 2).is_none(), "joined later");
}

#[test]
fn absent_members_have_no_say_and_a_returning_master_ends_the_vote() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let [(one, one_peer), (two, two_peer), (three, _)] = members(&mut app);
    // 3 is the master and offline. 1 was away for too long and is back.
    app.world_mut().entity_mut(three).despawn();
    opened(&mut app, two, Ok(Roll { people: vec![1, 2, 3], seats: vec![2], voters: vec![2], master: Some(3) }));
    assert_eq!(changes(&one_peer).len(), 1, "every client hears of the vote");
    received::<ElectionReply>(&two_peer);
    for (player, key) in [(two, 1), (one, 1)] {
        ask(&mut app, player, BallotRequest { key });
    }
    let candidates = vec![Candidate { member: 2, votes: 0 }];
    assert_eq!(received::<BallotReply>(&two_peer), [BallotReply::Success { key: 1, remaining_ms: 600_000, candidates }]);
    assert_eq!(received::<BallotReply>(&one_peer), [BallotReply::Failure { error: NO_VOTE }]);
    ask(&mut app, one, VoteRequest { npc: MANAGER, key: 1, candidate: 0 });
    assert_eq!(code(&received::<VoteReply>(&one_peer)[0].result), NO_VOTE);

    let _master = master(&mut app, 3, 9, 0.0);
    app.update();
    assert_eq!(changes(&two_peer).last(), Some(&ElectionChange::Ended { key: 1, verdict: Verdict::Cancelled }));
    assert!(app.world().resource::<Queue>().elections.is_empty());
}
