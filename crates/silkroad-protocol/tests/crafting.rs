//! Exact bytes for the client functions named in `crafting.rs`.
use silkroad_protocol::crafting::*;
use skrillax_serde::*;

fn wire(value: &impl Serialize) -> Vec<u8> {
    let mut buffer = bytes::BytesMut::new();
    value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
    buffer.to_vec()
}

#[test]
fn recipe_messages_match_the_client() {
    // 00D42430
    let bytes = [7u8, 0, 0, 0, 5, 0, 0, 0, 2, 0, b'M', b'K'];
    let request = LearnRecipeRequest::read_from(&mut &bytes[..], &SerdeContext::default()).unwrap();
    assert_eq!(request, LearnRecipeRequest { npc: 7, recipe: 5, code: "MK".into() });
    assert!(LearnRecipeRequest::read_from(&mut &bytes[..11], &SerdeContext::default()).is_err());
    // 00DFE1E0
    let reply = LearnRecipeReply::Success { recipe: 5, code: "MK".into() };
    assert_eq!(wire(&reply), [1, 5, 0, 0, 0, 2, 0, b'M', b'K']);
    assert_eq!(wire(&LearnRecipeReply::Failure { error: codes::NOT_ENOUGH_GOLD }), [2, 0x04, 0x88]);
    // 00DF8680
    let known = KnownRecipes { recipes: vec![KnownRecipe { recipe: 5, cooldown: 0 }, KnownRecipe { recipe: 6, cooldown: 9 }] };
    assert_eq!(wire(&known), [2, 5, 0, 0, 0, 0, 0, 0, 0, 6, 0, 0, 0, 9, 0, 0, 0]);
}

#[test]
fn craft_messages_match_the_client() {
    // 00EE1460
    let bytes = [1u8, 5, 0, 0, 0, 2, 0, b'M', b'K', 3, 0x11, 0x12, 0x13, 4];
    let request = CraftRequest::read_from(&mut &bytes[..], &SerdeContext::default()).unwrap();
    assert_eq!(request, CraftRequest::Make { recipe: 5, code: "MK".into(), slots: vec![0x11, 0x12, 0x13], count: 4 });
    // 00D42270
    assert_eq!(CraftRequest::read_from(&mut &[2u8][..], &SerdeContext::default()).unwrap(), CraftRequest::Cancel);
    assert!(CraftRequest::read_from(&mut &[3u8][..], &SerdeContext::default()).is_err());
    // 00DFF680
    let finished = CraftReply::Accepted(CraftResult::Finished {
        success: 1,
        gained: vec![],
        spent: vec![SlotAmount { slot: 0x11, amount: 300 }, SlotAmount { slot: 0x12, amount: 0 }],
    });
    assert_eq!(wire(&finished), [1, 1, 1, 0, 2, 0x11, 0x2c, 1, 0x12, 0, 0]);
    assert_eq!(wire(&CraftReply::Accepted(CraftResult::Cancelled)), [1, 2]);
    assert_eq!(wire(&CraftReply::Failure { error: codes::BAG_FULL }), [2, 0x10, 0x88]);
}
