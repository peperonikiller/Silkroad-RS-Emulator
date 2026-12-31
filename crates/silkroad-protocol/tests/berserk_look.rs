use silkroad_protocol::world::{CancelBerserkLook, EntityUpdateState};
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

#[test]
fn an_appearance_has_a_duration_only_while_active() {
    let ctx = Default::default();
    assert_eq!(CancelBerserkLook::ID, 0x7619);
    let cancel = [0x14, 0, 0xf1, 0xa0, 0, 0];
    let mut input = &cancel[..];
    let request = CancelBerserkLook::read_from(&mut input, &ctx).unwrap();
    assert_eq!(request, CancelBerserkLook { state: 0x14, active: 0, item: 41201 });
    assert!(input.is_empty());
    assert!(CancelBerserkLook::read_from(&mut &cancel[..5], &ctx).is_err());
    assert_eq!(EntityUpdateState::ID, 0x30bf);
    for (duration, expected) in [
        (Some(3600), &[4, 3, 2, 1, 0x14, 1, 0xf1, 0xa0, 0, 0, 0x10, 0x0e, 0, 0][..]),
        (None, &[4, 3, 2, 1, 0x14, 0, 0xf1, 0xa0, 0, 0][..]),
    ] {
        let update = EntityUpdateState::berserk_look(0x01020304, 41201, duration);
        let mut wire = bytes::BytesMut::new();
        update.write_to(&mut wire, &ctx).unwrap();
        assert_eq!(update.byte_size(), expected.len());
        assert_eq!(&wire[..], expected);
        let mut input = expected;
        EntityUpdateState::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
    }
}
