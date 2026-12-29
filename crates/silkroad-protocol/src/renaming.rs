//! 1.696 name changes at an NPC. Requests 0xd29f20 (check a name), 0xd2a770
//! (confirm) and 0xd2b060 (start), answer 0xdb7560.
use crate::typed_text::TypedText;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

pub const CHARACTER_NAME: u8 = 1;
pub const GUILD_NAME: u8 = 2;
/// The alias of a job (question at 0xdb7b92).
pub const JOB_ALIAS: u8 = 4;

/// Opens the window for the name.
pub const START: u8 = 1;
/// Asks whether the name can be used. The client then asks the player.
pub const CHECK: u8 = 2;
/// The player agreed. Carries no name.
pub const CONFIRM: u8 = 3;

/// Menu entries of the NPC, as bits of its option mask.
pub const NPC_MENU_BIT_CHARACTER_NAME: u8 = 34;
pub const NPC_MENU_BIT_GUILD_NAME: u8 = 35;
pub const NPC_MENU_BIT_JOB_ALIAS: u8 = 36;
pub const NPC_MENU_MASK: u64 = 1 << NPC_MENU_BIT_CHARACTER_NAME | 1 << NPC_MENU_BIT_GUILD_NAME | 1 << NPC_MENU_BIT_JOB_ALIAS;

pub mod reason {
    pub const NO_PERMIT: u16 = 1;
    pub const NAME_UNAVAILABLE: u16 = 0x8407;
    pub const GUILD_NAME_UNAVAILABLE: u16 = 0x8408;
    /// The name of a character cannot change under a job outfit. The client has
    /// no text for an alias, so an alias uses this one too.
    pub const OUTFIT_WORN: u16 = 0x8409;
    pub const ALIAS_UNAVAILABLE: u16 = 0x840A;
    pub const NO_ALIAS: u16 = 0x840B;
    /// The name of a guild cannot change under a job outfit.
    pub const GUILD_OUTFIT_WORN: u16 = 0x8411;
    /// In a party, listed for party matching or selling by consignment.
    pub const ENGAGED: u16 = 0x8410;
    pub const NOT_MASTER: u16 = 0x8412;
    /// Table 00DB86D0 of the reader 00DB7560.
    pub const GUILD_AT_WAR: u16 = 0x8413;
    pub const HOLDS_FORTRESS: u16 = 0x8414;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7517)]
pub struct RenameRequest {
    pub kind: u8,
    pub step: u8,
    /// Unique ID of the NPC in the talk window.
    pub npc: u32,
    #[silkroad(when = "step == 2")]
    pub name: Option<TypedText>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB517)]
pub struct RenameResponse {
    pub kind: u8,
    pub step: u8,
    result: u8,
    #[silkroad(when = "result == 1 && step == 2")]
    pub name: Option<String>,
    #[silkroad(when = "result == 2")]
    pub reason: Option<u16>,
}

impl RenameResponse {
    /// The client reads the name only for a checked one.
    pub fn success(kind: u8, step: u8, name: &str) -> Self {
        let name = (step == CHECK).then(|| name.to_owned());
        Self { kind, step, result: 1, name, reason: None }
    }

    pub fn failure(kind: u8, step: u8, reason: u16) -> Self {
        Self { kind, step, result: 2, name: None, reason: Some(reason) }
    }
}

pub(crate) fn register(builder: PacketRegistryBuilder) -> PacketRegistryBuilder {
    builder.register_incoming::<RenameRequest>().register_outgoing::<RenameResponse>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;

    fn bytes(value: impl Serialize) -> Vec<u8> {
        let mut buffer = BytesMut::new();
        value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
        buffer.to_vec()
    }

    #[test]
    fn requests_carry_a_name_only_when_it_is_checked() {
        for (wire, step, name) in [
            (&[1, 1, 9, 0, 0, 0][..], START, None),
            (&[1, 2, 9, 0, 0, 0, 3, 0, b'L', b'i', b'n'], CHECK, Some("Lin")),
            (&[1, 3, 9, 0, 0, 0], CONFIRM, None),
        ] {
            let request = RenameRequest { kind: CHARACTER_NAME, step, npc: 9, name: name.map(TypedText::from) };
            let mut reader = wire;
            let parsed = RenameRequest::read_from(&mut reader, &SerdeContext::default()).unwrap();
            assert_eq!((reader.len(), parsed), (0, request.clone()));
            assert_eq!(bytes(request), wire);
        }
    }

    /// The client sends one byte for each letter, in its own code page (here Windows-1252).
    #[test]
    fn a_name_with_letters_of_the_code_page_is_still_a_request() {
        let mut wire = &[4, 2, 9, 0, 0, 0, 5, 0, b'J', 0xF6, b'r', b'g', 0xE9][..];
        let request = RenameRequest::read_from(&mut wire, &SerdeContext::default()).unwrap();
        assert_eq!((wire.len(), request.kind, request.step, request.npc), (0, JOB_ALIAS, CHECK, 9));
        assert_eq!(request.name.as_deref(), Some("J\u{FFFD}rg\u{FFFD}"));
    }

    #[test]
    fn answers_match_what_the_client_reads() {
        assert_eq!(bytes(RenameResponse::success(2, START, "Lin")), [2, 1, 1]);
        assert_eq!(bytes(RenameResponse::success(1, CHECK, "Lin")), [1, 2, 1, 3, 0, b'L', b'i', b'n']);
        assert_eq!(bytes(RenameResponse::success(1, CONFIRM, "Lin")), [1, 3, 1]);
        assert_eq!(bytes(RenameResponse::failure(2, CHECK, reason::NOT_MASTER)), [2, 2, 2, 0x12, 0x84]);
    }
}
