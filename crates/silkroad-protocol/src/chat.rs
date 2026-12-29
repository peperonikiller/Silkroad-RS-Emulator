use crate::typed_text::TypedText;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

#[derive(Clone, Eq, PartialEq, PartialOrd, Copy, Debug, Serialize, ByteSize, Deserialize)]
pub enum ChatTarget {
    #[silkroad(value = 1)]
    All,
    #[silkroad(value = 3)]
    AllGm,
    #[silkroad(value = 13)]
    NPC,
    #[silkroad(value = 2)]
    PrivateMessage,
    #[silkroad(value = 4)]
    Party,
    #[silkroad(value = 5)]
    Guild,
    #[silkroad(value = 6)]
    Global,
    #[silkroad(value = 9)]
    Stall,
    #[silkroad(value = 11)]
    Union,
    #[silkroad(value = 16)]
    Academy,
    #[silkroad(value = 7)]
    Notice,
    /// A line that starts with `^` (00A72B52). The client asks for a party first
    /// and shows it as "Party", like kind 4. Who should read it is unknown. It
    /// must be readable, or the player is disconnected.
    #[silkroad(value = 18)]
    Unidentified,
}

#[derive(Clone, ByteSize, Serialize, Deserialize, Debug)]
pub enum ChatSource {
    #[silkroad(value = 1)]
    All { sender: u32 },
    #[silkroad(value = 3)]
    AllGm { sender: u32 },
    #[silkroad(value = 13)]
    NPC { sender: u32 },
    #[silkroad(value = 2)]
    PrivateMessage { sender: String },
    #[silkroad(value = 4)]
    Party { sender: String },
    #[silkroad(value = 5)]
    Guild { sender: String },
    #[silkroad(value = 6)]
    Global { sender: String },
    #[silkroad(value = 9)]
    Stall { sender: String },
    #[silkroad(value = 11)]
    Union { sender: String },
    #[silkroad(value = 16)]
    Academy { sender: String },
    #[silkroad(value = 7)]
    Notice,
}

impl ChatSource {
    pub fn all(sender: u32) -> Self {
        ChatSource::All { sender }
    }

    pub fn allgm(sender: u32) -> Self {
        ChatSource::AllGm { sender }
    }

    pub fn npc(sender: u32) -> Self {
        ChatSource::NPC { sender }
    }

    pub fn privatemessage(sender: String) -> Self {
        ChatSource::PrivateMessage { sender }
    }

    pub fn party(sender: String) -> Self {
        ChatSource::Party { sender }
    }

    pub fn guild(sender: String) -> Self {
        ChatSource::Guild { sender }
    }

    pub fn global(sender: String) -> Self {
        ChatSource::Global { sender }
    }

    pub fn stall(sender: String) -> Self {
        ChatSource::Stall { sender }
    }

    pub fn union(sender: String) -> Self {
        ChatSource::Union { sender }
    }

    pub fn academy(sender: String) -> Self {
        ChatSource::Academy { sender }
    }

    pub fn system() -> Self {
        ChatSource::Global {
            sender: String::from("System"),
        }
    }
}

#[derive(Copy, Clone, Serialize, ByteSize, Deserialize, Debug)]
#[silkroad(size = 2)]
pub enum ChatErrorCode {
    #[silkroad(value = 3)]
    InvalidTarget,
    #[silkroad(value = 0x2006)]
    WhisperMuted,
    #[silkroad(value = 0x2008)]
    InvalidCommand,
    /// "Cannot use the Ally Chat because the selected guild is not your ally."
    #[silkroad(value = 0x200b)]
    NotAllied,
    /// "You do not have union chatting authority, so you cannot chat."
    #[silkroad(value = 0x200e)]
    NoUnionChatRight,
}

#[derive(Clone, Copy, Serialize, ByteSize, Deserialize, Debug)]
pub enum ChatMessageResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { code: ChatErrorCode },
}

impl ChatMessageResult {
    pub fn error(code: ChatErrorCode) -> Self {
        ChatMessageResult::Failure { code }
    }
}

