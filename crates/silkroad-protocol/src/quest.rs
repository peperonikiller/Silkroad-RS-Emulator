use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};

/// Quest detail acceptance and the reward window have separate replies.
/// The reward list has a one-byte count and four-byte entries.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x70D8)]
pub struct AcceptQuest { pub quest: u32 }

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0xB0D8)]
pub enum AcceptQuestResult {
    #[silkroad(value = 1)]
    Success(u32),
    #[silkroad(value = 2)]
    Failure(u16),
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x7515)]
pub struct SelectQuestReward {
    pub quest: u32,
    pub choices: Vec<u32>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0xB515)]
pub enum SelectQuestRewardResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure(u8),
}

/// Opens the window with the rewards of a quest (00DCBE50). The client takes the amounts from its
/// own tables. OK sends `SelectQuestReward`, and closing the window sends nothing.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x3514)]
pub struct QuestRewardWindow {
    pub quest: u32,
    /// Read and never used.
    pub unused: u8,
    pub text_key: String,
}

#[test]
fn the_reward_window_has_the_fields_that_the_client_reads() {
    let window = QuestRewardWindow { quest: 0x0102, unused: 0, text_key: "SN".into() };
    crate::codec_test::exact(0x3514, window, &[2, 1, 0, 0, 0, 2, 0, b'S', b'N']);
}

