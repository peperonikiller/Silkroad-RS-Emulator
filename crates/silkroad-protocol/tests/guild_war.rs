use bytes::{Bytes, BytesMut};
use silkroad_protocol::guild_crest::*;
use silkroad_protocol::guild_war::*;
use silkroad_protocol::local_guild::{GuildAck, GuildChange};
use silkroad_protocol::party::PartyInvitation;
use skrillax_serde::{ByteSize, Deserialize, SerdeContext, Serialize};

fn wire<T: Serialize + ByteSize>(value: &T) -> Vec<u8> {
    let mut bytes = BytesMut::new();
    value.write_to(&mut bytes, &SerdeContext::default()).unwrap();
    assert_eq!(bytes.len(), value.byte_size());
    bytes.to_vec()
}

fn read<T: Deserialize>(bytes: &'static [u8]) -> T {
    use bytes::Buf;
    let mut reader = Bytes::from_static(bytes).reader();
    let value = T::read_from(&mut reader, &SerdeContext::default()).unwrap();
    assert_eq!(reader.into_inner().remaining(), 0);
    value
}

const TERMS: WarTerms = WarTerms { kind: 0, period: 0x0a00_8400, victory: 2, gold: 7 };

#[test]
fn requests_match_the_client_writers() {
    // 00D3DCD0 with 00D3B4F0
    let request =
        read::<WarRequest>(&[4, 0, b'D', b'u', b's', b'k', 0, 0, 0x84, 0, 0x0a, 2, 7, 0, 0, 0]);
    assert_eq!((request.guild.as_str(), request.terms), ("Dusk", TERMS));
    // 00D3DB30, 00D40580, 00D40630 and 00D3C070
    assert_eq!(read::<WarEndRequest>(&[5, 0, 0, 0]).war, 5);
    assert_eq!(read::<WarRewardRequest>(&[77, 0, 0, 0]).npc, 77);
    assert_eq!(read::<WarRewardQuestion>(&[77, 0, 0, 0]).npc, 77);
    let role = read::<RoleRequest>(&[17, 0, 0, 0, 2]);
    assert_eq!((role.member, role.role), (17, role::DEPUTY));
    // 009C2970
    let crest = read::<CrestRequest>(&[2, 9, 0, 0, 0]);
    assert_eq!((crest.kind, crest.guild), (ALLIANCE_CREST, 9));
}

#[test]
fn a_period_is_packed_as_in_the_client() {
    // 00C3B5D0: one day, one hour and 30 minutes
    let packed = |days: u32, hours: u32, minutes: u32| days << 10 | hours << 15 | minutes << 20;
    assert_eq!(packed(1, 1, 30), 0x01e0_8400);
    assert_eq!(period_seconds(packed(1, 1, 30)), Some(91_800));
    assert_eq!(period_seconds(packed(0, 0, 10)), Some(600));
    assert_eq!(period_seconds(0), Some(0));
    for bad in [UNLIMITED, packed(31, 0, 0), packed(0, 24, 0), packed(0, 0, 60), packed(0, 0, 15), 1, 1 << 26, u32::MAX] {
        assert_eq!(period_seconds(bad), None, "{bad:x}");
    }
}

#[test]
fn replies_match_the_client_readers() {
    // 00DB8EE0, 00DB8F60, 00DBC990 and 00DBC9F0
    assert_eq!(wire(&WarReply { result: GuildAck::Success }), [1]);
    assert_eq!(wire(&WarEndReply { result: GuildAck::Failure { error: 0x4c1e } }), [2, 0x1e, 0x4c]);
    assert_eq!(wire(&WarRewardReply { result: GuildAck::Failure { error: 0x4c1e } }), [2, 0x1e, 0x4c]);
    assert_eq!(wire(&WarRewardAnswer::Success { gold: 256 }), [1, 0, 1, 0, 0]);
    assert_eq!(wire(&WarRewardAnswer::Failure { error: NO_WAR_REWARD }), [2, 0x45, 0x4c]);
    // 00DE37F0 and 00DE3FD0
    let given = RoleReply::Success { guild: 9, member: 17, role: role::ENGINEER };
    assert_eq!(wire(&given), [1, 9, 0, 0, 0, 17, 0, 0, 0, 0x20]);
    assert_eq!(wire(&RoleReply::Failure { error: 0x4c5b }), [2, 0x5b, 0x4c]);
    let change = RoleChange { guild: 9, name: "Bo".into(), role: role::DEPUTY };
    assert_eq!(wire(&change), [9, 0, 0, 0, 2, 0, b'B', b'o', 2]);
}

