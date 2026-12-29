//! 1.696 academy: one guardian, up to two assistants and five apprentices.
//! Requests 0xd3c3d0 to 0xd49d00, answers 0xe002b0 to 0xe02740, changes
//! 0xe00910, snapshot 0x7119d0 and matching list 0xde5150 to 0xde6cf0.
use crate::ExpandedSilkroadTime;
use skrillax_packet::Packet;
use skrillax_serde::*;
use skrillax_stream::registry::PacketRegistryBuilder;

/// Found an academy at a storage keeper.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7470)]
pub struct AcademyFound {
    pub npc: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7471)]
pub struct AcademyDisband;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7472)]
pub struct AcademyInvite {
    pub target: u32,
}

#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x7473)]
pub struct AcademyBan {
    pub name: String,
}
crate::typed_text::read_typed!(AcademyBan { name: TypedText });

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7474)]
pub struct AcademyLeave;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7475)]
pub struct AcademyGraduate {
    /// How the member rates the guardian, from 0 (very disappointed) to 4 (very
    /// satisfied). 0xa4ecd8 maps the five buttons. An assistant always sends 0.
    pub rating: u8,
}

#[derive(Clone, Debug, Serialize, ByteSize, Packet)]
#[packet(opcode = 0x7476)]
pub struct AcademyForceGraduate {
    pub name: String,
}
crate::typed_text::read_typed!(AcademyForceGraduate { name: TypedText });

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7477)]
pub struct AcademyNotice {
    #[silkroad(size = 2)]
    pub title: String,
    #[silkroad(size = 2)]
    pub body: String,
}

/// 1 looks for apprentices and 2 for assistants.
pub const RECRUIT_APPRENTICES: u8 = 1;
pub const RECRUIT_ASSISTANTS: u8 = 2;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademyForm {
    pub listing: u32,
    pub academy: u32,
    pub kind: u8,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x747A)]
pub struct AcademyPublish(pub AcademyForm);

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x747B)]
pub struct AcademyEdit(pub AcademyForm);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x747C)]
pub struct AcademyUnpublish {
    pub listing: u32,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x747E)]
pub struct AcademyApply {
    pub listing: u32,
}

/// The same opcode asks the guardian. 0xde6740.
#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x747E)]
pub struct AcademyApplicant {
    /// Returned in the answer, like the next field.
    pub request: u32,
    pub applicant: u32,
    /// The window does not use these two.
    pub character: u32,
    pub same_character: u32,
    pub level: u8,
    pub max_level: u8,
    pub model: u32,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x347F)]
pub struct AcademyApplicantAnswer {
    pub request: u32,
    pub applicant: u32,
    pub accepted: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum AcademyResult {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// Foundation and disbanding are limited in time.
pub const FOUNDING_LOCKED: u16 = 0x681c;
pub const DISBANDING_LOCKED: u16 = 0x681d;

/// The client reads one more number for the two time limits only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum AcademyFounded {
    #[silkroad(value = 1)]
    Success { academy: AcademySnapshot },
    #[silkroad(value = 2)]
    Failure {
        reason: u16,
        #[silkroad(when = "reason == 0x681c")]
        remaining: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB470)]
pub struct AcademyFoundResponse(pub AcademyFounded);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB471)]
pub enum AcademyDisbandResponse {
    #[silkroad(value = 1)]
    Success,
    #[silkroad(value = 2)]
    Failure {
        reason: u16,
        #[silkroad(when = "reason == 0x681d")]
        remaining: Option<u32>,
    },
}

macro_rules! plain_answers {
    ($($name:ident = $opcode:literal),* $(,)?) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
        #[packet(opcode = $opcode)]
        pub struct $name(pub AcademyResult);
    )*};
}

plain_answers!(
    AcademyInviteResponse = 0xB472,
    AcademyBanResponse = 0xB473,
    AcademyLeaveResponse = 0xB474,
    AcademyGraduateResponse = 0xB475,
    AcademyForceGraduateResponse = 0xB476,
    AcademyNoticeResponse = 0xB477,
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB47A)]
pub enum AcademyPublished {
    #[silkroad(value = 1)]
    Success {
        form: AcademyForm,
        /// Of the guardian. 00D75FB0 stores it where the rows of others keep theirs.
        graduates: u32,
    },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB47B)]
pub enum AcademyEdited {
    #[silkroad(value = 1)]
    Success { form: AcademyForm },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB47C)]
