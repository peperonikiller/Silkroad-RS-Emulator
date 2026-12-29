//! Item links in chat lines of the official 1.696 client. See
//! docs/systems/item-links.md.
use crate::typed_text::TypedText;
use crate::chat::ChatTarget;
use crate::inventory::{ItemContentData, RentInfo};
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// Most links in one line (00C893D0, "You can link up to 3 items at once.").
pub const LINKS_PER_LINE: usize = 3;
/// A chat line holds a link as this character, the decimal link ID and
/// [`LINK_END`] (written by 00AE20C0, parsed by 00CEB3A0).
pub const LINK_START: char = '\u{2}';
pub const LINK_END: char = '\u{3}';

/// 00C8ACB8, Ctrl and a click on a bag item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x7505)]
pub struct ItemLinkCreate {
    /// Counted like every bag position on the wire. The first bag slot is 17.
    pub slot: u32,
    pub name: String,
}
crate::typed_text::read_typed!(ItemLinkCreate { slot: u32, name: TypedText });

/// 00DBDFA0. The client reads and drops the failure code.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB505)]
pub enum ItemLinkCreated {
    #[silkroad(value = 1)]
    Success { link: u64, name: String },
    #[silkroad(value = 0)]
    Failure { code: u16 },
}

/// 00A745F9 and 00CFD0D8, sent just before the chat line that holds the links.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7504)]
pub struct ItemLinkAnnounce {
    pub target: ChatTarget,
    #[silkroad(when = "matches!(target, ChatTarget::PrivateMessage)")]
    pub recipient: Option<TypedText>,
    pub links: Vec<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize)]
pub struct LinkedItem {
    pub link: u64,
    pub rent: RentInfo,
    pub content: ItemContentData,
}

/// 00DBDE10. The client keeps the items and draws waiting chat lines again.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB504)]
pub enum LinkedItems {
    #[silkroad(value = 1)]
    Success { items: Vec<LinkedItem> },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<ItemLinkCreate>()
        .register_incoming::<ItemLinkAnnounce>()
        .register_outgoing::<ItemLinkCreated>()
        .register_outgoing::<LinkedItems>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec_test::exact;
    use crate::inventory::ExpendableItemContentData;

    #[test]
    fn creating_a_link() {
        exact(0x7505, ItemLinkCreate { slot: 17, name: "Ring".into() }, b"\x11\0\0\0\x04\0Ring");
        exact(
            0xB505,
            ItemLinkCreated::Success { link: 0x0102, name: "Ring".into() },
            b"\x01\x02\x01\0\0\0\0\0\0\x04\0Ring",
        );
        exact(0xB505, ItemLinkCreated::Failure { code: 5 }, &[0, 5, 0]);
    }

    #[test]
    fn only_a_whisper_names_its_recipient() {
        exact(
            0x7504,
            ItemLinkAnnounce { target: ChatTarget::All, recipient: None, links: vec![7] },
            &[1, 1, 7, 0, 0, 0, 0, 0, 0, 0],
        );
        exact(
            0x7504,
            ItemLinkAnnounce { target: ChatTarget::PrivateMessage, recipient: Some("Bo".into()), links: vec![7, 8] },
            &[2, 2, 0, b'B', b'o', 2, 7, 0, 0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0],
        );
    }

    #[test]
    fn linked_items() {
        exact(
            0xB504,
            LinkedItems::Success {
                items: vec![LinkedItem {
                    link: 7,
                    rent: RentInfo::Empty,
                    content: ItemContentData::new_expendable(4, ExpendableItemContentData::new(5)),
                }],
            },
            // The count, the link, no rent, the item, then its amount.
            &[1, 1, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 0, 0, 5, 0],
        );
    }
}
