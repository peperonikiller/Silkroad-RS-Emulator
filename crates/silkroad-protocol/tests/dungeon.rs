//! Exact bytes for the client functions named in `dungeon.rs`.
use silkroad_protocol::dungeon::*;
use silkroad_protocol::world::GameNotification;
use skrillax_packet::Packet;
use skrillax_serde::*;
use std::fmt::Debug;

fn exact<T: Serialize + Deserialize + ByteSize + Packet + PartialEq + Debug>(opcode: u16, value: T, expected: &[u8]) {
    let mut bytes = bytes::BytesMut::new();
    value.write_to(&mut bytes, &SerdeContext::default()).unwrap();
    assert_eq!((T::ID, &bytes[..], value.byte_size()), (opcode, expected, expected.len()));
    let mut input = expected;
    assert_eq!(T::read_from(&mut input, &SerdeContext::default()).unwrap(), value);
    assert!(input.is_empty());
}

#[test]
fn the_party_window_and_the_call() {
    exact(0x7519, CallListRequest { npc: 0x01020304 }, &[4, 3, 2, 1]); // 00D48EF0
    let row = |member, state| CallRow { member, state, level: 2, minutes_left: 0x0102 };
    // 00E0B0D0
    exact(
        0xb519,
        CallListReply::Rows(vec![row(7, CallState::Inside), row(8, CallState::Possible), row(9, CallState::Impossible)]),
        &[1, 3, 7, 0, 0, 0, 1, 2, 2, 1, 8, 0, 0, 0, 2, 2, 2, 1, 9, 0, 0, 0, 3, 2, 2, 1],
    );
    exact(0xb519, CallListReply::Failure { code: codes::call::BUSY }, &[2, 0x0b, 0x1c]);
    exact(0x751a, CallRequest { member: 9 }, &[9, 0, 0, 0]); // 00D48FA0
    exact(0xb51a, CallReply::Sent, &[1]); // 00E054B0
    exact(0xb51a, CallReply::Failure { code: codes::call::PENDING }, &[2, 0x3a, 0x1c]);
    // 00E05510
    exact(
        0x751a,
        CallQuestion { call: 5, unknown: [6, 7], leader: "Ana".into() },
        &[5, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0, 3, 0, b'A', b'n', b'a'],
    );
    // 00D3C2F0
    exact(0x751c, CallAnswer { call: 5, unknown: 9, accepted: 1 }, &[5, 0, 0, 0, 9, 0, 0, 0, 1]);
    exact(0xb51c, CallAnswerReply::Success, &[1]); // 00DF8620
    exact(0xb51c, CallAnswerReply::Failure { code: codes::enter::NO_ENTRY_LEFT }, &[2, 0x3c, 0x1c]);
    exact(0x751d, LeaveDungeonRequest { npc: 3 }, &[3, 0, 0, 0]); // 00D491B0
    exact(0xb51d, LeaveDungeonReply::Success, &[1]); // 00E0DE00
    exact(0xb51d, LeaveDungeonReply::Failure { code: 4 }, &[2, 4, 0]);
}

#[test]
fn the_battlefield() {
    exact(0x7588, BattlefieldRequest::Begin, &[1]); // 00D2EC4F
    exact(0x7588, BattlefieldRequest::Return { npc: 3 }, &[3, 3, 0, 0, 0]); // 00866CB9
    assert!(BattlefieldRequest::read_from(&mut &[2u8][..], &SerdeContext::default()).is_err());
    // 00E0A760
    exact(0xb588, BattlefieldReply::success(BattlefieldReply::BEGIN), &[1, 1]);
    exact(0xb588, BattlefieldReply::failure(BattlefieldReply::RETURN, codes::battlefield::NOT_LEADER), &[3, 2, 0x08, 0xbc]);
    let mut bytes = bytes::BytesMut::new();
    GameNotification::DungeonCloses { minutes: 5 }.write_to(&mut bytes, &SerdeContext::default()).unwrap(); // 00D9E880
    assert_eq!(bytes[..], [0x1a, 0x0c, 5]);
}

#[test]
fn the_vicious_shadows() {
    exact(0x766a, ShadowsRequest::Start, &[1]); // 00D2F365
    exact(0x766a, ShadowsRequest::Release { stone: 0xa5a0 }, &[2, 0xa0, 0xa5, 0, 0]); // 00D2F403
    exact(0x766a, ShadowsRequest::Leave, &[3]); // 00866E6D
    exact(0xb66a, ShadowsReply { kind: 1, result: BattlefieldResult::Failure { code: 0xd409 } }, &[1, 2, 9, 0xd4]); // 00E05DE0
    // 00E05E70
    exact(
        0x366a,
        ShadowsNotice::State { seconds: 1800, running: 1, max_releases: 5, released: 2 },
        &[0x11, 8, 7, 0, 0, 1, 5, 2],
    );
    exact(0x366a, ShadowsNotice::StartsIn { minutes: 10 }, &[0x12, 10, 0, 0, 0]);
    exact(0x366a, ShadowsNotice::Started, &[0x13]);
    exact(0x366a, ShadowsNotice::ClosesInSeconds { seconds: 300 }, &[0x15, 0x2c, 1, 0, 0]);
    exact(0x366a, ShadowsNotice::ClosesIn { minutes: 5 }, &[0x16, 5, 0, 0, 0]);
    exact(
        0x366a,
        ShadowsNotice::Released { player: "Ann".into(), monster: 42388 },
        &[0x14, 3, 0, b'A', b'n', b'n', 0x94, 0xa5, 0, 0],
    );
    exact(0x366a, ShadowsNotice::Closed, &[0x17]);
    exact(0x366a, ShadowsNotice::CannotLeaveParty, &[0x21]);
    exact(0x366a, ShadowsNotice::CannotDismiss, &[0x22]);
    exact(0x320e, FormEnded, &[]);
    exact(0x759d, MorphRequest, &[]);
    for (news, body) in [
        (BattlefieldNews::Began, &[0, 0x40][..]),
        (BattlefieldNews::Wave { number: 3 }, &[0, 0x41, 3]),
        (BattlefieldNews::Ended(BattlefieldEnd::Won), &[0, 0x42, 1]),
        (BattlefieldNews::Ended(BattlefieldEnd::StoneFell), &[0, 0x42, 2]),
        (BattlefieldNews::Ended(BattlefieldEnd::NeverBegan), &[0, 0x42, 3]),
        (BattlefieldNews::PartyIsFixed, &[0, 0x45]),
        (BattlefieldNews::EntriesLeft { entries: 1 }, &[0, 0x46, 1]),
    ] {
        exact(0x3592, BattlefieldNotice::new(news), body);
    }
}

#[test]
fn the_depth_of_the_tomb_is_a_world_number() {
    let mut bytes = bytes::BytesMut::new();
    GameNotification::TombDepthChosen { world: 57 }.write_to(&mut bytes, &SerdeContext::default()).unwrap(); // 00DA089E
    assert_eq!(&bytes[..], &[0x1b, 0x0c, 57, 0]);
}
