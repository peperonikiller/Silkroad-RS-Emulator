use bytes::{Bytes, BytesMut};
use silkroad_protocol::guild_events::*;
use silkroad_protocol::local_guild::{GuildAck, GuildRoster};
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, Serialize};

fn wire<T: Serialize + ByteSize>(value: &T) -> Vec<u8> {
    let mut bytes = BytesMut::new();
    value.write_to(&mut bytes, &SerdeContext::default()).unwrap();
    assert_eq!(bytes.len(), value.byte_size());
    bytes.to_vec()
}

fn read<T: Deserialize>(bytes: &'static [u8]) -> T {
    use bytes::Buf;
    let mut reader = Bytes::from_static(bytes).reader();
    let value = T::read_from(&mut reader, &SerdeContext::default()).unwrap();
    assert_eq!(reader.into_inner().remaining(), 0);
    value
}

#[test]
fn requests_match_the_client_writers() {
    // 00D40340, 00D40160, 00D49E70, 00D49F20 and 00D404A0
    assert_eq!(read::<HistoryRequest>(&[77, 0, 0, 0]).npc, 77);
    assert_eq!(read::<ElectionRequest>(&[77, 0, 0, 0]).npc, 77);
    assert_eq!(read::<BallotRequest>(&[3, 0, 0, 0]).key, 3);
    let vote = read::<VoteRequest>(&[77, 0, 0, 0, 3, 0, 0, 0, 2]);
    assert_eq!((vote.npc, vote.key, vote.candidate), (77, 3, 2));
    let answer = read::<RecallAnswer>(&[5, 0, 0, 0, 9, 0, 0, 0, 1]);
    assert_eq!((answer.job, answer.sender, answer.accept), (5, 9, 1));
}

#[test]
fn plates_name_a_neutral_guild() {
    // 00DB69E0. The last byte 1 keeps the guild out of the enemy list.
    let plate = GuildPlate::new(23, 9, "Dawn".into(), "Ace".into(), 3);
    assert_eq!(
        wire(&plate),
        b"\x17\0\0\0\x09\0\0\0\x04\0Dawn\x03\0Ace\0\0\0\0\x03\0\0\0\0\0\0\0\0\x01"
    );
    // 00DC64E0
    assert_eq!(wire(&GuildPlateGone { uid: 23 }), [23, 0, 0, 0]);
}

#[test]
fn history_rows_match_00dbc6d0() {
    let row = HistoryRow { time: 0x0102, name: "Bo".into(), points: 5_400, kind: SPENT_ON_LEVEL };
    assert_eq!(
        wire(&HistoryReply::Success { rows: vec![row] }),
        b"\x01\x01\x02\x01\0\0\0\0\0\0\x02\0Bo\x18\x15\0\0\x05"
    );
    assert_eq!(wire(&HistoryReply::Success { rows: vec![] }), [1, 0]);
    assert_eq!(wire(&HistoryReply::Failure { error: 0x4c1e }), [2, 0x1e, 0x4c]);
}

#[test]
fn election_messages_match_the_client_readers() {
    // 00DBC320 and 00DCB0B0
    assert_eq!(wire(&ElectionReply { result: GuildAck::Failure { error: 0x4c33 } }), [2, 0x33, 0x4c]);
    assert_eq!(wire(&VoteReply { result: GuildAck::Failure { error: NO_VOTE } }), [2, 8, 0x50]);
    assert_eq!(wire(&VoteReply { result: GuildAck::Success }), [1]);
    // 00DCB110
    let candidates = vec![Candidate { member: 17, votes: 0 }, Candidate { member: 18, votes: 2 }];
    assert_eq!(
        wire(&BallotReply::Success { key: 3, remaining_ms: 256, candidates }),
        [1, 3, 0, 0, 0, 0, 1, 0, 0, 2, 17, 0, 0, 0, 0, 18, 0, 0, 0, 2]
    );
    assert_eq!(wire(&BallotReply::Failure { error: NO_VOTE }), [2, 8, 0x50]);
    // 00DCB1D0
    let started = ElectionChange::Started { key: 3, kind: MASTER_VOTE, remaining_ms: 600_000 };
    assert_eq!(wire(&started), [0, 3, 0, 0, 0, 0, 0xc0, 0x27, 9, 0]);
    let ended = |verdict| wire(&ElectionChange::Ended { key: 3, verdict });
    assert_eq!(ended(Verdict::Elected { member: 17 }), [2, 3, 0, 0, 0, 1, 17, 0, 0, 0]);
    assert_eq!(ended(Verdict::Cancelled), [2, 3, 0, 0, 0, 2]);
    let voted = ElectionChange::Voted { key: 3, from: NO_CANDIDATE, to: 1, votes: 3 };
    assert_eq!(wire(&voted), [3, 3, 0, 0, 0, 0xff, 1, 3]);
    assert_eq!(wire(&ElectionChange::Remaining { key: 3, remaining_ms: 1 }), [4, 3, 0, 0, 0, 1, 0, 0, 0]);
}

#[test]
fn a_roster_ends_with_the_open_votes() {
    // 00721230, called at the end of 00712190
    let roster = |votes| GuildRoster {
        id: 9,
        name: "Dawn".into(),
        level: 2,
        points: 0,
        title: String::new(),
        notice: String::new(),
        emblem: 0,
        flags: 0,
        members: vec![],
        votes,
    };
    let plain = wire(&roster(vec![]));
    assert_eq!(plain.last(), Some(&0));
    let open = wire(&roster(vec![OpenVote { key: 3, kind: MASTER_VOTE, remaining_ms: 256 }]));
    assert_eq!(open[..plain.len() - 1], plain[..plain.len() - 1]);
    assert_eq!(open[plain.len() - 1..], [1, 3, 0, 0, 0, 0, 0, 1, 0, 0]);
}

#[test]
fn recall_messages_match_the_client_readers() {
    // 00DE4D20 and 00DE4C00
    assert_eq!(wire(&RecallOffer { job: 5, sender: 9, seconds: 30 }), [5, 0, 0, 0, 9, 0, 0, 0, 30, 0, 0, 0]);
    assert_eq!(wire(&RecallReply { result: GuildAck::Success }), [1]);
    assert_eq!(wire(&RecallReply { result: GuildAck::Failure { error: 0x18c1 } }), [2, 0xc1, 0x18]);
}
