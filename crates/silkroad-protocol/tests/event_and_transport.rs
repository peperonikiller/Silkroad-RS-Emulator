use silkroad_protocol::christmas::{SockReply, SockRequest};
use silkroad_protocol::companions::{SellTransport, SellTransportReply};
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, Serialize};

fn exact<T: Packet + Serialize + Deserialize + ByteSize + PartialEq + std::fmt::Debug>(
    opcode: u16, value: T, expected: &[u8],
) {
    let ctx = SerdeContext::default();
    let mut wire = bytes::BytesMut::new();
    value.write_to(&mut wire, &ctx).unwrap();
    assert_eq!(T::ID, opcode);
    assert_eq!(&wire[..], expected);
    assert_eq!(value.byte_size(), expected.len());
    let mut input = expected;
    assert_eq!(T::read_from(&mut input, &ctx).unwrap(), value);
    assert!(input.is_empty());
}

#[test]
fn so_ok_reads_a_reason_only_after_failure() {
    exact(0x70ED, SockRequest, &[]);
    exact(0xB0ED, SockReply::Success, &[1]);
    exact(0xB0ED, SockReply::Failure(3), &[2, 3, 0]);
    exact(0xB0ED, SockReply::Failure(4), &[2, 4, 0]);
}

#[test]
fn transport_sale_names_the_npc_and_includes_a_byte_after_success() {
    exact(0x70C7, SellTransport { npc: 0x01020304, mode: 3 }, &[4, 3, 2, 1, 3]);
    exact(0xB0C7, SellTransportReply::Success(0), &[1, 0]);
    for low in [6, 7, 9, 10, 11] {
        exact(0xB0C7, SellTransportReply::Refused(0x4400 | u16::from(low)), &[2, low, 0x44]);
    }
}
