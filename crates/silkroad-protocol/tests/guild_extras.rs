//! Exact bytes for the client functions named in `guild_extras.rs`.
use silkroad_protocol::guild_extras::*;
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationRequest as Op, InventoryOperationResponseData as Done,
    InventoryOperationResult,
};
use silkroad_protocol::local_guild::{GuildAck, GuildChange, GuildRoster};
use silkroad_protocol::party::PartyInvitation;
use skrillax_serde::*;

fn wire(value: &impl Serialize) -> Vec<u8> {
    let mut buffer = bytes::BytesMut::new();
    value.write_to(&mut buffer, &SerdeContext::default()).unwrap();
    buffer.to_vec()
}

fn parse<T: Deserialize>(bytes: &[u8]) -> T {
    let mut rest = bytes;
    let value = T::read_from(&mut rest, &SerdeContext::default()).unwrap();
    assert!(rest.is_empty(), "{} bytes left", rest.len());
    value
}

fn cut_short<T: Deserialize>(bytes: &[u8]) {
    for end in 0..bytes.len() {
        assert!(T::read_from(&mut &bytes[..end], &SerdeContext::default()).is_err(), "{end}");
    }
}

#[test]
fn mercenary_ability_layouts_include_reset_and_permission_denied() {
    use skrillax_packet::Packet;
    assert_eq!(MercenaryAbilityRequest::ID, 0x7259);
    assert_eq!(MercenaryAbilityReply::ID, 0xb259);
    for ability in [0, 1, 2, 4, 8, 16] {
        let request = [4, 3, 2, 1, ability];
        assert_eq!(parse::<MercenaryAbilityRequest>(&request), MercenaryAbilityRequest { npc: 0x01020304, ability });
        cut_short::<MercenaryAbilityRequest>(&request);
        assert_eq!(wire(&MercenaryAbilityReply::Success { ability }), [1, ability]);
    }
    assert_eq!(wire(&MercenaryAbilityReply::Failure { error: 0x4c52 }), [2, 0x52, 0x4c]);
    cut_short::<MercenaryAbilityReply>(&[2, 0x52, 0x4c]);
}

#[test]
fn requests_match_the_client_writers() {
    // 00D3FFE0: two UTF-16 strings, counted in units.
    let notice: NoticeRequest = parse(&[2, 0, b'H', 0, 0x00, 0xac, 1, 0, b'x', 0]);
    assert_eq!((notice.title.as_str(), notice.text.as_str()), ("H가", "x"));
    cut_short::<NoticeRequest>(&[2, 0, b'H', 0, 0x00, 0xac, 1, 0, b'x', 0]);
    // 00D403F0, 00D3FF20 and 00D3FCF0: one number.
    assert_eq!(parse::<ContributeRequest>(&[0x10, 0x27, 0, 0]).amount, 10_000);
    assert_eq!(parse::<LevelUpRequest>(&[77, 0, 0, 0]).npc, 77);
    assert_eq!(parse::<AllianceExpel>(&[9, 0, 0, 0]).guild, 9);
    // 00D40210: member, then a byte string.
    let title: TitleRequest = parse(&[17, 0, 0, 0, 3, 0, b'A', b'c', b'e']);
    assert_eq!((title.member, title.title.as_str()), (17, "Ace"));
    // 00D4A000 and 00D3C140: the guild manager.
    for bytes in [[42u8, 0, 0, 0], [0, 0, 0, 0x80]] {
        let id = u32::from_le_bytes(bytes);
        assert_eq!(parse::<StorageOpen>(&bytes).npc, id);
        assert_eq!(parse::<StorageClose>(&bytes).npc, id);
        assert_eq!(parse::<StorageContent>(&bytes).npc, id);
        assert_eq!(parse::<AllianceInvite>(&bytes).target, id);
    }
    // 00D3FE80 writes nothing.
    parse::<AllianceLeave>(&[]);
}