#[derive(Clone, Serialize, ByteSize, Packet, Deserialize, Debug)]
#[packet(opcode = 0x3026)]
pub struct ChatUpdate {
    pub source: ChatSource,
    /// A u16 number of bytes, then UTF-8. 00A0BB40 reads exactly that many
    /// bytes and 005986D0 converts them with code page 65001.
    pub message: String,
}

impl ChatUpdate {
    pub fn new(source: ChatSource, message: String) -> Self {
        ChatUpdate { source, message }
    }
}

#[cfg(test)]
#[test]
fn notice_has_no_sender_and_a_utf8_byte_count() {
    let ctx = SerdeContext::default();
    for (source, expected) in [
        (ChatSource::Notice, vec![7, 3, 0, b'A', 0xc3, 0xa9]),
        (ChatSource::All { sender: 53 }, vec![1, 53, 0, 0, 0, 3, 0, b'A', 0xc3, 0xa9]),
    ] {
        let update = ChatUpdate::new(source, "Aé".into());
        let mut data = bytes::BytesMut::new();
        update.write_to(&mut data, &ctx).unwrap();
        assert_eq!(&data[..], expected);
        assert_eq!(data.len(), update.byte_size());
        assert_eq!(ChatUpdate::read_from(&mut &data[..], &ctx).unwrap().message, "Aé");
        assert!(ChatUpdate::read_from(&mut &data[..data.len()-1], &ctx).is_err());
    }
}

#[derive(Clone, Packet, Debug)]
#[packet(opcode = 0x7025)]
pub struct ChatMessage {
    pub target: ChatTarget,
    pub index: u8,
    /// On the wire this is the number of links, up to three (00A75A9D).
    pub contains_link: bool,
    pub unknown: u8,
    pub recipient: Option<String>,
    pub message: String,
}

#[derive(Deserialize, ByteSize, Serialize)]
struct ChatMessageWire {
    target: ChatTarget,
    index: u8,
    links: u8,
    unknown: u8,
    #[silkroad(when = "matches!(target, ChatTarget::PrivateMessage)")]
    recipient: Option<TypedText>,
    /// A u16 number of bytes, then UTF-8 (005982D0, 0087A4E0).
    message: String,
}

impl From<&ChatMessage> for ChatMessageWire {
    fn from(chat: &ChatMessage) -> Self {
        ChatMessageWire {
            target: chat.target,
            index: chat.index,
            links: chat.contains_link.into(),
            unknown: chat.unknown,
            recipient: chat.recipient.as_deref().map(TypedText::from),
            message: chat.message.clone(),
        }
    }
}

impl ByteSize for ChatMessage {
    fn byte_size(&self) -> usize {
        ChatMessageWire::from(self).byte_size()
    }
}

impl Serialize for ChatMessage {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        ChatMessageWire::from(self).write_to(writer, ctx)
    }
}

impl Deserialize for ChatMessage {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let wire = ChatMessageWire::read_from(reader, ctx)?;
        Ok(ChatMessage {
            target: wire.target,
            index: wire.index,
            contains_link: wire.links != 0,
            unknown: wire.unknown,
            recipient: wire.recipient.map(String::from),
            message: wire.message,
        })
    }
}

/// What follows the item word of 704C for a global chat scroll (00889000): a
/// u8 number of links, a u16 number of bytes and the text in UTF-8. The number
/// is the one that the 7504 before it carries (00CFD13F, 00CFD26D).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlobalChatText {
    pub links: u8,
    pub text: String,
}

impl GlobalChatText {
    pub fn encode(&self) -> Vec<u8> {
        let mut extra = vec![self.links];
        extra.extend_from_slice(&(self.text.len() as u16).to_le_bytes());
        extra.extend_from_slice(self.text.as_bytes());
        extra
    }

    pub fn parse(extra: &[u8]) -> Option<Self> {
        let [links @ 0..=3, low, high, text @ ..] = extra else { return None };
        if text.len() != usize::from(u16::from_le_bytes([*low, *high])) {
            return None;
        }
        Some(Self { links: *links, text: std::str::from_utf8(text).ok()?.into() })
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, ByteSize, Packet, Debug)]
#[packet(opcode = 0xB025)]
pub struct ChatMessageResponse {
    pub result: ChatMessageResult,
    pub target: ChatTarget,
    pub index: u8,
}

