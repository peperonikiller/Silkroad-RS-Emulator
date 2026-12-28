use super::*;
use bytes::BytesMut;
use chrono::{TimeZone, Utc};
use std::fmt::Debug;

fn bytes(value: &impl Serialize) -> Vec<u8> {
    let mut out = BytesMut::new();
    value.write_to(&mut out, &SerdeContext::default()).unwrap();
    assert_eq!(value.byte_size(), out.len());
    out.to_vec()
}

fn read<T: Deserialize + Debug>(mut data: &[u8]) -> T {
    let value = T::read_from(&mut data, &SerdeContext::default()).unwrap();
    assert!(data.is_empty());
    value
}

fn time() -> ExpandedSilkroadTime {
    Utc.with_ymd_and_hms(2026, 12, 23, 10, 11, 12).unwrap().try_into().unwrap()
}

const TIME: [u8; 16] = [0xea, 7, 12, 0, 23, 0, 10, 0, 11, 0, 12, 0, 0, 0, 0, 0];

fn member() -> AcademyMember {
    AcademyMember {
        character: 7,
        id: 7,
        model: 1907,
        name: "A".into(),
        role: AcademyRole::Apprentice,
        unknown: 0,
        joined: time(),
        level: 9,
        max_level: 10,
        honor: 0x0102,
        offline: true,
        place: AcademyPlace { world: 1, region: 25255, x: 2, height: 3, z: -4 },
        visible_name: "A".into(),
    }
}

fn member_bytes() -> Vec<u8> {
    let mut out = vec![7, 0, 0, 0, 7, 0, 0, 0, 0x73, 7, 0, 0, 1, 0, b'A', 2, 0];
    out.extend(TIME);
    out.extend([9, 10, 2, 1, 0, 0, 1, 1, 0, 0, 0, 0xa7, 0x62, 2, 0, 3, 0, 0xfc, 0xff, 1, 0, b'A']);
    out
}

fn snapshot() -> AcademySnapshot {
    AcademySnapshot {
        academy: 5,
        founded: time(),
        honor_grade: 0,
        notice: AcademyNotice { title: "T".into(), body: "中".into() },
        members: vec![member()],
    }
}

fn snapshot_bytes() -> Vec<u8> {
    let head: &[u8] = &[5, 0, 0, 0];
    [head, &TIME, &[0, 1, 0, b'T', 0, 1, 0, 0x2d, 0x4e, 1], &member_bytes()].concat()
}

const FORM: [u8; 11] = [5, 0, 0, 0, 5, 0, 0, 0, 1, 1, 0];

fn form() -> AcademyForm {
    AcademyForm { listing: 5, academy: 5, kind: RECRUIT_APPRENTICES, text: "x".into() }
}

fn form_bytes() -> Vec<u8> {
    [&FORM[..], b"x"].concat()
}

#[test]
fn requests_match_the_client_writers() {
    // 0xd421c0, 0xd407b0, 0xd3c850, 0xd3fb90 and 0xd3f0a0.
    assert_eq!(read::<AcademyFound>(&[1, 2, 3, 4]).npc, 0x0403_0201);
    assert_eq!(read::<AcademyInvite>(&[1, 2, 3, 4]).target, 0x0403_0201);
    assert_eq!(read::<AcademyBan>(&[1, 0, b'A']).name, "A");
    assert_eq!(read::<AcademyGraduate>(&[3]).rating, 3);
    assert_eq!(read::<AcademyForceGraduate>(&[1, 0, b'A']).name, "A");
    // 0xd3dfc0 and 0xd41c70 have no fields.
    read::<AcademyDisband>(&[]);
    read::<AcademyLeave>(&[]);
    // 0xd3c3d0.
    let notice: AcademyNotice = read(&[1, 0, b'T', 0, 1, 0, 0x2d, 0x4e]);
    assert_eq!(notice, snapshot().notice);
    // 0xd47590, 0xd49d00, 0xd3de60, 0xd41860 and 0xd41780.
    assert_eq!(read::<AcademyPublish>(&form_bytes()).0, form());
    assert_eq!(read::<AcademyEdit>(&form_bytes()).0, form());
    assert_eq!(read::<AcademyUnpublish>(&[5, 0, 0, 0]).listing, 5);
    assert_eq!(read::<AcademyApply>(&[5, 0, 0, 0]).listing, 5);
    let answer: AcademyApplicantAnswer = read(&[1, 0, 0, 0, 2, 0, 0, 0, 1]);
    assert_eq!((answer.request, answer.applicant, answer.accepted), (1, 2, 1));
}

