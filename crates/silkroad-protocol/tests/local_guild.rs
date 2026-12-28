mod tests {
    use silkroad_protocol::local_guild::*;
    use skrillax_serde::*;
    #[test]
    fn official_authority_layout() {
        let ctx = SerdeContext::default();
        let mut buf = bytes::BytesMut::new();
        GuildTransfer { npc: 42, member: 17 }.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(&buf[..], &[42, 0, 0, 0, 17, 0, 0, 0]);
        buf.clear();
        GuildPermissions {
            changes: vec![Grant { member: 17, rights: 2 }, Grant { member: 18, rights: 31 }],
        }
        .write_to(&mut buf, &ctx)
        .unwrap();
        assert_eq!(&buf[..], &[2, 17, 0, 0, 0, 2, 0, 0, 0, 18, 0, 0, 0, 31, 0, 0, 0]);
        assert!(GuildPermissions::read_from(&mut &buf[..16], &ctx).is_err());
        buf.clear();
        GuildRow {
            id: 17,
            name: "A".into(),
            rank: 1,
            level: 20,
            permissions: 3,
            ..Default::default()
        }
        .write_to(&mut buf, &ctx)
        .unwrap();
        assert_eq!(&buf[..17], &[17, 0, 0, 0, 1, 0, 65, 1, 20, 0, 0, 0, 0, 3, 0, 0, 0]);
    }
    /// 00712190 and 00707D10. The war page (00EAEC8A) shows the first war value
    /// and a kill (00EACBF0) adds to all three. The model picks the race (00EB9967).
    #[test]
    fn member_rows_carry_the_war_values_before_the_nickname_and_the_model_after_it() {
        let ctx = SerdeContext::default();
        let mut buf = bytes::BytesMut::new();
        let row = GuildRow { id: 17, name: "A".into(), nickname: "Bo".into(), model: 1907, siege: 2, ..Default::default() };
        row.write_to(&mut buf, &ctx).unwrap();
        let mut expected = vec![17, 0, 0, 0, 1, 0, b'A', 0, 0];
        expected.extend([0; 8 + 12]);
        expected.extend([2, 0, b'B', b'o', 0x73, 7, 0, 0, 2]);
        expected.extend([0; 2 + 4 + 4 + 1]);
        assert_eq!(&buf[..], &expected[..]);
    }
    #[test]
    fn native_prompts_and_removal_have_distinct_discriminators() {
        use silkroad_protocol::party::PartyInvitation;
        let ctx = SerdeContext::default();
        let mut bytes = bytes::BytesMut::new();
        PartyInvitation::Guild {
            uid: 23,
            sender: "Pep".into(),
            guild: "Dawn".into(),
        }
        .write_to(&mut bytes, &ctx)
        .unwrap();
        assert_eq!(&bytes[..], b"\x05\x17\x00\x00\x00\x03\x00Pep\x04\x00Dawn");
        assert!(matches!(
            PartyInvitation::read_from(&mut &bytes[..], &ctx).unwrap(),
            PartyInvitation::Guild { uid: 23, .. }
        ));
        assert!(PartyInvitation::read_from(&mut &bytes[..7], &ctx).is_err());
        bytes.clear();
        PartyInvitation::Join {
            inviter: 23,
            settings: 5,
        }
        .write_to(&mut bytes, &ctx)
        .unwrap();
        assert_eq!(&bytes[..], &[3, 23, 0, 0, 0, 5]);
        bytes.clear();
        GuildChange::Removed { id: 42, reason: 2 }
            .write_to(&mut bytes, &ctx)
            .unwrap();
        assert_eq!(&bytes[..], &[3, 42, 0, 0, 0, 2]);
        assert_eq!(CREATE_MASK | 5, 0x2005);
    }
    #[test]
    fn native_guild_creation_layout() {
        let ctx = SerdeContext::default();
        let mut buf = bytes::BytesMut::new();
        GuildCreate {
            npc: 0x1234,
            name: "Dawn".into(),
        }
        .write_to(&mut buf, &ctx)
        .unwrap();
        assert_eq!(&buf[..], &[0x34, 0x12, 0, 0, 4, 0, b'D', b'a', b'w', b'n']);
        buf.clear();
        GuildCreated {
            result: Creation::Failure { error: 0x4c0a },
        }
        .write_to(&mut buf, &ctx)
        .unwrap();
        assert_eq!(&buf[..], &[2, 10, 76]);
    }
    #[test]
    fn full_roster_and_management_request_round_trip() {
        let state = GuildState {
            status: "Rank updated".into(),
            guild: 42,
            name: "Dawn".into(),
            grade: 3,
            rights: 31,
            inviter: String::new(),
            members: (0..50)
                .map(|i| Member {
                    id: i + 1,
                    rights: if i == 0 { 31 } else { 0 },
                    name: format!("Test{i}"),
                    grade: if i == 0 { 3 } else { 1 },
                    level: 110,
                })
                .collect(),
        };
        let mut buf = bytes::BytesMut::new();
        let ctx = SerdeContext::default();
        state.write_to(&mut buf, &ctx).unwrap();
        assert_eq!(GuildState::read_from(&mut &buf[..], &ctx).unwrap(), state);
        assert!(GuildState::read_from(&mut &buf[..buf.len() - 1], &ctx).is_err());
        buf.clear();
        let req = GuildRequest {
            op: PROMOTE,
            guild: 42,
            argument: "Test49".into(),
        };
        req.write_to(&mut buf, &ctx).unwrap();
        let reply = GuildRequest::read_from(&mut &buf[..], &ctx).unwrap();
        assert_eq!((reply.op, reply.guild, reply.argument), (PROMOTE, 42, "Test49".into()));
    }
}

/// Unpacked like the client does it from 00707F54 on.
#[test]
fn dates_start_at_one() {
    let time = |text: &str| text.parse::<chrono::DateTime<chrono::Utc>>().unwrap();
    let raw = silkroad_protocol::local_guild::packed_date(time("2026-12-25T23:59:58Z"));
    let fields = [raw & 63, raw >> 6 & 15, raw >> 10 & 31, raw >> 15 & 31, raw >> 20 & 63, raw >> 26];
    assert_eq!(fields, [26, 12, 25, 23, 59, 58]);
    for unknown in ["1999-12-31T23:59:59Z", "2064-01-01T00:00:00Z"] {
        assert_eq!(silkroad_protocol::local_guild::packed_date(time(unknown)), 0);
    }
}
