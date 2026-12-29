//! 1.696 block lists. Request 0xd3cb10, reply 0xdf8bf0. The lists themselves
//! arrive with the character: 0xdd82d0, 0xddcf90 and 0xdd9840.
use skrillax_packet::Packet;
use skrillax_serde::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum BlockKind {
    #[silkroad(value = 0)]
    Mail,
    #[silkroad(value = 1)]
    Whisper,
    #[silkroad(value = 2)]
    PartyMatching,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum BlockAction {
    #[silkroad(value = 0)]
    Add,
    #[silkroad(value = 1)]
    Remove,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x730d)]
pub struct BlockRequest {
    pub kind: BlockKind,
    pub action: BlockAction,
    pub name: String,
}
crate::typed_text::read_typed!(BlockRequest { kind: BlockKind, action: BlockAction, name: TypedText });

/// The texts that 0xdf8bf0 shows for each code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum BlockError {
    #[silkroad(value = 1)]
    Failed,
    #[silkroad(value = 4)]
    Yourself,
    #[silkroad(value = 5)]
    UnknownCharacter,
    #[silkroad(value = 6)]
    AlreadyBlocked,
    #[silkroad(value = 7)]
    ListFull,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum BlockResult {
    #[silkroad(value = 1)]
    Success { name: String },
    #[silkroad(value = 2)]
    Failure { error: BlockError },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xb30d)]
pub struct BlockReply {
    pub kind: BlockKind,
    pub action: BlockAction,
    pub result: BlockResult,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_match_the_writer_at_d3cb10() {
        let ctx = SerdeContext::default();
        let mut wire = &[1u8, 0, 3, 0, b'B', b'o', b'b'][..];
        let request = BlockRequest::read_from(&mut wire, &ctx).unwrap();
        assert!(wire.is_empty());
        assert_eq!((request.kind, request.action, request.name.as_str()), (BlockKind::Whisper, BlockAction::Add, "Bob"));
        for bad in [&[3u8, 0, 0, 0][..], &[0, 2, 0, 0], &[0, 0, 4, 0, b'B']] {
            assert!(BlockRequest::read_from(&mut &bad[..], &ctx).is_err());
        }
    }

    #[test]
    fn replies_match_the_reader_at_df8bf0() {
        let ctx = SerdeContext::default();
        let bytes = |result| {
            let mut bytes = bytes::BytesMut::new();
            BlockReply { kind: BlockKind::PartyMatching, action: BlockAction::Remove, result }.write_to(&mut bytes, &ctx).unwrap();
            bytes.to_vec()
        };
        assert_eq!(bytes(BlockResult::Success { name: "Bob".into() }), [2, 1, 1, 3, 0, b'B', b'o', b'b']);
        assert_eq!(bytes(BlockResult::Failure { error: BlockError::ListFull }), [2, 1, 2, 7]);
    }
}
