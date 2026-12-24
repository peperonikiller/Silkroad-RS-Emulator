use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;
use std::fmt::{Debug, Formatter};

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

#[derive(Clone, Deserialize, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x3535)]
pub struct TextCharacterInitialization {
    // TODO this should be raw
    pub characters: Vec<u64>,
}

impl Debug for TextCharacterInitialization {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TextCharacterInitialization {{ characters: <{}> }}",
            self.characters.len()
        )
    }
}

impl TextCharacterInitialization {
    pub fn new(characters: Vec<u64>) -> Self {
        TextCharacterInitialization { characters }
    }
}

#[derive(Clone, Packet, Debug)]
#[packet(opcode = 0x3026)]
pub struct ChatUpdate {
    pub source: ChatSource,
    pub message: String,
}

// In 1.696 the type-7 arm at 00D9A95D reads a byte count and converts
// UTF-8 with code page 65001. Keep existing chat encodings independent.
#[derive(Deserialize)]
struct NoticeBody {
    text: String,
}

#[derive(Deserialize)]
struct ChatBody {
    #[silkroad(size = 2)]
    text: String,
}

impl ByteSize for ChatUpdate {
    fn byte_size(&self) -> usize {
        self.source.byte_size() + 2 + if matches!(self.source, ChatSource::Notice) {
            self.message.len()
        } else {
            self.message.encode_utf16().count() * 2
        }
    }
}

impl Serialize for ChatUpdate {
    fn write_to(&self, writer: &mut bytes::BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        let notice = matches!(self.source, ChatSource::Notice);
        let actual = if notice { self.message.len() } else { self.message.encode_utf16().count() };
        let length = u16::try_from(actual).map_err(|_| SerializationError::LengthOutOfRange {
            field: "message", actual, maximum: u64::from(u16::MAX), width: 2,
        })?;
        self.source.write_to(writer, ctx)?;
        length.write_to(writer, ctx)?;
        if notice {
            writer.extend_from_slice(self.message.as_bytes());
        } else {
            for unit in self.message.encode_utf16() {
                unit.write_to(writer, ctx)?;
            }
        }
        Ok(())
    }
}

impl Deserialize for ChatUpdate {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T, ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let source = ChatSource::read_from(reader, ctx)?;
        let message = if matches!(source, ChatSource::Notice) {
            NoticeBody::read_from(reader, ctx)?.text
        } else {
            ChatBody::read_from(reader, ctx)?.text
        };
        Ok(Self { source, message })
    }
}

impl ChatUpdate {
    pub fn new(source: ChatSource, message: String) -> Self {
        ChatUpdate { source, message }
    }
}

#[test]
fn notice_has_no_sender_and_a_utf8_byte_count() {
    let ctx = SerdeContext::default();
    for (source, expected) in [
        (ChatSource::Notice, vec![7, 3, 0, b'A', 0xc3, 0xa9]),
        (ChatSource::All { sender: 53 }, vec![1, 53, 0, 0, 0, 2, 0, b'A', 0, 0xe9, 0]),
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

#[derive(Clone, Deserialize, ByteSize, Serialize, Packet, Debug)]
#[packet(opcode = 0x7025)]
pub struct ChatMessage {
    pub target: ChatTarget,
    pub index: u8,
    pub contains_link: bool,
    pub unknown: u8,
    #[silkroad(when = "matches!(target, ChatTarget::PrivateMessage)")]
    pub recipient: Option<String>,
    #[silkroad(size = 2)]
    pub message: String,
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
            .register::<TextCharacterInitialization>()
    }
}
