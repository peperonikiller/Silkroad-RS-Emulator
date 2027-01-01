//! Exact bytes for the client functions named in `withdrawal.rs`.
use silkroad_protocol::withdrawal::*;
use skrillax_serde::*;

fn wire(value: &impl Serialize) -> Vec<u8> {
    let mut buffer = bytes::BytesMut::new();
    value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
    buffer.to_vec()
}

#[test]
fn recall_names_one_absolute_slot_and_refuses_with_a_word() {
    use skrillax_packet::Packet;
    assert_eq!(RecallRequest::ID, 0x74f8);
    assert_eq!(RecallReply::ID, 0xb4f8);
    let ctx = SerdeContext::default();
    assert_eq!(RecallRequest::read_from(&mut &[17][..], &ctx).unwrap(), RecallRequest { slot: 17 });
    assert!(RecallRequest::read_from(&mut &[][..], &ctx).is_err());
    for (error, low) in [(recall_codes::NOTHING_TO_RESET, 0x4c), (recall_codes::UNAVAILABLE, 0x3e), (recall_codes::BUSY, 0x1e)] {
        let reply = RecallReply::Failure { error };
        assert_eq!(wire(&reply), [2, low, 0x18]);
        assert_eq!(RecallReply::read_from(&mut &[2, low, 0x18][..], &ctx).unwrap(), reply);
    }
    assert_eq!(wire(&RecallReply::Success), [1]);
}

#[test]
fn withdrawal_messages_match_the_client() {
    let bytes = [0xf4u8, 0x0e, 0, 0, 0x39, 0x05, 0, 0, 2];
    // 00D481D0
    let request = WithdrawSkillRequest::read_from(&mut &bytes[..], &SerdeContext::default()).unwrap();
    assert_eq!(request, WithdrawSkillRequest { potion: 3828, skill: 1337, keep: 2 });
    // 00D42DE0
    let request = WithdrawMasteryRequest::read_from(&mut &bytes[..], &SerdeContext::default()).unwrap();
    assert_eq!(request, WithdrawMasteryRequest { potion: 3828, mastery: 1337, keep: 2 });
    assert!(WithdrawSkillRequest::read_from(&mut &bytes[..8], &SerdeContext::default()).is_err());
    // 00DCBC30
    assert_eq!(wire(&OpenWithdrawal), [0u8; 0]);
    // 00DCBAC0
    assert_eq!(wire(&WithdrawSkillReply::Success { skill: 1337 }), [1, 0x39, 5, 0, 0]);
    assert_eq!(wire(&WithdrawSkillReply::Failure { error: codes::NOT_LEARNED }), [2, 0x01, 0x78]);
    // 00DCB890
    assert_eq!(wire(&WithdrawMasteryReply::Success { mastery: 257, level: 4 }), [1, 1, 1, 0, 0, 4]);
    assert_eq!(wire(&WithdrawMasteryReply::Failure { error: codes::INVALID_LEVEL }), [2, 0x02, 0x78]);
}
