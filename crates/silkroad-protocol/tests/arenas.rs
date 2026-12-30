//! Exact bytes for the client functions named in `battle_arena.rs` and
//! `survival_arena.rs`.
use silkroad_protocol::battle_arena::*;
use silkroad_protocol::survival_arena::*;
use silkroad_protocol::world::{StandardNpcTargetMenu, SurvivalMenu, SurvivalMenuEntry, SurvivalMenuOpen};
use skrillax_serde::*;

fn wire(value: &impl Serialize) -> Vec<u8> {
    let mut buffer = bytes::BytesMut::new();
    value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
    buffer.to_vec()
}

fn sized(value: &(impl Serialize + ByteSize)) -> Vec<u8> {
    let bytes = wire(value);
    assert_eq!(bytes.len(), value.byte_size());
    bytes
}

fn read<T: Deserialize>(bytes: &[u8]) -> Result<T, SerializationError> {
    T::read_from(&mut &bytes[..], &SerdeContext::default())
}

#[test]
fn battle_arena_requests_match_the_client() {
    // 00D2E32F
    assert_eq!(read::<BattleArenaRequest>(&[2]).unwrap(), BattleArenaRequest::Cancel);
    // 00E40350
    let party = BattleArenaRequest::Register { kind: 1, rule: 1, members: vec![] };
    assert_eq!(read::<BattleArenaRequest>(&[1, 1, 1]).unwrap(), party);
    let guild = BattleArenaRequest::Register { kind: 2, rule: 1, members: vec![7, 256] };
    assert_eq!(read::<BattleArenaRequest>(&[1, 2, 1, 7, 0, 0, 0, 0, 1, 0, 0]).unwrap(), guild);
    for bad in [&[][..], &[0], &[3], &[1], &[1, 0]] {
        assert!(read::<BattleArenaRequest>(bad).is_err());
    }
    let long = [vec![1, 2, 1], vec![9; 4000]].concat();
    let BattleArenaRequest::Register { members, .. } = read(&long).unwrap() else { panic!() };
    assert_eq!(members.len(), 64);
}

#[test]
fn battle_arena_events_match_the_client() {
    use BattleArenaEvent as Event;
    use BattleArenaNotice as Notice;
    let kind = ArenaType::Party;
    // 00DF57D0
    assert_eq!(sized(&Event::RegistrationOpen { kind, rules: RULE_SCORE }), [0, 1, 0x20, 0]);
    assert_eq!(sized(&Event::RegistrationEnded { kind, rules: RULE_SCORE }), [3, 1, 0x20, 0]);
    assert_eq!(sized(&Event::Entered { kind, team: 1 }), [4, 1, 1]);
    assert_eq!(sized(&Event::Started { total_ms: 0x0102_0304, elapsed_ms: 5 }), [8, 4, 3, 2, 1, 5, 0, 0, 0]);
    let result = Event::Finished(ArenaPayout::Party { result: BattleResult::Lose, coins: 3, skill_exp: 9 });
    assert_eq!(sized(&result), [9, 1, 2, 3, 9, 0, 0, 0]);
    assert_eq!(sized(&Event::FiveMinutesLeft { kind, rules: RULE_SCORE }), [0x0d, 1, 0x20, 0]);
    assert_eq!(sized(&Event::OneMinuteLeft { kind, rules: RULE_SCORE }), [0x0e, 1, 0x20, 0]);
    assert_eq!(sized(&Event::RegistrationRunning { kind, rules: RULE_SCORE }), [0x0f, 1, 0x20, 0]);
    // 00DEF3F0
    let notice = |notice| sized(&Event::Notice(notice));
    assert_eq!(notice(Notice::Registration { action: Notice::CANCELLED, kind }), [0xff, 0, 2, 1]);
    assert_eq!(notice(Notice::AlreadyRegistered { kind }), [0xff, 2, 1]);
    assert_eq!(notice(Notice::NotRegistered), [0xff, 3]);
    assert_eq!(notice(Notice::Closed), [0xff, 4]);
    assert_eq!(notice(Notice::Level), [0xff, 5]);
    assert_eq!(notice(Notice::TooFewPlayers { kind }), [0xff, 6, 1]);
    assert_eq!(notice(Notice::EntryFailed { kind }), [0xff, 8, 1]);
    assert_eq!(notice(Notice::Conditions), [0xff, 9]);
    assert_eq!(notice(Notice::Situation), [0xff, 0x0a]);
    assert_eq!(notice(Notice::Party), [0xff, 0x0b]);
    assert_eq!(notice(Notice::JobOutfit), [0xff, 0x0d]);
    assert_eq!(notice(Notice::PointsGained { points: 6 }), [0xff, 0x40, 6, 0, 0, 0]);
    let rows = vec![RankRow { team: 1, name: "ab".into(), score: 12 }];
    assert_eq!(
        notice(Notice::Score { blue: 12, red: 6, rows }),
        [0xff, 0x41, 12, 0, 0, 0, 6, 0, 0, 0, 1, 1, 2, 0, b'a', b'b', 12, 0, 0, 0]
    );
    let state = Notice::State { total_ms: 600, elapsed_ms: 1, kind, team: 1 };
    assert_eq!(notice(state), [0xff, 0xf0, 0x58, 2, 0, 0, 1, 0, 0, 0, 1, 1]);
    assert_eq!(notice(Notice::MovingSoon { kind }), [0xff, 0xf1, 1]);
}

