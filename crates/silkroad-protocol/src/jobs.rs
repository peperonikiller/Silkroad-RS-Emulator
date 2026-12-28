//! Native 1.696 job messages. See docs/systems/jobs.md.
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, SerializationError, Serialize};

/// A text in the code page of the client. The server cannot know which one that is, so it only
/// reads ASCII and UTF-8. Every other byte becomes U+FFFD, and the request still gets its answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, ByteSize)]
pub struct TypedText(String);

impl std::ops::Deref for TypedText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl From<&str> for TypedText {
    fn from(text: &str) -> Self {
        Self(text.to_owned())
    }
}

impl Deserialize for TypedText {
    fn read_from<T: std::io::Read + skrillax_serde::__internal::byteorder::ReadBytesExt>(
        reader: &mut T,
        ctx: &SerdeContext,
    ) -> Result<Self, SerializationError> {
        let mut bytes = vec![0; u16::read_from(reader, ctx)?.into()];
        reader.read_exact(&mut bytes)?;
        Ok(Self(String::from_utf8_lossy(&bytes).into_owned()))
    }
}

/// Every action names the NPC whose menu was used.
#[derive(Clone, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x7533)]
pub enum JobRequest {
    /// 00D41510
    #[silkroad(value = 1)]
    Leave { npc: u32 },
    /// 00D413B0
    #[silkroad(value = 2)]
    SetAlias { npc: u32, alias: TypedText },
    /// 00D412E0
    #[silkroad(value = 3)]
    Promote { npc: u32 },
    /// 00D41050
    #[silkroad(value = 4)]
    OpenInvestment { npc: u32 },
    /// 00D41120
    #[silkroad(value = 5)]
    Invest { npc: u32, slot: u8 },
    /// 00D41210
    #[silkroad(value = 6)]
    SettleInvestment { npc: u32 },
    /// 00D415E0
    #[silkroad(value = 7)]
    StartTargetTrade { npc: u32 },
    /// 00D416B0
    #[silkroad(value = 8)]
    FinishTargetTrade { npc: u32 },
}

impl JobRequest {
    pub fn npc(&self) -> u32 {
        match *self {
            Self::Leave { npc }
            | Self::SetAlias { npc, .. }
            | Self::Promote { npc }
            | Self::OpenInvestment { npc }
            | Self::Invest { npc, .. }
            | Self::SettleInvestment { npc }
            | Self::StartTargetTrade { npc }
            | Self::FinishTargetTrade { npc } => npc,
        }
    }

    pub fn action(&self) -> u8 {
        match self {
            Self::Leave { .. } => 1,
            Self::SetAlias { .. } => 2,
            Self::Promote { .. } => 3,
            Self::OpenInvestment { .. } => 4,
            Self::Invest { .. } => 5,
            Self::SettleInvestment { .. } => 6,
            Self::StartTargetTrade { .. } => 7,
            Self::FinishTargetTrade { .. } => 8,
        }
    }
}

/// The client stops on any code that is not in its own list (group 17 at
/// 00CDAAB1). Only codes from that list may be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum JobError {
    InvalidTarget = 0x0003,
    TooFar = 0x0004,
    InvalidOperation = 0x0005,
    OutfitWorn = 0x9008,
    OutfitNeeded = 0x9009,
    NoJob = 0x9011,
    AliasTaken = 0x9012,
    AliasNotAllowed = 0x9013,
    /// Any character of the account wears an outfit.
    LeaveWithOutfit = 0x9014,
    TransportOut = 0x9016,
    /// A trading session is not finished: a transport still carries goods.
    TradeUnfinished = 0x9018,
    PromotionLevel = 0x9019,
    PromotionGold = 0x9020,
    PromotionItems = 0x9021,
    NotEnoughGold = 0x9022,
    /// No special goods boxes for a target trade.
    NoSpecialBoxes = 0x9034,
    /// There was no target trade.
    NoTargetTrade = 0x9036,
    /// The time for investments is over.
    InvestmentClosed = 0x9048,
    /// A consignment needs to be settled before starting another trade.
    SettlementPending = 0x9049,
    /// Nothing is left to settle.
    NothingToSettle = 0x905A,
    /// Settlement was requested before the consignment finished.
    ConsignmentInProgress = 0x905E,
}

/// 00DC9270, form 1. The client shows the gain itself: it knows how much every
/// level needs. The other forms are 2 for the class of a player nearby and 3
/// for a failed target trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0x3541)]
pub enum JobProgress {
    #[silkroad(value = 1)]
    Experience { level: u8, experience: u64 },
    #[silkroad(value = 3)]
    TargetFailed,
}

impl JobProgress {
    pub fn new(level: u8, experience: u64) -> Self {
        Self::Experience { level, experience }
    }
}

/// 00DC89C0.
#[derive(Clone, Debug, PartialEq, Eq, Packet, Serialize, Deserialize, ByteSize)]
#[packet(opcode = 0xB533)]
pub struct JobResponse {
    action: u8,
    result: u16,
    #[silkroad(when = "action == 2 && result == 1")]
    alias: Option<String>,
    #[silkroad(when = "action == 3 && result == 1")]
    rank: Option<u8>,
}

impl JobResponse {
    /// 00DC89C0 consumes only action and result for these four operations and the window.
    pub fn trade(request: &JobRequest) -> Self {
        debug_assert!((4..=8).contains(&request.action()));
        Self { action: request.action(), result: 1, alias: None, rank: None }
    }

    pub fn left() -> Self {
        Self { action: 1, result: 1, alias: None, rank: None }
    }

