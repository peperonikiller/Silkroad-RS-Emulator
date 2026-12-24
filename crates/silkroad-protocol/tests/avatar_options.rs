//! Exact bytes for the client functions named in `avatar_options.rs`.
use silkroad_protocol::avatar_options::{AvatarOptionReply, AvatarOptionRequest};
use silkroad_protocol::inventory::{ItemInfo, RentInfo};
use skrillax_serde::*;

fn wire(value: &impl Serialize) -> Vec<u8> {
    let mut buffer = bytes::BytesMut::new();
    value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
    buffer.to_vec()
}

fn read<T: Deserialize>(bytes: &[u8]) -> Result<T, SerializationError> {
    T::read_from(&mut &bytes[..], &SerdeContext::default())
}

#[test]
fn avatar_option_messages_match_the_client() {
    // 00D3E340
    let mut bytes = vec![19, 16, 0];
    bytes.extend(b"MATTR_AVATAR_STR");
    let request: AvatarOptionRequest = read(&bytes).unwrap();
    assert_eq!(request, AvatarOptionRequest { slot: 19, option: "MATTR_AVATAR_STR".into() });
    assert!(read::<AvatarOptionRequest>(&bytes[..10]).is_err());
    // 00DF83A0: result, a byte that is not 0, slot, then the item reader 01062340.
    let item = ItemInfo {
        rent: RentInfo::Empty,
        content: silkroad_protocol::inventory::ItemContentData::new_expendable(
            4,
            silkroad_protocol::inventory::ExpendableItemContentData::new(2),
        ),
    };
    let expected = [&[1, 1, 19][..], &wire(&item)].concat();
    assert_eq!(wire(&AvatarOptionReply::Success { granted: 1, slot: 19, item }), expected);
    assert_eq!(wire(&AvatarOptionReply::Failure { error: 0xe006 }), [2, 0x06, 0xe0]);
}