pub enum AcademyUnpublished {
    #[silkroad(value = 1)]
    Success { listing: u32 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// What became of an application.
pub const APPLICATION_DECLINED: u8 = 0;
pub const APPLICATION_ACCEPTED: u8 = 1;
pub const APPLICATION_UNANSWERED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB47E)]
pub enum AcademyApplyResponse {
    #[silkroad(value = 1)]
    Answered { outcome: u8 },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// One row of the matching list. The client ends a row early when both levels
/// and the model are zero, so they never are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademyListing {
    pub form: AcademyForm,
    /// Eight bytes that the window does not show.
    pub time: u64,
    pub level: u8,
    pub max_level: u8,
    /// Must exist in the character data, it decides the race.
    pub model: u32,
    pub guardian: String,
    /// How many apprentices have graduated. Inferred from the columns of the
    /// window and from the client's guide.
    pub graduates: u32,
    pub honor_grade: u8,
    /// The window adds these two and the guardian and shows them out of eight.
    pub assistants: u32,
    pub apprentices: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademyPlace {
    /// The same world as in a party position, 1 for the open world.
    pub world: u32,
    pub region: u16,
    pub x: i16,
    pub height: i16,
    pub z: i16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ByteSize)]
pub enum AcademyRole {
    #[silkroad(value = 0)]
    Guardian,
    #[silkroad(value = 1)]
    Assistant,
    #[silkroad(value = 2)]
    Apprentice,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademyMember {
    pub character: u32,
    /// Every later change names this one.
    pub id: u32,
    pub model: u32,
    pub name: String,
    pub role: AcademyRole,
    pub unknown: u8,
    pub joined: ExpandedSilkroadTime,
    pub level: u8,
    pub max_level: u8,
    /// Honor points. The character window shows those of the own entry (0xc0d50d).
    pub honor: u32,
    pub offline: bool,
    pub place: AcademyPlace,
    /// Finds the player on the map.
    pub visible_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademySnapshot {
    pub academy: u32,
    pub founded: ExpandedSilkroadTime,
    /// Guardian honor texture. Grades 1–4 are ranked. We use the star (5) for unranked.
    pub honor_grade: u8,
    pub notice: AcademyNotice,
    /// The client stops at more than eight.
    pub members: Vec<AcademyMember>,
}

/// Replaces everything the client knew. 0xe08bb0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3C81)]
pub struct AcademyInfo(pub AcademySnapshot);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum AcademyMemberChange {
    #[silkroad(value = 1)]
    Offline { offline: bool },
    #[silkroad(value = 2)]
    MaxLevel { level: u8 },
    /// 0xa4c409.
    #[silkroad(value = 3)]
    Honor { points: u32 },
    #[silkroad(value = 5)]
    Name { name: String },
    #[silkroad(value = 6)]
    Level { level: u8 },
    #[silkroad(value = 7)]
    Model { model: u32 },
}

/// 3 removes the member without a text.
pub const LEFT: u8 = 1;
pub const BANNED: u8 = 2;
pub const REMOVED: u8 = 3;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub enum AcademyEntered {
    #[silkroad(value = 1)]
    Success { academy: AcademySnapshot },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// An ID that the client does not list stops it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3C80)]
pub enum AcademyUpdate {
    #[silkroad(value = 1)]
    Disbanded,
    #[silkroad(value = 2)]
    Joined { member: AcademyMember },
    #[silkroad(value = 3)]
    Removed { id: u32, reason: u8 },
    /// The client shows the same text for both flags.
    #[silkroad(value = 4)]
    Graduated { id: u32, forced: bool },
    #[silkroad(value = 5)]
    Changed { id: u32, change: AcademyMemberChange },
    #[silkroad(value = 7)]
    Notice { notice: AcademyNotice },
    /// For the player whose invitation or application went through.
    #[silkroad(value = 10)]
    Entered(AcademyEntered),
    /// 0xe02465 rejects zero. Send the unranked star when a place is lost.
    #[silkroad(value = 12)]
    Grade { grade: u8 },
    #[silkroad(value = 13)]
    Moved { id: u32, name: String, place: AcademyPlace },
}

/// The menu entries of a storage keeper: 0xd20322 founds an academy and
/// 0xd20360 asks for the ranking.
pub const NPC_MENU_BIT_ACADEMY: u8 = 0x2D;
pub const NPC_MENU_BIT_HONOR_RANKING: u8 = 0x2E;

/// Sent by the menu of a storage keeper. 0xd3c550.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7478)]
pub struct AcademyRankingRequest {
    pub npc: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademyRank {
    pub rank: u32,
    /// Picks an icon. The client has them for 1 to 5 only.
    pub grade: u8,
    pub name: String,
    pub level: u8,
    pub max_level: u8,
    pub graduates: u32,
    /// Empty shows that the guardian has no guild.
    pub guild: String,
}

/// The client turns the pages of the window itself. 0xe00500.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB478)]
pub enum AcademyRanking {
    #[silkroad(value = 1)]
    Success { rows: Vec<AcademyRank> },
    #[silkroad(value = 2)]
    Failure { reason: u16 },
}

/// A click on the icon of the cumulated buff, once it is an hour old. 0x866276.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7483)]
pub struct AcademyPassBuff;

/// How long both buffs last. Their icons count down from this (0xb836b0).
pub const ACADEMY_BUFF_MINUTES: u32 = 24 * 60;

/// The own cumulated buff. 0xe00090 looks up the own entry in the academy and
/// does not check it, so only a client that knows its academy may get this.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x3C82)]
pub enum AcademyTraining {
    #[silkroad(value = 1)]
    Shown { minutes: u32, points: u32 },
    #[silkroad(value = 5)]
    Cleared,
    /// Also says that the time is over and nothing more is added.
    #[silkroad(value = 7)]
    TimeOver { minutes: u32, points: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize)]
pub struct AcademyShare {
    pub minutes: u32,
    /// The member who passed it on, or the player for the own share.
    pub member: u32,
    pub points: u32,
}

/// The accumulated buffs, one for each member who passed one on. 0xdffcb0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0xB483)]
pub enum AcademyShares {
    /// Names the sender in the chat, so the client must list the member.
    #[silkroad(value = 0)]
    Received { shares: Vec<AcademyShare> },
    /// Without a text.
    #[silkroad(value = 1)]
    Shown { shares: Vec<AcademyShare> },
    /// The answer to 7483 while the guardian is away.
    #[silkroad(value = 2)]
    GuardianOffline,
    #[silkroad(value = 5)]
    Cleared { shares: Vec<AcademyShare> },
}

pub(crate) fn register(builder: PacketRegistryBuilder) -> PacketRegistryBuilder {
    builder
        .register_incoming::<PanelQuery>()
        .register_outgoing::<AcademyState>()
        .register_incoming::<AcademyRankingRequest>()
        .register_outgoing::<AcademyRanking>()
        .register_incoming::<AcademyPassBuff>()
        .register_outgoing::<AcademyTraining>()
        .register_outgoing::<AcademyShares>()
        .register_incoming::<AcademyFound>()
        .register_incoming::<AcademyDisband>()
        .register_incoming::<AcademyInvite>()
        .register_incoming::<AcademyBan>()
        .register_incoming::<AcademyLeave>()
        .register_incoming::<AcademyGraduate>()
        .register_incoming::<AcademyForceGraduate>()
        .register_incoming::<AcademyNotice>()
        .register_incoming::<AcademyPublish>()
        .register_incoming::<AcademyEdit>()
        .register_incoming::<AcademyUnpublish>()
        .register_incoming::<AcademyApply>()
        .register_incoming::<AcademyApplicantAnswer>()
        .register_outgoing::<AcademyApplicant>()
        .register_outgoing::<AcademyFoundResponse>()
        .register_outgoing::<AcademyDisbandResponse>()
        .register_outgoing::<AcademyInviteResponse>()
        .register_outgoing::<AcademyBanResponse>()
        .register_outgoing::<AcademyLeaveResponse>()
        .register_outgoing::<AcademyGraduateResponse>()
        .register_outgoing::<AcademyForceGraduateResponse>()
        .register_outgoing::<AcademyNoticeResponse>()
        .register_outgoing::<AcademyPublished>()
        .register_outgoing::<AcademyEdited>()
        .register_outgoing::<AcademyUnpublished>()
        .register_outgoing::<AcademyApplyResponse>()
        .register_outgoing::<AcademyInfo>()
        .register_outgoing::<AcademyUpdate>()
}

/// Optional loopback panel for Honor and enrollment details. No mutation opcode.
pub const PAGE_SIZE: usize = 8;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ByteSize, Packet)]
#[packet(opcode = 0x7f72)]
pub struct PanelQuery {
    pub page: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Default, PartialEq, Eq)]
pub struct Student {
    pub name: String,
    pub level: u8,
    pub entry: u8,
    pub role: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Default, PartialEq, Eq)]