#[test]
fn storage_moves_use_the_operations_of_the_guild_window() {
    // 008776C0
    let moved: InventoryOperation = parse(&[0x1d, 3, 40, 5, 0, 42, 0, 0, 0]);
    assert!(matches!(moved.data, Op::MoveGuild { source: 3, target: 40, amount: 5, npc_unique_id: 42 }));
    // 008775F0
    let stored: InventoryOperation = parse(&[0x1e, 17, 40, 42, 0, 0, 0]);
    assert!(matches!(stored.data, Op::DepositGuildItem { inventory_slot: 17, chest_slot: 40, npc_unique_id: 42 }));
    let taken: InventoryOperation = parse(&[0x1f, 40, 17, 42, 0, 0, 0]);
    assert!(matches!(taken.data, Op::WithdrawGuildItem { chest_slot: 40, inventory_slot: 17, npc_unique_id: 42 }));
    // 00877530
    let gold: InventoryOperation = parse(&[0x20, 1, 0, 0, 0, 0, 0, 0, 0]);
    assert!(matches!(gold.data, Op::DepositGuildGold { amount: 1 }));
    let gold: InventoryOperation = parse(&[0x21, 0, 0, 0, 0, 1, 0, 0, 0]);
    assert!(matches!(gold.data, Op::WithdrawGuildGold { amount: 0x1_0000_0000 }));

    let done = |data| wire(&InventoryOperationResult::Success(data));
    assert_eq!(done(Done::MoveGuild { source_slot: 3, target_slot: 40, amount: 5 }), [1, 0x1d, 3, 40, 5, 0]);
    assert_eq!(done(Done::DepositGuildItem { inventory_slot: 17, chest_slot: 40 }), [1, 0x1e, 17, 40]);
    assert_eq!(done(Done::WithdrawGuildItem { chest_slot: 40, inventory_slot: 17 }), [1, 0x1f, 40, 17]);
    assert_eq!(done(Done::DepositGuildGold { amount: 7 }), [1, 0x20, 7, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(done(Done::WithdrawGuildGold { amount: 7 }), [1, 0x21, 7, 0, 0, 0, 0, 0, 0, 0]);
}

#[test]
fn replies_match_the_client_readers() {
    let refused = || GuildAck::Failure { error: 0x4c1e };
    // 00DBC2A0, 00DBC200, 00DE6BD0, 00DB9850, 00DBC1A0 and 00DB97F0.
    assert_eq!(wire(&NoticeReply { result: GuildAck::Success }), [1]);
    assert_eq!(wire(&LevelUpReply { result: refused() }), [2, 0x1e, 0x4c]);
    assert_eq!(wire(&StorageClosed { result: GuildAck::Success }), [1]);
    assert_eq!(wire(&StorageContentReply { result: refused() }), [2, 0x1e, 0x4c]);
    assert_eq!(wire(&AllianceInviteReply { result: refused() }), [2, 0x1e, 0x4c]);
    assert_eq!(wire(&AllianceLeaveReply { result: GuildAck::Success }), [1]);
    assert_eq!(wire(&AllianceExpelReply { result: GuildAck::Success }), [1]);
    // 00DE4E40
    assert_eq!(wire(&ContributeReply::Success { amount: 300 }), [1, 44, 1, 0, 0]);
    assert_eq!(wire(&ContributeReply::Failure { error: 0x4c1b }), [2, 0x1b, 0x4c]);
    // 00DE4590 and 00DE4960
    let title = TitleReply::Success { guild: 9, member: 17, title: "Ace".into() };
    assert_eq!(wire(&title), b"\x01\x09\0\0\0\x11\0\0\0\x03\0Ace");
    let change = TitleChange { guild: 9, name: "Bo".into(), title: "Ace".into() };
    assert_eq!(wire(&change), b"\x09\0\0\0\x02\0Bo\x03\0Ace");
}

#[test]
fn a_busy_storage_always_names_its_user() {
    // 00DE5910 reads the name after 4C48 and only then.
    assert_eq!(wire(&StorageOpened::success()), [1]);
    assert_eq!(wire(&StorageOpened::failure(0x4c4a)), [2, 0x4a, 0x4c]);
    assert_eq!(wire(&StorageOpened::in_use("Bo".into())), b"\x02\x48\x4c\x02\0Bo");
    assert_eq!(wire(&StorageOpened::failure(STORAGE_IN_USE)), b"\x02\x48\x4c\0\0");
    // 00DE31F0, 00DE32A0 and 00DE32D0
    assert_eq!(wire(&StorageBegin { gold: 0x0102 }), [2, 1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(wire(&StorageChunk { data: vec![30, 0] }), [30, 0]);
    assert!(wire(&StorageEnd).is_empty());
}

#[test]
fn live_changes_send_exactly_the_masked_fields() {
    // 00EB5B70
    let guild = |info| wire(&GuildChange::Guild { info });
    assert_eq!(guild(GuildInfo::points(5)), [5, 8, 5, 0, 0, 0]);
    assert_eq!(guild(GuildInfo::level(2, 5)), [5, 12, 2, 5, 0, 0, 0]);
    let notice = Notice { title: "A".into(), text: "가".into() };
    assert_eq!(guild(GuildInfo::notice(notice)), [5, 16, 1, 0, b'A', 0, 1, 0, 0x00, 0xac]);
    // 00EB6400
    let member = |info| wire(&GuildChange::Member { info });
    assert_eq!(member(MemberInfo::offline(17, false)), [6, 17, 0, 0, 0, 2, 0]);
    assert_eq!(member(MemberInfo::offline(17, true)), [6, 17, 0, 0, 0, 2, 1]);
    assert_eq!(member(MemberInfo::contribution(17, 300)), [6, 17, 0, 0, 0, 8, 44, 1, 0, 0]);
    assert_eq!(member(MemberInfo::level(17, 20, 21)), [6, 17, 0, 0, 0, 1, 20, 21]);
    assert_eq!(member(MemberInfo::region(17, 25000)), [6, 17, 0, 0, 0, 128, 0xa8, 0x61]);
}

#[test]
fn the_roster_carries_the_notice_and_alliances_follow_it() {
    // 00712190
    let mut roster = GuildRoster {
        id: 9,
        name: "Dawn".into(),
        level: 2,
        points: 7,
        title: String::new(),
        notice: String::new(),
        emblem: 0,
        flags: 0,
        members: vec![],
        votes: vec![],
    };
    let head = b"\x09\0\0\0\x04\0Dawn\x02\x07\0\0\0";
    let tail = [0u8; 7];
    assert_eq!(wire(&roster), [&head[..], &[0; 4], &tail].concat());
    roster.title = "A".into();
    roster.notice = "bc".into();
    assert_eq!(wire(&roster), [&head[..], &[1, 0, b'A', 0, 2, 0, b'b', 0, b'c', 0], &tail].concat());
    // 007116F0
    let info = AllianceInfo {
        id: 3,
        emblem: 0,
        leader: 9,
        guilds: vec![AllianceGuild { id: 9, name: "Dawn".into(), level: 2, master: "Bo".into(), model: 1907, members: 4 }],
    };
    let guild = b"\x09\0\0\0\x04\0Dawn\x02\x02\0Bo\x73\x07\0\0\x04";
    assert_eq!(wire(&info), [&[3, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 1], &guild[..]].concat());
    // 00DC2A3E
    assert_eq!(wire(&PartyInvitation::Alliance { uid: 23 }), [6, 23, 0, 0, 0]);
}

#[test]
fn level_tables_match_the_client() {
    // 0146A8B8, 0146A8C8 and 0146BE28
    assert_eq!(level_cost(1), Some((5_400, 3_000_000)));
    assert_eq!(level_cost(4), Some((378_000, 21_000_000)));
    assert_eq!((level_cost(0), level_cost(5), level_cost(255)), (None, None, None));
    assert_eq!([0, 1, 2, 3, 4, 5, 9].map(member_limit), [15, 15, 20, 25, 35, 50, 50]);
}
