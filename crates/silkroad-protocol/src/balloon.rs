//! The balloon event in iSRO 1.696. Every layout names the client function that
//! writes or reads it.
use skrillax_packet::Packet;
use skrillax_serde::*;

/// The highest level (eventfestivaldata.txt). B574 has an extra field for it.
pub const TOP_LEVEL: u8 = 6;

/// Bit of the event mask in 3013. The client shows the Carnival Manager on the
/// map and the event's loading screens while it is set (00925220).
pub const EVENT_FLAG: u32 = 4;

/// Writer 00D3E8A0. The two buttons of the balloon window call it (00768380).
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x7574)]
pub enum BalloonRequest {
    #[silkroad(value = 1)]
    Pump,
    /// Burst the balloon on purpose and take the gift of its level.
    #[silkroad(value = 2)]
    Tack,
}

/// Reader 00DFAF10. The client meets an assertion for any other code.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0xb574)]
pub enum BalloonReply {
    #[silkroad(value = 1)]
    Pump(PumpResult),
    #[silkroad(value = 2)]
    Tack(TackResult),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[silkroad(size = 2)]
pub enum PumpResult {
    #[silkroad(value = 1)]
    Grown {
        level: u8,
        #[silkroad(when = "level == 6")]
        points: Option<u8>,
    },
    #[silkroad(value = 2)]
    Failed(PumpError),
}

/// Both end the balloon and close its window.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[silkroad(size = 2)]
pub enum PumpError {
    #[silkroad(value = 0xb004)]
    BagFull,
    #[silkroad(value = 0xb005)]
    Burst { level: u8 },
}

/// Both end the balloon.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[silkroad(size = 2)]
pub enum TackResult {
    #[silkroad(value = 1)]
    Done,
    #[silkroad(value = 2)]
    Failed(TackError),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, PartialEq, Eq)]
#[silkroad(size = 2)]
pub enum TackError {
    #[silkroad(value = 0xb004)]
    BagFull,
}

/// Reader 00DFB470.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x3573)]
pub enum BalloonNotice {
    #[silkroad(value = 1)]
    Started,
    #[silkroad(value = 2)]
    Ended,
    #[silkroad(value = 3)]
    BestScore { best: u32 },
    /// Opens the score window.
    #[silkroad(value = 4)]
    Scores { best: u32, own: u32 },
}

/// Reader 00DFB7E0. The balloon starts at level 1.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x357c)]
pub enum BalloonSummoned {
    /// Opens the window with the two buttons.
    #[silkroad(value = 1)]
    Own { item: u32 },
    #[silkroad(value = 2)]
    Other { player: u32, item: u32 },
}

/// Reader 00DFB8F0. Level 0 removes the balloon.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet, PartialEq, Eq)]
#[packet(opcode = 0x357e)]
pub struct BalloonLevel {
    pub player: u32,
    pub item: u32,
    pub level: u8,
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    builder
        .register_incoming::<BalloonRequest>()
        .register_outgoing::<BalloonReply>()
        .register_outgoing::<BalloonNotice>()
        .register_outgoing::<BalloonSummoned>()
        .register_outgoing::<BalloonLevel>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use skrillax_packet::SerdeContext;
    use skrillax_serde::{Deserialize, Serialize};

    fn written(packet: impl Serialize) -> Vec<u8> {
        let mut out = BytesMut::new();
        packet.write_to(&mut out, &SerdeContext::default());
        out.to_vec()
    }

    #[test]
    fn the_buttons_are_one_and_two() {
        // 00768380 passes 1 and 2 to the writer 00D3E8A0.
        assert_eq!(BalloonRequest::read_from(&mut &[1][..], &SerdeContext::default()).unwrap(), BalloonRequest::Pump);
        assert_eq!(BalloonRequest::read_from(&mut &[2][..], &SerdeContext::default()).unwrap(), BalloonRequest::Tack);
        assert!(BalloonRequest::read_from(&mut &[3][..], &SerdeContext::default()).is_err());
    }

    #[test]
    fn replies_match_the_reader() {
        // 00DFAF10: kind, u16 result, and the points only at level 6.
        let grown = |level, points| BalloonReply::Pump(PumpResult::Grown { level, points });
        assert_eq!(written(grown(2, None)), [1, 1, 0, 2]);
        assert_eq!(written(grown(6, Some(10))), [1, 1, 0, 6, 10]);
        let burst = BalloonReply::Pump(PumpResult::Failed(PumpError::Burst { level: 3 }));
        assert_eq!(written(burst), [1, 2, 0, 0x05, 0xb0, 3]);
        assert_eq!(written(BalloonReply::Pump(PumpResult::Failed(PumpError::BagFull))), [1, 2, 0, 0x04, 0xb0]);
        assert_eq!(written(BalloonReply::Tack(TackResult::Done)), [2, 1, 0]);
        assert_eq!(written(BalloonReply::Tack(TackResult::Failed(TackError::BagFull))), [2, 2, 0, 0x04, 0xb0]);
    }

    #[test]
    fn notices_and_levels_match_their_readers() {
        // 00DFB470, 00DFB7E0 and 00DFB8F0.
        assert_eq!(written(BalloonNotice::Started), [1]);
        assert_eq!(written(BalloonNotice::Ended), [2]);
        assert_eq!(written(BalloonNotice::BestScore { best: 20 }), [3, 20, 0, 0, 0]);
        assert_eq!(written(BalloonNotice::Scores { best: 20, own: 10 }), [4, 20, 0, 0, 0, 10, 0, 0, 0]);
        assert_eq!(written(BalloonSummoned::Own { item: 38358 }), [1, 0xd6, 0x95, 0, 0]);
        assert_eq!(written(BalloonSummoned::Other { player: 7, item: 38358 }), [2, 7, 0, 0, 0, 0xd6, 0x95, 0, 0]);
        assert_eq!(written(BalloonLevel { player: 7, item: 38358, level: 0 }), [7, 0, 0, 0, 0xd6, 0x95, 0, 0, 0]);
    }
}
