use silkroad_protocol::academy_roster::*;
use skrillax_serde::*;

#[test]
fn academy_native_offsets_match_1696_reader() {
    let packet = AcademyRoster {
        academy_id: 3,
        members: vec![AcademyMember {
            academy_id: 3,
            character_id: 12,
            model: 1907,
            name: "A".into(),
            rank: 2,
            entry_level: 10,
            level: 40,
            offline: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut data = bytes::BytesMut::new();
    packet.write_to(&mut data, &SerdeContext::default()).unwrap();
    let mut expected = vec![0u8; 26];
    expected[0] = 3;
    expected[25] = 1;
    expected.extend_from_slice(&[3, 0, 0, 0, 12, 0, 0, 0, 0x73, 7, 0, 0, 1, 0, b'A', 2, 10]);
    expected.extend_from_slice(&[0; 17]);
    expected.extend_from_slice(&[40, 0, 0, 0, 0, 1]);
    expected.extend_from_slice(&[0; 14]);
    assert_eq!(&data[..], expected.as_slice());
}

#[test]
fn graduate_1696_request_reply_and_member_event() {
    let ctx = SerdeContext::default();
    for rating in 0..=4 {
        let mut bytes = &[rating][..];
        assert_eq!(GraduateRequest::read_from(&mut bytes, &ctx).unwrap().evaluation, rating);
        assert!(bytes.is_empty());
    }
    assert!(GraduateRequest::read_from(&mut &[][..], &ctx).is_err());
    let mut data = bytes::BytesMut::new();
    GraduateReply::Success.write_to(&mut data, &ctx).unwrap();
    assert_eq!(&data[..], &[1]);
    data.clear();
    GraduateReply::Failure { reason: 0 }.write_to(&mut data, &ctx).unwrap();
    assert_eq!(&data[..], &[2, 0, 0]);
    data.clear();
    AcademyUpdate::Graduated {
        character_id: 0x12345678,
        kind: 0,
    }
    .write_to(&mut data, &ctx)
    .unwrap();
    assert_eq!(&data[..], &[4, 0x78, 0x56, 0x34, 0x12, 0]);
}
