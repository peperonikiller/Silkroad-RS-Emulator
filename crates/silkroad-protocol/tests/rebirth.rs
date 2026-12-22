#![cfg(feature = "v657")]
use silkroad_protocol::world::{RebirthRequest, WorldReset, WorldResetReady};
use skrillax_packet::Packet;
use skrillax_serde::{Deserialize, SerdeContext, Serialize};

#[test]
fn rebirth_wire_and_level_boundaries() {
    let ctx = SerdeContext::default();
    assert_eq!((RebirthRequest::ID, WorldReset::ID, WorldResetReady::ID), (0x3053, 0x34b5, 0x34b6));
    for mode in 0..=u8::MAX {
        let request = RebirthRequest::read_from(&mut &[mode][..], &ctx).unwrap();
        assert_eq!(request.available_at(10), matches!(mode, 0x81 | 0x82));
        assert_eq!(request.available_at(11), mode == 0x81);
        assert_eq!(request.available_at(1), matches!(mode, 0x81 | 0x82));
        let mut buf = bytes::BytesMut::new();
        request.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[mode]);
    }
    let mut buf = bytes::BytesMut::new();
    WorldResetReady.write_to(&mut buf, &ctx).unwrap();
    assert!(buf.is_empty());
    WorldReset {region: 25000}.write_to(&mut buf, &ctx).unwrap();
    assert_eq!(&buf[..], &25000u16.to_le_bytes());
}
