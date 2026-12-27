//! Exact bytes for the client functions named in `egypt_temple.rs`.
use silkroad_protocol::egypt_temple::*;
use silkroad_protocol::world::{CharacterPointsUpdate, GameNotification};
use skrillax_packet::Packet;
use skrillax_serde::*;
use std::fmt::Debug;

fn bytes_of<T: Serialize + ByteSize>(value: &T) -> Vec<u8> {
    let mut bytes = bytes::BytesMut::new();
    value.write_to(&mut bytes, &SerdeContext::default()).unwrap();
    assert_eq!(bytes.len(), value.byte_size());
    bytes.to_vec()
}

fn exact<T: Serialize + Deserialize + ByteSize + Packet + PartialEq + Debug>(opcode: u16, value: T, expected: &[u8]) {
    assert_eq!((T::ID, &bytes_of(&value)[..]), (opcode, expected));
    let mut input = expected;
    assert_eq!(T::read_from(&mut input, &SerdeContext::default()).unwrap(), value);
    assert!(input.is_empty());
}

const FIRST: TempleTime = TempleTime { month: 12, day: 26, hour: 15, minute: 0 };
const SECOND: TempleTime = TempleTime { month: 12, day: 27, hour: 21, minute: 30 };

#[test]
fn the_window_with_the_points() {
    exact(0x74df, TemplePointsRequest::Npc { unique_id: 0x01020304 }, &[0, 4, 3, 2, 1]); // 00D47CD0
    exact(0x74df, TemplePointsRequest::Icon, &[1]);
    exact(0x74e0, TemplePointsRefresh, &[]); // 00D47C30
    let anubis = TempleStanding {
        entrants: TempleUnion::Thieves, collected_until: FIRST, opens: SECOND, hunters: 500, thieves: 0x01020304,
    };
    let haroeris = TempleStanding { entrants: TempleUnion::Everybody, ..Default::default() };
    let mut expected = vec![0, 2, 12, 26, 15, 0, 12, 27, 21, 30, 0xf4, 1, 0, 0, 4, 3, 2, 1, 3];
    expected.extend([0; 16]);
    exact(0xb4df, TemplePointsReply::Standings { anubis, haroeris }, &expected); // 00E05240
    exact(0xb4df, TemplePointsReply::Failure { reason: 1 }, &[1, 1]);
    let update = TemplePointsUpdate { anubis: (1, 2), haroeris: (3, 4) };
    exact(0xb4e0, update, &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0]); // 00E051B0
    exact(0x34e1, TemplePointsIcon { shown: true }, &[1]); // 00E05450
}

/// 00D9E880 and 00DDB3B2.
#[test]
fn the_notices_of_the_temple() {
    assert_eq!(bytes_of(&GameNotification::ShrineOpensIn { shrines: 1, minutes: 30 }), [0x17, 0x0c, 1, 30]);
    let open = |shrines, times| GameNotification::ShrineOpen { shrines, entrants: TempleUnion::Hunters, times };
    let times = TempleTimes { collected_until: FIRST, opens: SECOND };
    assert_eq!(bytes_of(&open(0, Some(times))), [0x18, 0x0c, 0, 1, 12, 26, 15, 0, 12, 27, 21, 30]);
    // Selkis and Neith have no times.
    assert_eq!(bytes_of(&open(2, None)), [0x18, 0x0c, 2, 1]);
    assert_eq!(bytes_of(&CharacterPointsUpdate::TemplePoints { amount: 500 }), [0x10, 0xf4, 1, 0, 0]);
}