/// v1.696 server-to-client quest dialogue. The client resolves the text keys.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30D3)]
pub struct QuestDialogue {
    pub kind: u8,
    pub text_key: String,
    #[silkroad(when = "kind == 4 || kind == 5")]
    pub choices: Option<QuestDialogueChoices>,
    #[silkroad(when = "kind == 5")]
    pub extra: Option<QuestDialogueExtra>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestDialogueChoices {
    pub text_keys: Vec<String>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestDialogueExtra {
    pub text_key: String,
    pub value: u32,
}

/// v1.696 client-to-server choice for the current dialogue page.
#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30D4)]
pub struct QuestDialogueSelection {
    pub selection: u8,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x70D9)]
pub struct AbandonQuest {
    pub id: u32,
}

#[derive(Serialize, ByteSize, Deserialize, Copy, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0xB0D9)]
pub enum AbandonQuestResult {
    #[silkroad(value = 1)]
    Success(u32),
    #[silkroad(value = 2)]
    Failure(u8),
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestProgress {
    pub id: u32,
    pub detail: QuestProgressDetail,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestProgressDetail {
    pub count: u16,
    pub state: u16,
    pub flags: u8,
    #[silkroad(when = "flags & 4 != 0")]
    pub timer: Option<u32>,
    #[silkroad(when = "flags & 8 != 0")]
    pub extra: Option<u8>,
    #[silkroad(when = "flags & 16 != 0")]
    pub objectives: Option<QuestObjectives>,
    #[silkroad(when = "flags & 64 != 0")]
    pub extra_values: Option<QuestValues>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestObjectives(pub Vec<QuestObjective>);

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestValues(pub Vec<u32>);

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct QuestObjective {
    pub index: u8,
    pub display_progress: u8,
    pub text_key: String,
    pub values: Vec<u32>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30D5)]
pub enum QuestProgressUpdate {
    #[silkroad(value = 1)]
    Add(QuestProgress),
    #[silkroad(value = 2)]
    Update(QuestProgress),
    #[silkroad(value = 3)]
    Complete(u32),
    #[silkroad(value = 4)]
    Remove(u32),
    #[silkroad(value = 5)]
    UpdateCount { id: u32, count: u16 },
}

/// Marker coordinates in the ordinary, outdoor world. The snapshot's
/// instance-coordinate branch is separate.
#[derive(Serialize, ByteSize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30D6)]
pub struct QuestMapMarker {
    pub id: u32,
    pub context: u32,
    pub flags: u8,
    pub kind: u8,
    pub region: u16,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    #[silkroad(when = "flags & 2 != 0")]
    pub npc_uid: Option<u32>,
}

#[derive(Serialize, ByteSize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30D7)]
pub struct RemoveQuestMarker {
    pub id: u32,
    pub context: u32,
}

/// A localized quest notification outside the NPC dialogue.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30EC)]
pub struct QuestNotice {
    pub text_key: String,
}

/// A quest item starts to gather something: a bar with the name of the quest runs for this time.
/// Reader 00DE61B0. The client looks the quest up and stops the program over an unknown one.
#[derive(Serialize, ByteSize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x30DA)]
pub struct GatheringStarted {
    pub quest: u32,
    pub seconds: u8,
}

/// The cancel button of that bar (00D3CE20). It does not close the bar.
#[derive(Serialize, ByteSize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x70DB)]
pub struct CancelGathering {
    pub quest: u32,
}

/// Reader 00DE6090.
#[derive(Serialize, ByteSize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0xB0DB)]
pub enum GatheringStopped {
    /// Closes the bar and says that nothing was found. The client stops the program if no bar runs
    /// any more, so this must not be sent when it can have run out.
    #[silkroad(value = 1)]
    Stopped { quest: u32 },
    /// Leaves the bar alone.
    #[silkroad(value = 2)]
    Refused { code: u16 },
}

/// Plays `script/q_script/<name>.txt` of Media.pk2 (00DD9D50, 00DDD2F0). A name without a file does
/// nothing. The client reads the number and does not use it.
#[derive(Serialize, ByteSize, Deserialize, Clone, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x3CA2)]
pub struct PlayScene {
    pub name: String,
    pub unused: u32,
}

/// From the client: Escape during a scene (009A4CE0). From the server: the scene is over (00DFC860).
#[derive(Serialize, ByteSize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Packet)]
#[packet(opcode = 0x3567)]
pub struct EndScene;

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::BytesMut;
    use skrillax_serde::SerdeContext;

    #[test]
    fn gathering_and_scenes_have_the_layouts_of_the_client() {
        fn bytes<T: Serialize + ByteSize>(packet: T) -> Vec<u8> {
            let mut bytes = BytesMut::new();
            packet.write_to(&mut bytes, &SerdeContext::default()).unwrap();
            bytes.to_vec()
        }
        assert_eq!(bytes(GatheringStarted { quest: 0x0165, seconds: 3 }), [0x65, 1, 0, 0, 3]);
        assert_eq!(bytes(GatheringStopped::Stopped { quest: 0x0165 }), [1, 0x65, 1, 0, 0]);
        assert_eq!(bytes(GatheringStopped::Refused { code: 0x181E }), [2, 0x1E, 0x18]);
        assert_eq!(bytes(PlayScene { name: "AB".into(), unused: 0 }), [2, 0, b'A', b'B', 0, 0, 0, 0]);
        assert_eq!(bytes(EndScene), [0u8; 0]);
        let ctx = SerdeContext::default();
        let request = CancelGathering::read_from(&mut &[0x65u8, 1, 0, 0][..], &ctx).unwrap();
        assert_eq!(request, CancelGathering { quest: 0x0165 });
        assert!(CancelGathering::read_from(&mut &[0x65u8, 1, 0][..], &ctx).is_err());
    }

    #[test]
    fn v1696_quest_confirmation_and_reward_shapes() {
        let ctx = SerdeContext::default();
        let mut bytes = BytesMut::new();
        let reward = SelectQuestReward { quest: 0x102, choices: vec![513, 8] };
        reward.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[2, 1, 0, 0, 2, 1, 2, 0, 0, 8, 0, 0, 0]);
        assert_eq!(SelectQuestReward::read_from(&mut &bytes[..], &ctx).unwrap(), reward);
        assert!(SelectQuestReward::read_from(&mut &bytes[..12], &ctx).is_err());
        bytes.clear();
        AcceptQuestResult::Success(513).write_to(&mut bytes, &ctx).unwrap();
        AcceptQuestResult::Failure(0).write_to(&mut bytes, &ctx).unwrap();
        SelectQuestRewardResult::Success.write_to(&mut bytes, &ctx).unwrap();
        SelectQuestRewardResult::Failure(2).write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[1, 1, 2, 0, 0, 2, 0, 0, 1, 2, 2]);
    }