impl ChatMessageResponse {
    pub fn new(result: ChatMessageResult, target: ChatTarget, index: u8) -> Self {
        ChatMessageResponse { result, target, index }
    }
}

pub trait ChatPacketRegistryExt {
    fn register_chat_packets(self) -> Self;
}

impl ChatPacketRegistryExt for PacketRegistryBuilder {
    fn register_chat_packets(self) -> Self {
        self.register::<ChatMessage>()
            .register::<ChatMessageResponse>()
            .register::<ChatUpdate>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 00A75A21 writes the kind, the index, the number of links and one more
    /// byte. A line with two or three links must not be dropped.
    #[test]
    fn a_line_with_several_links_is_read() {
        for links in 0..=3 {
            let wire = [1, 7, links, 0, 2, 0, b'h', b'i'];
            let chat = ChatMessage::read_from(&mut &wire[..], &SerdeContext::default()).unwrap();
            assert_eq!((chat.index, chat.contains_link, chat.message.as_str()), (7, links != 0, "hi"));
        }
        crate::codec_test::exact(
            0x7025,
            ChatMessage {
                target: ChatTarget::PrivateMessage,
                index: 7,
                contains_link: true,
                unknown: 0,
                recipient: Some("Bo".into()),
                message: "hi".into(),
            },
            &[2, 7, 1, 0, 2, 0, b'B', b'o', 2, 0, b'h', b'i'],
        );
    }

    /// 00D9A3D0 reads both kinds as sender and text, 00D99CB0 the codes.
    #[test]
    fn alliance_and_academy_lines_carry_the_sender_name() {
        for (kind, source) in [(11, ChatSource::union("Bo".into())), (16, ChatSource::academy("Bo".into()))] {
            let expected = [kind, 2, 0, b'B', b'o', 2, 0, b'h', b'i'];
            crate::codec_test::exact(0x3026, ChatUpdate::new(source, "hi".into()), &expected);
        }
        for (code, low) in [(ChatErrorCode::NotAllied, 0x0b), (ChatErrorCode::NoUnionChatRight, 0x0e)] {
            let reply = ChatMessageResponse::new(ChatMessageResult::error(code), ChatTarget::Union, 7);
            crate::codec_test::exact(0xb025, reply, &[2, low, 0x20, 11, 7]);
        }
    }

    #[test]
    fn a_global_line_is_the_end_of_an_item_use() {
        let line = GlobalChatText { links: 1, text: "h\u{e9}".into() };
        let wire = [1, 3, 0, b'h', 0xc3, 0xa9];
        assert_eq!(line.encode(), wire);
        assert_eq!(GlobalChatText::parse(&wire), Some(line));
        for broken in [&wire[..5], &wire[..2], &[], &[4, 0, 0], &[0, 1, 0, 0xff], &[0, 0, 0, 0]] {
            assert_eq!(GlobalChatText::parse(broken), None, "{broken:?}");
        }
        let update = ChatUpdate::new(ChatSource::global("Bo".into()), "hi".into());
        crate::codec_test::exact(0x3026, update, &[6, 2, 0, b'B', b'o', 2, 0, b'h', b'i']);
    }

    /// The length counts bytes, also for text outside ASCII.
    #[test]
    fn chat_text_is_utf8_in_both_directions() {
        let line = "h\u{e9} \u{ac00}";
        let mut expected = vec![7, 7, 0];
        expected.extend_from_slice(line.as_bytes());
        crate::codec_test::exact(0x3026, ChatUpdate::new(ChatSource::Notice, line.into()), &expected);

        let mut wire = vec![18, 1, 0, 0, 7, 0];
        wire.extend_from_slice(line.as_bytes());
        let mut rest = &wire[..];
        let chat = ChatMessage::read_from(&mut rest, &SerdeContext::default()).unwrap();
        assert_eq!((chat.target, chat.message.as_str(), rest.len()), (ChatTarget::Unidentified, line, 0));
    }
}
