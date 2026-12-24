//! Exact bytes for the client functions named in `free_pvp.rs`.
use silkroad_protocol::free_pvp::*;
use skrillax_serde::*;

fn wire(value: &impl Serialize) -> Vec<u8> {
    let mut buffer = bytes::BytesMut::new();
    value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
    buffer.to_vec()
}

#[test]
fn free_pvp_messages_match_the_client() {
    // 00D3FA30: one byte.
    let request = FreePvpRequest::read_from(&mut &[5u8][..], &SerdeContext::default()).unwrap();
    assert_eq!(request.team, 5);
    assert!(FreePvpRequest::read_from(&mut &[][..], &SerdeContext::default()).is_err());
    // 00DE2920
    assert_eq!(wire(&FreePvpReply::Success { entity: 0x0102_0304, team: 3 }), [1, 4, 3, 2, 1, 3]);
    assert_eq!(wire(&FreePvpReply::Failure { error: FreePvpReply::CANNOT_ENTER }), [2, 0x06, 0x80]);
    // 00DB6ED0
    assert_eq!(wire(&CountdownStart::free_pvp(7, 10)), [7, 0, 0, 0, 2, 1, 10]);
    // 00DB72D0
    assert_eq!(wire(&CountdownCancel::free_pvp(7)), [7, 0, 0, 0, 2]);
}
