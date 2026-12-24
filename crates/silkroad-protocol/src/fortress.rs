//! Fortresses in iSRO 1.696: the list of owners, returning to the own fortress
//! and the tax window. docs/systems/fortress-war.md has every other layout.
//! Each layout names the client function that writes or reads it.
use bytes::BytesMut;
use skrillax_packet::Packet;
use skrillax_serde::*;

/// "Management" of the fortress manager (00D20DE0).
pub const NPC_MENU_BIT_MANAGER: u8 = 0x33;
/// Bit of `FortressNews::List::state` for the time in which taxes can be managed.
pub const TAX_PERIOD: u8 = 4;

/// Writer 00D3F980.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x705d)]
pub struct FortressReturn {
    pub fortress: u32,
}

/// Reader 00DEB1C0. The client asserts on any other first byte, so there is no
/// reply for a success. The teleport follows instead.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb05d)]
pub enum FortressReturnReply {
    #[silkroad(value = 2)]
    Failure { error: u16 },
}

/// Writer 00D3F1E0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x705e)]
pub struct ManageRequest {
    /// Unique ID of the manager.
    pub npc: u32,
    pub action: Manage,
}

/// What the menu of the fortress manager can send.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub enum Manage {
    #[silkroad(value = 0)]
    Tax { fortress: u32 },
    #[silkroad(value = 1)]
    SetRate { fortress: u32, rate: i16 },
    #[silkroad(value = 2)]
    Levy { fortress: u32, amount: u64 },
    #[silkroad(value = 3)]
    Employed { fortress: u32 },
    #[silkroad(value = 4)]
    Employ { fortress: u32, npc: u8 },
    #[silkroad(value = 5)]
    Schedule { fortress: u32 },
    #[silkroad(value = 0x19)]
    Introduction { fortress: u32 },
    /// The text is written by 00D3B490.
    #[silkroad(value = 0x1a)]
    SetIntroduction {
        fortress: u32,
        #[silkroad(size = 2)]
        text: String,
    },
    #[silkroad(value = 0x1b)]
    Blessings { fortress: u32 },
    #[silkroad(value = 0x1c)]
    Bless { fortress: u32, buff: u32 },
    #[silkroad(value = 0x1d)]
    Cave { fortress: u32 },
    #[silkroad(value = 0x1e)]
    OpenCave { fortress: u32 },
}

impl Manage {
    pub fn kind(&self) -> u8 {
        match self {
            Self::Tax { .. } => 0,
            Self::SetRate { .. } => 1,
            Self::Levy { .. } => 2,
            Self::Employed { .. } => 3,
            Self::Employ { .. } => 4,
            Self::Schedule { .. } => 5,
            Self::Introduction { .. } => 0x19,
            Self::SetIntroduction { .. } => 0x1a,
            Self::Blessings { .. } => 0x1b,
            Self::Bless { .. } => 0x1c,
            Self::Cave { .. } => 0x1d,
            Self::OpenCave { .. } => 0x1e,
        }
    }

    pub fn fortress(&self) -> u32 {
        match *self {
            Self::Tax { fortress }
            | Self::SetRate { fortress, .. }
            | Self::Levy { fortress, .. }
            | Self::Employed { fortress }
            | Self::Employ { fortress, .. }
            | Self::Schedule { fortress }
            | Self::Introduction { fortress }
            | Self::SetIntroduction { fortress, .. }
            | Self::Blessings { fortress }
            | Self::Bless { fortress, .. }
            | Self::Cave { fortress }
            | Self::OpenCave { fortress } => fortress,
        }
    }
}

/// Reader 00DA3E40: u8 kind, u8 result, then the body of that kind.
#[derive(Clone, Debug, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb05e)]
pub enum ManageReply {
    Tax { fortress: u32, rate: i16, income: u64 },
    Rate { rate: i16 },
    Levied { amount: u64 },
    /// Bits of the employed people.
    Employed { mask: u8 },
    Introduction { fortress: u32, text: String },
    IntroductionSaved,
    Refused { kind: u8, error: u16 },
}

#[derive(Serialize, ByteSize)]
struct WireIntroduction {
    fortress: u32,
    #[silkroad(size = 2)]
    text: String,
}