#[test]
fn survival_requests_and_replies_match_the_client() {
    // 00D2F24F and 00E2C4A9
    let join = SurvivalRequest { action: SurvivalRequest::JOIN, kind: SOLO, matching: 2 };
    assert_eq!(read::<SurvivalRequest>(&[1, 1, 2]).unwrap(), join);
    assert!(read::<SurvivalRequest>(&[1, 1]).is_err());
    // 00E0D170
    let joined = JoinResult::Success { kind: 1, matching: 2, running: 1, waiting: 0 };
    assert_eq!(sized(&SurvivalReply::Join(joined)), [1, 1, 1, 2, 1, 0]);
    let refused = JoinResult::Failure { error: codes::NOT_OPEN };
    assert_eq!(sized(&SurvivalReply::Join(refused)), [1, 2, 0x05, 0xc4]);
    let cancelled = CancelResult::Success { kind: 0, matching: 1 };
    assert_eq!(sized(&SurvivalReply::Cancel(cancelled)), [2, 1, 0, 1]);
    let off = SurvivalReply::CalledOff { kind: 0, matching: 1, error: codes::ENTRY_CANCELLED };
    assert_eq!(sized(&off), [3, 0, 1, 0x10, 0xc4]);
}

#[test]
fn survival_events_match_the_client() {
    use SurvivalEvent as Event;
    // 00E0B4C0
    assert_eq!(sized(&Event::OpensIn { kind: 1, seconds: 600 }), [3, 1, 0x58, 2, 0, 0]);
    assert_eq!(sized(&Event::Opened { kind: 1 }), [4, 1]);
    assert_eq!(sized(&Event::Closed { kind: 0 }), [5, 0]);
    assert_eq!(sized(&Event::Fight(FightStart::Party { team: 1, seconds: 300 })), [0x0b, 0, 1, 44, 1, 0, 0]);
    assert_eq!(sized(&Event::Fight(FightStart::Solo { seconds: 300 })), [0x0b, 1, 44, 1, 0, 0]);
    let tally = Tally { wins: 3, draws: 1, losses: 2 };
    let party = SurvivalResult::Party { result: 0, rounds: [2, 1], coins: None, tally };
    assert_eq!(sized(&Event::Result(party)), [0x0c, 0, 0, 2, 1, 0, 3, 0, 1, 0, 2, 0]);
    let coins = Some(Coins { rows: vec![CoinRow { item: 41310, amount: 4 }] });
    let solo = SurvivalResult::Solo { result: 2, coins, rank: 1, tally };
    assert_eq!(sized(&Event::Result(solo)), [0x0c, 1, 2, 1, 1, 0x5e, 0xa1, 0, 0, 4, 1, 3, 0, 1, 0, 2, 0]);
    assert_eq!(sized(&Event::Fallen { entity: 9, name: "ab".into(), rank: None }), [0x0e, 9, 0, 0, 0, 2, 0, b'a', b'b']);
    let own = Event::Fallen { entity: 9, name: "ab".into(), rank: Some(4) };
    assert_eq!(sized(&own), [0x0e, 9, 0, 0, 0, 2, 0, b'a', b'b', 4]);
    assert_eq!(sized(&Event::Registered { kind: 1, matching: 2, running: 1, waiting: 0 }), [0x11, 1, 2, 1, 0]);
    assert_eq!(sized(&Event::Standing(Standing::Party { round: 2, wins: [1, 0], survivors: [4, 3] })), [0x12, 2, 0, 1, 4, 1, 0, 3]);
    assert_eq!(sized(&Event::Standing(Standing::Solo { survivors: 7 })), [0x12, 7]);
    assert_eq!(sized(&Event::RoundWinner { team: Event::NOBODY }), [0x13, 0xff]);
    assert_eq!(sized(&Event::Waiting { team: 1 }), [0x14, 1]);
    assert_eq!(sized(&Event::Timer { unknown: 0, millis: 1000 }), [0x15, 0, 0xe8, 3, 0, 0]);
    assert_eq!(sized(&Event::Reset), [0x17]);
    assert_eq!(sized(&Event::MovingIn { seconds: 10 }), [0x18, 10]);
    // 00E0D8F0
    assert_eq!(sized(&SurvivalInProgress { kind: 1 }), [1]);
}

