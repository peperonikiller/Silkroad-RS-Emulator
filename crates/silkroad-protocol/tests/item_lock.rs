//! Exact bytes for the client functions named in `item_lock.rs` and `avatar_options.rs`.
use silkroad_protocol::avatar_options::{AvatarOptionReply, AvatarOptionRequest};
use silkroad_protocol::inventory::{InventoryItemBindingData, ItemInfo, RentInfo};
use silkroad_protocol::item_lock::*;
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
fn lock_requests_match_the_client() {
    // 00885220
    assert_eq!(read::<LockToolRequest>(&[17]).unwrap(), LockToolRequest { slot: 17 });
    assert!(read::<LockToolRequest>(&[]).is_err());
    // 00F4AAB0 and 00F4C2A0
    assert_eq!(read::<LockCodeRequest>(&[]).unwrap(), LockCodeRequest);
    assert!(wire(&LockCodeRequest).is_empty());
    // 00D3E2A0
    assert!(wire(&LockCancel).is_empty());
    // 00D48050
    let request: LockRequest = read(&[17, 20, 4, 0, b'1', b'2', b'a', b'b']).unwrap();
    assert!(request == LockRequest { tool: 17, target: 20, code: "12ab".into() });
    assert!(read::<LockRequest>(&[17, 20, 4, 0, b'1']).is_err());
    assert!(!format!("{request:?}").contains("12ab"), "the code must not reach a log");
}

#[test]
fn lock_replies_match_the_client() {
    // 00E05C20
    assert_eq!(wire(&LockToolReply::Success { slot: 17 }), [1, 0, 17]);
    assert_eq!(wire(&LockToolReply::Failure { error: codes::BUSY }), [2, 0, 0x1e, 0x18]);
    // 00DFA040
    assert_eq!(wire(&LockCodeReply::Success), [1, 0]);
    assert_eq!(wire(&LockCodeReply::Failure { error: codes::CODE_NOT_SENT }), [2, 0, 0x07, 0xb4]);
    // 00DFD890
    assert_eq!(wire(&LockReply::Success { tool: 17, remaining: 3, target: 20 }), [1, 17, 3, 0, 0, 0, 20]);
    assert_eq!(wire(&LockReply::Failure { error: codes::WRONG_CODE }), [2, 0x07, 0x19]);
}

#[test]
fn the_lock_is_one_word_in_the_fourth_group_of_an_item() {
    // 01061B20 tests bits 16 to 31 of the word for 1.
    assert_eq!(wire(&InventoryItemBindingData::locked(true)), [4, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0]);
    assert_eq!(wire(&InventoryItemBindingData::locked(false)), [4, 0]);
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
