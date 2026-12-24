use silkroad_protocol::academy::*;
use skrillax_serde::*;

#[test]
fn graduate_1696_request_reply_and_member_event() {
    let ctx = SerdeContext::default();
    for rating in 0..=4 {
        let mut bytes = &[rating][..];
        assert_eq!(AcademyGraduate::read_from(&mut bytes, &ctx).unwrap().rating, rating);
        assert!(bytes.is_empty());
    }
    assert!(AcademyGraduate::read_from(&mut &[][..], &ctx).is_err());
    let mut data = bytes::BytesMut::new();
    AcademyGraduateResponse(AcademyResult::Success).write_to(&mut data, &ctx).unwrap();
    assert_eq!(&data[..], &[1]);
    data.clear();
    AcademyGraduateResponse(AcademyResult::Failure { reason: 0 }).write_to(&mut data, &ctx).unwrap();
    assert_eq!(&data[..], &[2, 0, 0]);
    data.clear();
    AcademyUpdate::Graduated {
        id: 0x12345678,
        forced: false,
    }
    .write_to(&mut data, &ctx)
    .unwrap();
    assert_eq!(&data[..], &[4, 0x78, 0x56, 0x34, 0x12, 0]);
}