#[test]
fn answers_match_the_client_readers() {
    // 0xe002b0 and 0xe003c0. The two time limits carry one more number.
    let founded = AcademyFoundResponse(AcademyFounded::Success { academy: snapshot() });
    assert_eq!(bytes(&founded), [vec![1], snapshot_bytes()].concat());
    let failed = |reason, remaining| bytes(&AcademyFoundResponse(AcademyFounded::Failure { reason, remaining }));
    assert_eq!(failed(0x6809, None), [2, 9, 0x68]);
    assert_eq!(failed(FOUNDING_LOCKED, Some(3)), [2, 0x1c, 0x68, 3, 0, 0, 0]);
    let failed = |reason, remaining| bytes(&AcademyDisbandResponse::Failure { reason, remaining });
    assert_eq!(failed(0x682f, None), [2, 0x2f, 0x68]);
    assert_eq!(failed(DISBANDING_LOCKED, Some(3)), [2, 0x1d, 0x68, 3, 0, 0, 0]);
    assert_eq!(bytes(&AcademyDisbandResponse::Success), [1]);
    // 0xdfd820, 0xdf5770, 0xdfe510, 0xe004a0, 0xe00440 and 0xe02740.
    let failure = AcademyResult::Failure { reason: 0x6811 };
    for answer in [
        bytes(&AcademyInviteResponse(failure)),
        bytes(&AcademyBanResponse(failure)),
        bytes(&AcademyLeaveResponse(failure)),
        bytes(&AcademyGraduateResponse(failure)),
        bytes(&AcademyForceGraduateResponse(failure)),
        bytes(&AcademyNoticeResponse(failure)),
    ] {
        assert_eq!(answer, [2, 0x11, 0x68]);
    }
    assert_eq!(bytes(&AcademyInviteResponse(AcademyResult::Success)), [1]);
    use crate::party::PartyInvitation;
    let invitation = PartyInvitation::Academy { inviter: 7, name: "A".into() };
    assert_eq!(bytes(&invitation), [9, 7, 0, 0, 0, 1, 0, b'A']);
}

#[test]
fn matching_answers_match_the_client_readers() {
    // 0xde68b0 and 0xdeba40.
    let published = AcademyPublished::Success { form: form(), graduates: 3 };
    assert_eq!(bytes(&published), [&[1][..], &form_bytes(), &[3, 0, 0, 0]].concat());
    assert_eq!(bytes(&AcademyEdited::Success { form: form() }), [&[1][..], &form_bytes()].concat());
    assert_eq!(bytes(&AcademyEdited::Failure { reason: 0x6817 }), [2, 0x17, 0x68]);
    // 0xde23c0 and 0xde6a30.
    assert_eq!(bytes(&AcademyUnpublished::Success { listing: 5 }), [1, 5, 0, 0, 0]);
    assert_eq!(bytes(&AcademyApplyResponse::Answered { outcome: APPLICATION_UNANSWERED }), [1, 2]);
    assert_eq!(bytes(&AcademyApplyResponse::Failure { reason: 0x682a }), [2, 0x2a, 0x68]);
    // 0xde6740 with 0xddf0a0.
    let applicant = AcademyApplicant {
        request: 1,
        applicant: 2,
        character: 3,
        same_character: 3,
        level: 9,
        max_level: 10,
        model: 1907,
        name: "A".into(),
    };
    let expected = [1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 3, 0, 0, 0, 9, 10, 0x73, 7, 0, 0, 1, 0, b'A'];
    assert_eq!(bytes(&applicant), expected);
}

#[test]
fn a_listing_matches_the_client_reader() {
    // 0xde5150 from 0xde537f on.
    let row = AcademyListing {
        form: form(),
        time: 0,
        level: 60,
        max_level: 61,
        model: 1907,
        guardian: "A".into(),
        graduates: 3,
        honor_grade: 2,
        assistants: 1,
        apprentices: 4,
    };
    let tail: &[u8] = &[60, 61, 0x73, 7, 0, 0, 1, 0, b'A', 3, 0, 0, 0, 2, 1, 0, 0, 0, 4, 0, 0, 0];
    let expected = [&form_bytes(), &[0; 8][..], tail].concat();
    assert_eq!(bytes(&row), expected);
    let page = crate::community::MentorPageResponse::page(3, 1, vec![row]);
    assert_eq!(bytes(&page), [&[1, 3, 1, 1][..], &expected].concat());
}

