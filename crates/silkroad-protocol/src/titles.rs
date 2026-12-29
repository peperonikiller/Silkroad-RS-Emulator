//! Character titles and the achievements that lead to them, for the official
//! 1.696 client. See docs/systems/titles.md for the evidence.
use crate::chat::ChatTarget;
use crate::typed_text::TypedText;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// Most titles in one chat line, the same limit as for items (00C893D0).
pub const TITLES_PER_LINE: usize = 3;

/// 00F63DB0 and 00F63CB0 select, 00A74140 links titles in chat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7602)]
pub enum TitleRequest {
    /// Zero takes the title off.
    #[silkroad(value = 1)]
    Wear { title: u32 },
    #[silkroad(value = 2)]
    Link {
        target: ChatTarget,
        #[silkroad(when = "matches!(target, ChatTarget::PrivateMessage)")]
        recipient: Option<TypedText>,
        titles: Vec<u32>,
    },
}

/// 00DDC930. The client has no layout for a refusal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB602)]
pub enum TitleResponse {
    /// For the player and for everybody who sees them.
    #[silkroad(value = 1)]
    Worn { unique_id: u32, title: u32 },
    /// Draws waiting chat lines again.
    #[silkroad(value = 2)]
    Linked { titles: LinkedTitles },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum LinkedTitles {
    #[silkroad(value = 1)]
    Success { titles: Vec<u32> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct OwnedTitle {
    pub title: u32,
    /// Seconds left of a title that ends.
    pub remaining: Option<u32>,
}

/// 01083350 reads a u32 count.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct OwnedTitles {
    #[silkroad(size = 4)]
    pub titles: Vec<OwnedTitle>,
}

/// 00DDCB10. Kind 3 has the fields of kind 1 and skips the name above the
/// character. The server does not use it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3601)]
pub enum TitleUpdate {
    #[silkroad(value = 1)]
    Gained { title: OwnedTitle },
    #[silkroad(value = 2)]
    Lost { title: u32 },
    #[silkroad(value = 4)]
    List { titles: OwnedTitles },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum AchievementState {
    #[silkroad(value = 1)]
    Open,
    #[silkroad(value = 2)]
    Complete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AchievementProgress {
    pub condition: u32,
    pub amount: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AchievementRow {
    pub achievement: u32,
    pub state: AchievementState,
    pub progress: Vec<AchievementProgress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AchievementCondition {
    pub achievement: u32,
    pub condition: u32,
}

/// 00DD2CA0. Kinds 2, 4 and 6 (condition done, expired, reset) exist too. The
/// server does not use them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3612)]
pub enum AchievementUpdate {
    #[silkroad(value = 0)]
    List { rows: Vec<AchievementRow> },
    /// Only for a condition that the client got in a list before.
    #[silkroad(value = 1)]
    Progress { progress: AchievementProgress },
    #[silkroad(value = 3)]
    Completed { achievement: u32 },
    /// The player has reached the level for these.
    #[silkroad(value = 5)]
    Opened { conditions: Vec<AchievementCondition> },
}

pub fn register_agent_packets(
    builder: skrillax_stream::registry::PacketRegistryBuilder,
) -> skrillax_stream::registry::PacketRegistryBuilder {
    // The replies are registered with the login packets, which send them first.
    builder.register_incoming::<TitleRequest>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec_test::exact;

    #[test]
    fn requests_match_the_client_writers() {
        exact(0x7602, TitleRequest::Wear { title: 0x0102 }, &[1, 2, 1, 0, 0]);
        exact(
            0x7602,
            TitleRequest::Link { target: ChatTarget::All, recipient: None, titles: vec![5, 6] },
            &[2, 1, 2, 5, 0, 0, 0, 6, 0, 0, 0],
        );
        exact(
            0x7602,
            TitleRequest::Link { target: ChatTarget::PrivateMessage, recipient: Some("Bo".into()), titles: vec![5] },
            &[2, 2, 2, 0, b'B', b'o', 1, 5, 0, 0, 0],
        );
    }

    #[test]
    fn title_messages_match_the_client_readers() {
        exact(0xB602, TitleResponse::Worn { unique_id: 0x01020304, title: 5 }, &[1, 4, 3, 2, 1, 5, 0, 0, 0]);
        let titles = LinkedTitles::Success { titles: vec![5, 6] };
        exact(0xB602, TitleResponse::Linked { titles }, &[2, 1, 2, 5, 0, 0, 0, 6, 0, 0, 0]);

        let lasting = OwnedTitle { title: 5, remaining: None };
        let timed = OwnedTitle { title: 6, remaining: Some(0x0102) };
        exact(0x3601, TitleUpdate::Gained { title: lasting }, &[1, 5, 0, 0, 0, 0]);
        exact(0x3601, TitleUpdate::Lost { title: 5 }, &[2, 5, 0, 0, 0]);
        exact(
            0x3601,
            TitleUpdate::List { titles: OwnedTitles { titles: vec![lasting, timed] } },
            &[4, 2, 0, 0, 0, 5, 0, 0, 0, 0, 6, 0, 0, 0, 1, 2, 1, 0, 0],
        );
    }

    /// The login sent these under other names before titles existed.
    #[test]
    fn the_login_keeps_its_bytes() {
        use crate::{auth::UnknownLargePacket, character::{UnknownPacket, UnknownPacket2}};
        fn bytes(value: &impl Serialize) -> bytes::BytesMut {
            let mut out = bytes::BytesMut::new();
            value.write_to(&mut out, &skrillax_serde::SerdeContext::default()).unwrap();
            out
        }
        let list = UnknownLargePacket::known();
        assert_eq!(bytes(&list), bytes(&AchievementUpdate::from(list.clone())));
        let none = TitleUpdate::List { titles: OwnedTitles::default() };
        assert_eq!(bytes(&UnknownPacket::new()), bytes(&none));
        assert_eq!(bytes(&UnknownPacket2::new(7)), bytes(&TitleResponse::Worn { unique_id: 7, title: 0 }));
    }

    #[test]
    fn achievement_messages_match_the_client_reader() {
        let progress = AchievementProgress { condition: 26, amount: 1 };
        exact(
            0x3612,
            AchievementUpdate::List {
                rows: vec![AchievementRow { achievement: 13, state: AchievementState::Open, progress: vec![progress] }],
            },
            &[0, 1, 13, 0, 0, 0, 1, 1, 26, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0],
        );
        exact(0x3612, AchievementUpdate::Progress { progress }, &[1, 26, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        exact(0x3612, AchievementUpdate::Completed { achievement: 13 }, &[3, 13, 0, 0, 0]);
        exact(
            0x3612,
            AchievementUpdate::Opened { conditions: vec![AchievementCondition { achievement: 13, condition: 26 }] },
            &[5, 1, 13, 0, 0, 0, 26, 0, 0, 0],
        );
    }
}