#[test]
fn survival_rankings_match_the_client() {
    // 00E318A0
    assert_eq!(read::<RankingRequest>(&[1, 0]).unwrap(), RankingRequest::Current { kind: 0 });
    assert_eq!(read::<RankingRequest>(&[2, 3, 0, 1]).unwrap(), RankingRequest::Season { season: 3, kind: 1 });
    assert!(read::<RankingRequest>(&[5, 0]).is_err());
    // 00E0DA60 with the rows of 00E309B0 and 00E307D0
    let total = Tally { wins: 1, draws: 2, losses: 3 };
    let parts = vec![MatchingTally { matching: 2, tally: total }];
    let numbers = [1, 0, 2, 0, 3, 0];
    let part = [&[16, 1, 2][..], &numbers].concat();
    let row = RankingRow { rank: 1, character: 7, name: "a".into(), total, rate: 16, parts: parts.clone() };
    let reply = RankingReply::Current { kind: 1, result: RankingRows::Success { rows: vec![row] } };
    assert_eq!(sized(&reply), [&[1, 1, 1, 1, 1, 0, 7, 0, 0, 0, 1, 0, b'a'][..], &numbers, &part].concat());
    let row = OwnRow { rank: 1, total, rate: 16, parts };
    let own = RankingReply::Own { kind: 0, result: OwnRanking::Success { row, games: 6, counted: total } };
    assert_eq!(sized(&own), [&[3, 0, 1, 1, 0][..], &numbers, &part, &[6], &numbers].concat());
    let none = RankingRows::Failure { error: codes::NO_RESULT };
    assert_eq!(sized(&RankingReply::Season { season: 2, kind: 1, result: none }), [2, 2, 0, 1, 2, 0x08, 0xc4]);
}