pub struct Listing {
    pub academy: u32,
    pub guardian: String,
    pub kind: u8,
    pub honor: u32,
    pub apprentices: u8,
    pub assistants: u8,
    pub recruiting: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, ByteSize, Packet, Default, PartialEq, Eq)]
#[packet(opcode = 0xbf72)]
pub struct AcademyState {
    pub valid: bool,
    pub status: String,
    pub academy: u32,
    pub role: u8,
    pub recruiting: bool,
    pub honor: u32,
    pub graduates: u32,
    pub page: u8,
    pub more: bool,
    pub roster: Vec<Student>,
    pub listings: Vec<Listing>,
}

#[test]
fn academy_snapshot_round_trip() {
    let state = AcademyState {
        honor: 300,
        roster: vec![Student {
            name: "Archer".into(),
            level: 40,
            entry: 10,
            role: AcademyRole::Apprentice as u8,
        }],
        listings: vec![Listing {
            academy: 7,
            recruiting: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let ctx = SerdeContext::default();
    let mut bytes = bytes::BytesMut::new();
    state.write_to(&mut bytes, &ctx).unwrap();
    let mut input = &bytes[..];
    assert_eq!(AcademyState::read_from(&mut input, &ctx).unwrap(), state);
    assert!(input.is_empty());
}

#[cfg(test)]
#[path = "academy_tests.rs"]
mod tests;