impl ByteSize for ManageReply {
    fn byte_size(&self) -> usize {
        2 + match self {
            Self::Tax { .. } => 14,
            Self::Rate { .. } | Self::Refused { .. } => 2,
            Self::Levied { .. } => 8,
            Self::Employed { .. } => 1,
            Self::Introduction { fortress, text } => {
                WireIntroduction { fortress: *fortress, text: text.clone() }.byte_size()
            },
            Self::IntroductionSaved => 0,
        }
    }
}

impl Serialize for ManageReply {
    fn write_to(&self, writer: &mut BytesMut, ctx: &SerdeContext) -> Result<(), SerializationError> {
        match self {
            Self::Tax { fortress, rate, income } => {
                [0u8, 1].write_to(writer, ctx)?;
                fortress.write_to(writer, ctx)?;
                rate.write_to(writer, ctx)?;
                income.write_to(writer, ctx)
            },
            Self::Rate { rate } => {
                [1u8, 1].write_to(writer, ctx)?;
                rate.write_to(writer, ctx)
            },
            Self::Levied { amount } => {
                [2u8, 1].write_to(writer, ctx)?;
                amount.write_to(writer, ctx)
            },
            Self::Employed { mask } => [3u8, 1, *mask].write_to(writer, ctx),
            Self::Introduction { fortress, text } => {
                [0x19u8, 1].write_to(writer, ctx)?;
                WireIntroduction { fortress: *fortress, text: text.clone() }.write_to(writer, ctx)
            },
            Self::IntroductionSaved => [0x1au8, 1].write_to(writer, ctx),
            Self::Refused { kind, error } => {
                [*kind, 2].write_to(writer, ctx)?;
                error.write_to(writer, ctx)
            },
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
pub struct FortressRow {
    pub fortress: u32,
    /// Empty while nobody owns it.
    pub guild: String,
    pub guild_id: u32,
    pub master: String,
    #[silkroad(size = 2)]
    pub introduction: String,
    pub crest: u32,
    pub alliance: u32,
    pub alliance_crest: u32,
    /// Seconds until the gates open again after a conquest.
    pub entry: Option<u32>,
    /// Seconds until the heart can be attacked.
    pub heart: Option<u32>,
}

/// Reader 00DE6FF0.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x385f)]
pub enum FortressNews {
    #[silkroad(value = 0)]
    List {
        #[silkroad(size = 1)]
        fortresses: Vec<FortressRow>,
        state: u8,
        /// The fortress that the own guild applied for.
        applied: u32,
    },
    #[silkroad(value = 7)]
    TaxRate { fortress: u32, rate: i16 },
    #[silkroad(value = 0x1a)]
    Introduction {
        fortress: u32,
        #[silkroad(size = 2)]
        text: String,
    },
}

/// Texts of `B05E` (category 0x1c), of the gates (`B05A`) and of `B05D` (0x1d).
pub mod codes {
    pub const NOT_MASTER: u16 = 0x2807;
    pub const NOT_THIS_PERIOD: u16 = 0x2808;
    pub const RATE_NOT_ALLOWED: u16 = 0x2815;
    pub const NO_APPLICATION: u16 = 0x2813;
    pub const SAME_RATE: u16 = 0x2838;
    pub const WRONG_STATE: u16 = 0x2839;
    pub const INTRODUCTION_TOO_LONG: u16 = 0x283f;

    pub const GATE_JOB_UNIFORM: u16 = 0x1c1a;
    pub const GATE_NOT_OWNER: u16 = 0x1c1d;

    pub const RETURN_JOB_UNIFORM: u16 = 0x7c06;
    pub const RETURN_NO_FORTRESS: u16 = 0x7c07;
    pub const RETURN_NOT_YET: u16 = 0x7c08;
    pub const RETURN_NOT_ALLOWED: u16 = 0x7c09;
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<FortressReturn>()
        .register_incoming::<ManageRequest>()
        .register_outgoing::<FortressReturnReply>()
        .register_outgoing::<ManageReply>()
        .register_outgoing::<FortressNews>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn wire<T: Serialize + ByteSize>(value: &T) -> Vec<u8> {
        let mut bytes = BytesMut::new();
        value.write_to(&mut bytes, &SerdeContext::default()).unwrap();
        assert_eq!(value.byte_size(), bytes.len());
        bytes.to_vec()
    }

    fn read<T: Deserialize + Serialize + ByteSize>(bytes: &[u8]) -> T {
        let value = T::read_from(&mut Cursor::new(bytes), &SerdeContext::default()).unwrap();
        assert_eq!(wire(&value), bytes);
        value
    }

    /// 00D3F980 and 00DEB1C0.
    #[test]
    fn return_layouts() {
        assert_eq!(read::<FortressReturn>(&[3, 0, 0, 0]).fortress, 3);
        assert_eq!(wire(&FortressReturnReply::Failure { error: codes::RETURN_NOT_YET }), [2, 0x08, 0x7c]);
    }

    /// 00D3F1E0.
    #[test]
    fn manager_requests() {
        let action = |bytes: &[u8]| {
            let request: ManageRequest = read(&[&[9, 0, 0, 0], bytes].concat());
            assert_eq!((request.npc, request.action.kind(), request.action.fortress()), (9, bytes[0], 1));
            request.action
        };
        action(&[0, 1, 0, 0, 0]);
        assert_eq!(action(&[1, 1, 0, 0, 0, 0xec, 0xff]), Manage::SetRate { fortress: 1, rate: -20 });
        assert_eq!(action(&[2, 1, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0]), Manage::Levy { fortress: 1, amount: 5 });
        action(&[3, 1, 0, 0, 0]);
        action(&[4, 1, 0, 0, 0, 2]);
        action(&[5, 1, 0, 0, 0]);
        action(&[0x19, 1, 0, 0, 0]);
        assert_eq!(
            action(&[0x1a, 1, 0, 0, 0, 2, 0, b'h', 0, 0xe9, 0]),
            Manage::SetIntroduction { fortress: 1, text: "h\u{e9}".into() }
        );
        action(&[0x1b, 1, 0, 0, 0]);
        action(&[0x1c, 1, 0, 0, 0, 7, 0, 0, 0]);
        action(&[0x1d, 1, 0, 0, 0]);
        action(&[0x1e, 1, 0, 0, 0]);
    }

    /// 00DA3E40.
    #[test]
    fn manager_replies() {
        let tax = ManageReply::Tax { fortress: 1, rate: 10, income: 256 };
        assert_eq!(wire(&tax), [0, 1, 1, 0, 0, 0, 10, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(wire(&ManageReply::Rate { rate: 10 }), [1, 1, 10, 0]);
        assert_eq!(wire(&ManageReply::Levied { amount: 5 }), [2, 1, 5, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(wire(&ManageReply::Employed { mask: 0 }), [3, 1, 0]);
        let text = ManageReply::Introduction { fortress: 1, text: "h\u{e9}".into() };
        assert_eq!(wire(&text), [0x19, 1, 1, 0, 0, 0, 2, 0, b'h', 0, 0xe9, 0]);
        assert_eq!(wire(&ManageReply::IntroductionSaved), [0x1a, 1]);
        assert_eq!(wire(&ManageReply::Refused { kind: 4, error: codes::NOT_MASTER }), [4, 2, 0x07, 0x28]);
    }

    /// 00DE6FF0.
    #[test]
    fn news() {
        let owned = FortressRow {
            fortress: 1,
            guild: "Ab".into(),
            guild_id: 7,
            master: "C".into(),
            introduction: "h".into(),
            alliance: 8,
            entry: Some(9),
            ..Default::default()
        };
        let free = FortressRow { fortress: 3, ..Default::default() };
        let list = FortressNews::List { fortresses: vec![owned, free], state: TAX_PERIOD, applied: 0 };
        #[rustfmt::skip]
        assert_eq!(wire(&list), [
            0, 2,
            1, 0, 0, 0, 2, 0, b'A', b'b', 7, 0, 0, 0, 1, 0, b'C', 1, 0, b'h', 0,
            0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 1, 9, 0, 0, 0, 0,
            3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            4, 0, 0, 0, 0,
        ]);
        assert_eq!(wire(&FortressNews::TaxRate { fortress: 1, rate: 10 }), [7, 1, 0, 0, 0, 10, 0]);
        assert_eq!(
            wire(&FortressNews::Introduction { fortress: 1, text: "h".into() }),
            [0x1a, 1, 0, 0, 0, 1, 0, b'h', 0]
        );
    }
}