#[test]
fn the_other_master_is_asked_with_the_terms() {
    // 00DC1D60 reads the kind and the ID, 00DB8FC0 the rest
    let question = PartyInvitation::War { uid: 23, guild: "Dawn".into(), terms: TERMS };
    let expected = [
        &[10, 23, 0, 0, 0, 4, 0][..],
        b"Dawn",
        &[0, 0, 0x84, 0, 0x0a, 2, 7, 0, 0, 0],
    ];
    assert_eq!(wire(&question), expected.concat());
}

fn entry() -> WarEntry {
    let war = WarDefinition { id: 5, remaining_secs: 600, victory: 1, gold: 0, guilds: [9, 10], points: [0, 3] };
    WarEntry { war, enemy: "Dusk".into() }
}

/// 006F8280, then the name.
const ENTRY: [u8; 35] = [
    5, 0, 0, 0, 0x58, 2, 0, 0, 1, 0, 0, 0, 0, 9, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0, 0, 4, 0, b'D', b'u', b's', b'k',
];

#[test]
fn wars_match_the_client_readers() {
    // 007129F0
    assert_eq!(wire(&WarList { wars: vec![entry()] }), [&[1][..], &ENTRY].concat());
    // 00DB9A50 and its table 00DBC11C
    assert_eq!(wire(&GuildChange::WarStarted { entry: entry() }), [&[0x19][..], &ENTRY].concat());
    assert_eq!(wire(&GuildChange::WarClosing { war: 5 }), [0x1a, 5, 0, 0, 0]);
    assert_eq!(wire(&GuildChange::WarOver { war: 5, winner: 9 }), [0x1c, 5, 0, 0, 0, 9, 0, 0, 0]);
    let kill = GuildChange::WarKill { scorer: WarScorer::Enemy, war: 5, points: 300, member: 17, name: "Bo".into() };
    assert_eq!(wire(&kill), [0x1d, 2, 5, 0, 0, 0, 0x2c, 1, 0, 0, 17, 0, 0, 0, 2, 0, b'B', b'o']);
    assert_eq!(wire(&GuildChange::WarRemaining { war: 5, secs: 60 }), [0x1f, 5, 0, 0, 0, 60, 0, 0, 0]);
    let renamed = GuildChange::WarRenamed { guild: 10, name: "Bo".into() };
    assert_eq!(wire(&renamed), [0x23, 10, 0, 0, 0, 2, 0, b'B', b'o']);
    let refused = |answer| wire(&GuildChange::WarRefused { answer });
    assert_eq!(refused(WarRefusal::Refused { guild: "Bo".into() }), [0x32, 0, 2, 0, b'B', b'o']);
    assert_eq!(refused(WarRefusal::NoAnswer { guild: "Bo".into() }), [0x32, 2, 2, 0, b'B', b'o']);
}

#[test]
fn crests_match_the_client_readers() {
    // 00DC7F70
    let mut pixels = [0; CREST_BYTES];
    (pixels[0], pixels[255]) = (3, 0xff);
    let reply = wire(&CrestReply::Success { kind: GUILD_CREST, number: 6, pixels, guild: "Dawn".into() });
    assert_eq!(reply.len(), 1 + 1 + 4 + 256 + 2 + 4);
    assert_eq!(reply[..7], [1, 1, 6, 0, 0, 0, 3]);
    assert_eq!(reply[261..], [0xff, 4, 0, b'D', b'a', b'w', b'n']);
    // 00DE3310
    let guild = CrestChange::Guild { guild: 9, name: "Bo".into(), number: 6 };
    assert_eq!(wire(&guild), [1, 9, 0, 0, 0, 2, 0, b'B', b'o', 6, 0, 0, 0]);
    let alliance = CrestChange::Alliance { alliance: 3, guilds: vec!["Bo".into()], number: 6 };
    assert_eq!(wire(&alliance), [2, 3, 0, 0, 0, 1, 2, 0, b'B', b'o', 6, 0, 0, 0]);
}
