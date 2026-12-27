use silkroad_protocol::inventory::{OpenItemMall, OpenItemMallResponse, OpenItemMallResult, OpenSecureMall};
use skrillax_packet::Packet;
use skrillax_serde::*;

#[test]
fn https_f10_has_a_distinct_empty_request_and_native_reply() {
    assert_eq!(OpenItemMall::ID, 0x755d);
    assert_eq!(OpenSecureMall::ID, 0x75fd);
    assert_eq!(OpenItemMallResponse::ID, 0xb55d);
    let mut data = bytes::BytesMut::new();
    let ctx = SerdeContext::default();
    OpenSecureMall.write_to(&mut data, &ctx).unwrap();
    assert!(data.is_empty());
    let response = OpenItemMallResponse(OpenItemMallResult::Success {
        jid: 23,
        token: "Z".repeat(30),
    });
    response.write_to(&mut data, &ctx).unwrap();
    assert_eq!(&data[..7], &[1, 23, 0, 0, 0, 30, 0]);
    assert_eq!(&data[7..], &[b'Z'; 30]);
}