#[test]
fn npc_menus_carry_the_arena_fields_only_where_the_client_reads_them() {
    // 00DC6520
    let plain = StandardNpcTargetMenu::new(3);
    assert_eq!(sized(&plain), [3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut battle = StandardNpcTargetMenu::new(1 | 1 << NPC_MENU_BIT_BATTLE_ARENA);
    battle.battle_arena = menu_word(ArenaType::Party, RULE_SCORE, true);
    battle.battlefields = 0x81;
    let bytes = sized(&battle);
    assert_eq!(bytes, [1, 0, 0, 0x80, 0, 0, 0, 0, 0, 0x21, 0x80, 0x81, 0, 0, 0]);
    assert_eq!(read::<StandardNpcTargetMenu>(&bytes).unwrap(), battle);
    let mut survival = StandardNpcTargetMenu::new(1);
    let closed = SurvivalMenuEntry { kind: 0, open: None, first_season: 0, last_season: 0 };
    let open = Some(SurvivalMenuOpen { state: 1, closes: Some(79200) });
    survival.survival_arena = Some(SurvivalMenu { entries: vec![closed, SurvivalMenuEntry { kind: 1, open, ..closed }] });
    let block = [2, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0x60, 0x35, 1, 0, 0, 0, 0, 0];
    assert_eq!(sized(&survival), [&[1, 0, 0, 0, 0, 0, 0, 0, 0][..], &block, &[0, 0]].concat());
}

#[test]
fn the_flag_texts_of_the_battle_arena_match_the_client() {
    use BattleArenaNotice as Notice;
    // 00DEF3F0
    let notice = |notice| sized(&BattleArenaEvent::Notice(notice));
    let name = || "ab".to_owned();
    assert_eq!(notice(Notice::NoGuild), [0xff, 0x0c]);
    assert_eq!(notice(Notice::FlagTaken { name: name() }), [0xff, 0x80, 2, 0, b'a', b'b']);
    assert_eq!(notice(Notice::FlagLost), [0xff, 0x81]);
    assert_eq!(notice(Notice::Busy), [0xff, 0x82]);
    assert_eq!(notice(Notice::FlagDropped), [0xff, 0x83]);
    assert_eq!(notice(Notice::FlagPlaced { team: 1, name: name() }), [0xff, 0x84, 1, 2, 0, b'a', b'b']);
    assert_eq!(notice(Notice::TakingElsewhere), [0xff, 0x85]);
    assert_eq!(notice(Notice::PlacingElsewhere), [0xff, 0x86]);
    assert_eq!(notice(Notice::HasFlag), [0xff, 0x89]);
    let both = RULE_SCORE | RULE_FLAG;
    assert_eq!(menu_word(ArenaType::Job, both, false), 0x63);
    assert_eq!(sized(&BattleArenaEvent::RegistrationOpen { kind: ArenaType::Guild, rules: both }), [0, 2, 0x60, 0]);
    // 00DF57D0
    assert_eq!(sized(&BattleArenaEvent::Left { kind: ArenaType::Job }), [5, 3]);
}

#[test]
fn capture_the_flag_matches_the_client() {
    use silkroad_protocol::capture_flag::{FlagEvent as Event, FlagNotice as Notice, FlagRegistration};
    // 00D2E18E
    assert_eq!(read::<FlagRegistration>(&[]).unwrap(), FlagRegistration);
    // 007695D0
    for (event, code) in [
        (Event::TenMinutesLeft, 2),
        (Event::Started, 4),
        (Event::HideTimer, 5),
        (Event::Ended, 9),
        (Event::FiveMinutesLeft, 0x0d),
        (Event::OneMinuteLeft, 0x0e),
    ] {
        assert_eq!(sized(&event), [code]);
    }
    assert_eq!(sized(&Event::Busy { player: 0x0102 }), [0x0a, 2, 1, 0, 0]);
    let notice = |notice| sized(&Event::Notice(notice));
    for (text, code) in [
        (Notice::Registration, 0),
        (Notice::Closed, 4),
        (Notice::Level, 5),
        (Notice::TooFewPlayers, 6),
        (Notice::DoorLocked, 8),
        (Notice::FlagLost, 0x0a),
        (Notice::FlagDropped, 0x0f),
        (Notice::Won, 0x11),
        (Notice::TakenElsewhere, 0x12),
        (Notice::Situation, 0x15),
        (Notice::Lost, 0x16),
        (Notice::Draw, 0x17),
    ] {
        assert_eq!(notice(text), [0xff, code]);
    }
    let name = || "ab".to_owned();
    assert_eq!(notice(Notice::FlagTaken { name: name() }), [0xff, 9, 2, 0, b'a', b'b']);
    let key = Notice::KeyTaken { player: 7, team: 1, name: name() };
    assert_eq!(notice(key), [0xff, 0x0b, 7, 0, 0, 0, 1, 2, 0, b'a', b'b']);
    assert_eq!(notice(Notice::Timer { elapsed_ms: 1000 }), [0xff, 0x0e, 0xe8, 3, 0, 0]);
    assert_eq!(notice(Notice::FlagPlaced { team: 0, name: name() }), [0xff, 0x10, 0, 2, 0, b'a', b'b']);
}

#[test]
fn styria_uses_rule_four_and_a_distinct_result_layout() {
    assert_eq!(menu_word(ArenaType::Styria, RULE_STYRIA, false), 0x205);
    assert_eq!(
        read::<BattleArenaRequest>(&[1, 5, 4]).unwrap(),
        BattleArenaRequest::Register {
            kind: 5,
            rule: REGISTER_STYRIA,
            members: vec![]
        }
    );
    assert_eq!(
        sized(&BattleArenaEvent::Notice(BattleArenaNotice::Opening { uid: 0x1234 })),
        [255, 0x94, 0x34, 0x12, 0, 0]
    );
    assert_eq!(
        sized(&BattleArenaEvent::Finished(ArenaPayout::Styria {
            result: BattleResult::Win,
            job_exp: 92000,
            stones: 5,
            magic: 1,
            reinforcement: 1
        })),
        [9, 5, 1, 0x60, 0x67, 1, 0, 5, 1, 1]
    );
}