#[test]
fn changes_match_the_client_reader() {
    // 0xe00910 and 0xe08bb0.
    assert_eq!(bytes(&AcademyInfo(snapshot())), snapshot_bytes());
    let changed = |change| AcademyUpdate::Changed { id: 7, change };
    let entered = AcademyUpdate::Entered(AcademyEntered::Success { academy: snapshot() });
    let place = member().place;
    for (update, expected) in [
        (AcademyUpdate::Disbanded, vec![1]),
        (AcademyUpdate::Joined { member: member() }, [vec![2], member_bytes()].concat()),
        (AcademyUpdate::Removed { id: 7, reason: BANNED }, vec![3, 7, 0, 0, 0, 2]),
        (AcademyUpdate::Graduated { id: 7, forced: true }, vec![4, 7, 0, 0, 0, 1]),
        (changed(AcademyMemberChange::Offline { offline: true }), vec![5, 7, 0, 0, 0, 1, 1]),
        (changed(AcademyMemberChange::MaxLevel { level: 9 }), vec![5, 7, 0, 0, 0, 2, 9]),
        (changed(AcademyMemberChange::Honor { points: 35 }), vec![5, 7, 0, 0, 0, 3, 35, 0, 0, 0]),
        (AcademyUpdate::Grade { grade: 4 }, vec![12, 4]),
        (changed(AcademyMemberChange::Name { name: "B".into() }), vec![5, 7, 0, 0, 0, 5, 1, 0, b'B']),
        (changed(AcademyMemberChange::Level { level: 9 }), vec![5, 7, 0, 0, 0, 6, 9]),
        (changed(AcademyMemberChange::Model { model: 1907 }), vec![5, 7, 0, 0, 0, 7, 0x73, 7, 0, 0]),
        (AcademyUpdate::Notice { notice: snapshot().notice }, vec![7, 1, 0, b'T', 0, 1, 0, 0x2d, 0x4e]),
        (entered, [vec![10, 1], snapshot_bytes()].concat()),
        (AcademyUpdate::Entered(AcademyEntered::Failure { reason: 0x681e }), vec![10, 2, 0x1e, 0x68]),
        (
            AcademyUpdate::Moved { id: 7, name: "A".into(), place },
            vec![13, 7, 0, 0, 0, 1, 0, b'A', 1, 0, 0, 0, 0xa7, 0x62, 2, 0, 3, 0, 0xfc, 0xff],
        ),
    ] {
        assert_eq!(bytes(&update), expected);
    }
}

#[test]
fn the_ranking_matches_the_client() {
    // 0xd3c550 and 0xe00500.
    assert_eq!(read::<AcademyRankingRequest>(&[1, 2, 3, 4]).npc, 0x0403_0201);
    let row = |rank, guild: &str| AcademyRank {
        rank,
        grade: 1,
        name: "A".into(),
        level: 70,
        max_level: 71,
        graduates: 12,
        guild: guild.into(),
    };
    let answer = AcademyRanking::Success { rows: vec![row(1, "Gu"), row(2, "")] };
    let first: &[u8] = &[1, 0, 0, 0, 1, 1, 0, b'A', 70, 71, 12, 0, 0, 0, 2, 0, b'G', b'u'];
    let second: &[u8] = &[2, 0, 0, 0, 1, 1, 0, b'A', 70, 71, 12, 0, 0, 0, 0, 0];
    assert_eq!(bytes(&answer), [&[1, 2], first, second].concat());
    assert_eq!(bytes(&AcademyRanking::Success { rows: vec![] }), [1, 0]);
    assert_eq!(bytes(&AcademyRanking::Failure { reason: 0x6813 }), [2, 0x13, 0x68]);
}

#[test]
fn both_buffs_match_the_client() {
    // 0x866276 has no fields.
    read::<AcademyPassBuff>(&[]);
    // 0xe00090.
    let (minutes, points) = (1380, 40);
    assert_eq!(bytes(&AcademyTraining::Shown { minutes, points }), [1, 0x64, 5, 0, 0, 40, 0, 0, 0]);
    assert_eq!(bytes(&AcademyTraining::TimeOver { minutes: 0, points }), [7, 0, 0, 0, 0, 40, 0, 0, 0]);
    assert_eq!(bytes(&AcademyTraining::Cleared), [5]);
    // 0xdffcb0.
    let shares = vec![AcademyShare { minutes, member: 7, points }];
    let row = [1, 0x64, 5, 0, 0, 7, 0, 0, 0, 40, 0, 0, 0];
    assert_eq!(bytes(&AcademyShares::Received { shares: shares.clone() }), [&[0][..], &row].concat());
    assert_eq!(bytes(&AcademyShares::Shown { shares: shares.clone() }), [&[1][..], &row].concat());
    assert_eq!(bytes(&AcademyShares::Cleared { shares }), [&[5][..], &row].concat());
    assert_eq!(bytes(&AcademyShares::GuardianOffline), [2]);
}