    #[test]
    fn v1696_dialogue_pages_use_narrow_strings_and_conditional_sections() {
        let ctx = SerdeContext::default();
        let message = QuestDialogue {
            kind: 1,
            text_key: "A".into(),
            choices: None,
            extra: None,
        };
        let choice = QuestDialogue {
            kind: 4,
            choices: Some(QuestDialogueChoices {
                text_keys: vec!["B".into(), "C".into()],
            }),
            ..message.clone()
        };
        let detailed = QuestDialogue {
            kind: 5,
            extra: Some(QuestDialogueExtra {
                text_key: "R".into(),
                value: 0x04030201,
            }),
            ..choice.clone()
        };
        for (packet, expected) in [
            (message, &b"\x01\x01\x00A"[..]),
            (choice, &b"\x04\x01\x00A\x02\x01\x00B\x01\x00C"[..]),
            (
                detailed,
                &b"\x05\x01\x00A\x02\x01\x00B\x01\x00C\x01\x00R\x01\x02\x03\x04"[..],
            ),
        ] {
            let mut output = BytesMut::new();
            packet.write_to(&mut output, &ctx).unwrap();
            assert_eq!(&output[..], expected);
            assert_eq!(packet.byte_size(), expected.len());
            assert_eq!(QuestDialogue::read_from(&mut &expected[..], &ctx).unwrap(), packet);
            assert!(QuestDialogue::read_from(&mut &expected[..expected.len() - 1], &ctx).is_err());
        }
    }

    #[test]
    fn v1696_dialogue_selection_is_one_byte() {
        let ctx = SerdeContext::default();
        let packet = QuestDialogueSelection { selection: 2 };
        let mut bytes = BytesMut::new();
        packet.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[2]);
        assert_eq!(QuestDialogueSelection::read_from(&mut &[2][..], &ctx).unwrap(), packet);
    }

    #[test]
    fn v1696_quest_progress_uses_two_words_and_one_objective_value_list() {
        let ctx = SerdeContext::default();
        let packet = QuestProgressUpdate::Update(QuestProgress {
            id: 1128,
            detail: QuestProgressDetail {
                count: 2,
                state: 3,
                flags: 16,
                timer: None,
                extra: None,
                objectives: Some(QuestObjectives(vec![QuestObjective {
                    index: 0,
                    display_progress: 1,
                    text_key: "T".into(),
                    values: vec![1],
                }])),
                extra_values: None,
            },
        });
        let mut bytes = BytesMut::new();
        packet.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(
            &bytes[..],
            b"\x02\x68\x04\x00\x00\x02\x00\x03\x00\x10\x01\x00\x01\x01\x00T\x01\x01\x00\x00\x00"
        );
        assert_eq!(QuestProgressUpdate::read_from(&mut &bytes[..], &ctx).unwrap(), packet);
    }

    #[test]
    fn ready_quest_globe_reads_a_byte_count_then_npc_reference_ids() {
        let ctx = SerdeContext::default();
        let packet = QuestProgressUpdate::Add(QuestProgress {
            id: 1251,
            detail: QuestProgressDetail {
                count: 0,
                state: 0,
                flags: 0x58,
                timer: None,
                extra: Some(8),
                objectives: Some(QuestObjectives(vec![])),
                extra_values: Some(QuestValues(vec![7508])),
            },
        });
        let mut bytes = BytesMut::new();
        packet.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(&bytes[..], &[1, 0xe3, 4, 0, 0, 0, 0, 0, 0, 0x58, 8, 0, 1, 0x54, 0x1d, 0, 0]);
        assert_eq!(QuestProgressUpdate::read_from(&mut &bytes[..], &ctx).unwrap(), packet);
    }

    #[test]
    fn v1696_position_marker_omits_uid_until_the_link_flag_is_set() {
        let ctx = SerdeContext::default();
        let mut marker = QuestMapMarker {
            id: 1128,
            context: 1128,
            flags: 0,
            kind: 2,
            region: 25254,
            x: 806,
            y: -16,
            z: 333,
            npc_uid: None,
        };
        let mut bytes = BytesMut::new();
        marker.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(
            &bytes[..],
            b"\x68\x04\x00\x00\x68\x04\x00\x00\x00\x02\xa6\x62\x26\x03\x00\x00\xf0\xff\xff\xff\x4d\x01\x00\x00"
        );
        marker.flags = 2;
        marker.npc_uid = Some(321);
        let mut bytes = BytesMut::new();
        marker.write_to(&mut bytes, &ctx).unwrap();
        assert_eq!(bytes.len(), 28);
        assert_eq!(&bytes[24..], &[65, 1, 0, 0]);
        assert_eq!(QuestMapMarker::read_from(&mut &bytes[..], &ctx).unwrap(), marker);
    }
}