    pub fn alias(alias: String) -> Self {
        Self { action: 2, result: 1, alias: Some(alias), rank: None }
    }

    pub fn promoted(rank: u8) -> Self {
        Self { action: 3, result: 1, alias: None, rank: Some(rank) }
    }

    pub fn failure(request: &JobRequest, error: JobError) -> Self {
        Self { action: request.action(), result: error as u16, alias: None, rank: None }
    }
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder.register_incoming::<JobRequest>().register_outgoing::<JobResponse>().register_outgoing::<JobProgress>()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_action_is_read_completely() {
        let ctx = SerdeContext::default();
        let npc = 0x0102_0304;
        for (wire, expected) in [
            (vec![1, 4, 3, 2, 1], JobRequest::Leave { npc }),
            (vec![2, 4, 3, 2, 1, 2, 0, b'H', b'i'], JobRequest::SetAlias { npc, alias: "Hi".into() }),
            (vec![3, 4, 3, 2, 1], JobRequest::Promote { npc }),
            (vec![4, 4, 3, 2, 1], JobRequest::OpenInvestment { npc }),
            (vec![5, 4, 3, 2, 1, 19], JobRequest::Invest { npc, slot: 19 }),
            (vec![6, 4, 3, 2, 1], JobRequest::SettleInvestment { npc }),
            (vec![7, 4, 3, 2, 1], JobRequest::StartTargetTrade { npc }),
            (vec![8, 4, 3, 2, 1], JobRequest::FinishTargetTrade { npc }),
        ] {
            let mut input = &wire[..];
            let request = JobRequest::read_from(&mut input, &ctx).unwrap();
            assert!(input.is_empty());
            assert_eq!((request.npc(), request.action()), (npc, wire[0]));
            assert_eq!(request, expected);
        }
        assert!(JobRequest::read_from(&mut &[9u8, 0, 0, 0, 0][..], &ctx).is_err());
    }

    /// Three Cyrillic letters in code page 1251 are no UTF-8. The request still has to arrive.
    #[test]
    fn an_alias_in_the_code_page_of_the_client_is_read() {
        let ctx = SerdeContext::default();
        let wire = [2, 4, 3, 2, 1, 3, 0, 0xC8, 0xEC, 0xFF];
        let mut input = &wire[..];
        let request = JobRequest::read_from(&mut input, &ctx).unwrap();
        assert!(input.is_empty());
        let JobRequest::SetAlias { npc: 0x0102_0304, alias } = request else { panic!("{request:?}") };
        assert!(!alias.is_ascii());
        for end in 5..wire.len() {
            assert!(JobRequest::read_from(&mut &wire[..end], &ctx).is_err(), "{end}");
        }
    }

    #[test]
    fn progress_is_a_level_and_its_experience() {
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        JobProgress::new(7, 0x0102_0304_0506_0708).write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[1, 7, 8, 7, 6, 5, 4, 3, 2, 1]);
        bytes.clear();
        JobProgress::TargetFailed.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[3]);
        for request in [
            JobRequest::OpenInvestment { npc: 100 },
            JobRequest::Invest { npc: 100, slot: 1 },
            JobRequest::SettleInvestment { npc: 100 },
            JobRequest::StartTargetTrade { npc: 100 },
            JobRequest::FinishTargetTrade { npc: 100 },
        ] {
            bytes.clear();
            JobResponse::trade(&request).write_to(&mut bytes, &ctx).unwrap();
            assert_eq!(&bytes[..], &[request.action(), 1, 0]);
        }
    }

    #[test]
    fn replies_carry_only_what_the_client_reads() {
        let ctx = SerdeContext::default();
        let alias = JobRequest::SetAlias { npc: 1, alias: "Hi".into() };
        for (reply, wire) in [
            (JobResponse::left(), vec![1, 1, 0]),
            (JobResponse::alias("Hi".into()), vec![2, 1, 0, 2, 0, b'H', b'i']),
            (JobResponse::promoted(2), vec![3, 1, 0, 2]),
            (JobResponse::failure(&alias, JobError::AliasTaken), vec![2, 0x12, 0x90]),
            (JobResponse::failure(&JobRequest::Promote { npc: 1 }, JobError::PromotionLevel), vec![3, 0x19, 0x90]),
            (JobResponse::failure(&JobRequest::OpenInvestment { npc: 1 }, JobError::InvestmentClosed), vec![4, 0x48, 0x90]),
            (JobResponse::failure(&JobRequest::OpenInvestment { npc: 1 }, JobError::SettlementPending), vec![4, 0x49, 0x90]),
            (JobResponse::failure(&JobRequest::SettleInvestment { npc: 1 }, JobError::ConsignmentInProgress), vec![6, 0x5E, 0x90]),
            (JobResponse::failure(&JobRequest::SettleInvestment { npc: 1 }, JobError::NothingToSettle), vec![6, 0x5A, 0x90]),
            (JobResponse::failure(&JobRequest::StartTargetTrade { npc: 1 }, JobError::NoSpecialBoxes), vec![7, 0x34, 0x90]),
            (JobResponse::failure(&JobRequest::FinishTargetTrade { npc: 1 }, JobError::NoTargetTrade), vec![8, 0x36, 0x90]),
        ] {
            let mut bytes = bytes::BytesMut::new();
            reply.write_to(&mut bytes, &ctx).unwrap();
            assert_eq!(&bytes[..], &wire[..]);
            assert_eq!(JobResponse::read_from(&mut &wire[..], &ctx).unwrap(), reply);
        }
    }
}
