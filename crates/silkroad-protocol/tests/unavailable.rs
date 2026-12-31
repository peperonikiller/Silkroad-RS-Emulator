//! Official 1.696 requests. Field order matters even when every request is refused.
use silkroad_protocol::unavailable::*;
use skrillax_serde::{Deserialize, SerdeContext};

fn read<T: Deserialize>(mut body: &[u8]) -> T {
    let value = T::read_from(&mut body, &SerdeContext::default()).unwrap();
    assert!(body.is_empty());
    value
}

#[test]
fn appraisal_and_inactive_npc_actions_use_the_world_id_first() {
    let npc = 0x12345678;
    let slot = 17;
    let body = &[0x78, 0x56, 0x34, 0x12, slot];
    assert_eq!(read::<GemAppraisalRequest>(body), GemAppraisalRequest { npc, slot });
    assert_eq!(read::<ModeThreeRequest>(body), ModeThreeRequest { npc, slot });
    assert_eq!(read::<LegacyNpcRequest>(&body[..4]), LegacyNpcRequest { npc });
    let storage = read::<FormerStorageRequest>(&[0x78, 0x56, 0x34, 0x12, 2, 0, b'A', b'B']);
    assert_eq!(storage.npc, npc);
    assert_eq!(storage.server, "AB");
}

#[test]
fn legacy_pairs_are_distinct_and_survey_has_no_body() {
    let pair = &[1, 0, 0, 0, 0, 1, 0, 0];
    assert_eq!(
        read::<LegacyContributionRequest>(pair),
        LegacyContributionRequest { first: 1, second: 256 }
    );
    assert_eq!(
        read::<StallEffectEndRequest>(pair),
        StallEffectEndRequest { first: 1, third: 256 }
    );
    assert_eq!(read::<JoinSurveyRequest>(&[]), JoinSurveyRequest);
}
