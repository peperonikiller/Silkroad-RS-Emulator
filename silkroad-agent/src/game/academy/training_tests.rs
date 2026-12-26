use super::super::store::Exit;
use super::super::tests::{group, Game};
use super::*;
use AcademyRole::{Apprentice, Guardian};

fn held(own: Option<(i64, u32)>, shares: &[(u32, i64, u32)]) -> Held {
    let at = |minutes| Utc::now() + TimeDelta::minutes(minutes);
    Held {
        own: own.map(|(age, points)| Own { started: at(-age), points }),
        shares: shares.iter().map(|&(source, left, points)| Share { source, expires: at(left), points }).collect(),
    }
}

fn duo() -> Game {
    Game::with([60, 50, 20, 20, 20, 20], group(1, &[(100, Guardian), (101, Apprentice), (102, Apprentice)]))
}

fn hold(game: &mut Game, i: usize, apprentice: bool, held: Held) {
    let player = game.e(i);
    game.app.world_mut().resource_mut::<Training>().hold_for_test(player, 100 + i as u32, 7, apprentice, held);
}

#[test]
fn every_monster_adds_and_uses_points() {
    let now = Utc::now();
    let player = Entity::from_raw_u32(1).unwrap();
    let mut training = Training::default();
    assert_eq!(training.hunted_at(player, 1000, now), 0, "no member");
    training.hold_for_test(player, 102, 7, true, held(None, &[(102, 60, 15), (103, 30, 10), (104, -1, 500)]));
    assert_eq!(training.hunted_at(player, 0, now), 0);
    assert_eq!(training.buffs(102, now).unwrap().own, None);
    // The one that ends first, then the rest of the other. The one that is over gives nothing.
    for (bonus, left) in [(100, vec![(102, 15)]), (100, vec![(102, 5)]), (100, vec![]), (0, vec![])] {
        assert_eq!(training.hunted_at(player, 999, now), bonus);
        let points: Vec<_> = training.buffs(102, now).unwrap().shares.iter().map(|(&id, share)| (id, share.1)).collect();
        assert_eq!(points, left);
    }
    assert_eq!(training.buffs(102, now).unwrap().own, Some((ACADEMY_BUFF_MINUTES, 40)));
    // After a day it stays as it is.
    let later = now + lifetime();
    training.hunted_at(player, 999, later);
    assert_eq!(training.buffs(102, later).unwrap().own, Some((0, 40)));
    // A guardian only uses what was passed on.
    training.hold_for_test(player, 102, 7, false, held(None, &[]));
    training.hunted_at(player, 999, now);
    assert_eq!(training.buffs(102, now).unwrap().own, None);
}

#[test]
fn a_buff_is_passed_on_while_the_guardian_is_here() {
    let mut game = duo();
    hold(&mut game, 0, false, held(None, &[]));
    hold(&mut game, 1, true, held(Some((120, 100)), &[]));
    hold(&mut game, 2, true, held(Some((30, 100)), &[]));
    game.app.update();
    let shown = game.got::<AcademyTraining>(1);
    assert!(matches!(shown[..], [AcademyTraining::Shown { minutes: 1319..=1320, points: 100 }]), "{shown:?}");
    // Too young, a guardian and somebody without an academy.
    for i in [2, 0, 4] {
        game.send(i, AcademyPassBuff);
        assert!(game.got::<AcademyShares>(i).is_empty());
    }
    assert_eq!(game.app.world().resource::<Training>().working_for_test(102), None);

    game.send(1, AcademyPassBuff);
    assert_eq!(game.app.world().resource::<Training>().working_for_test(101), Some("pass"));
    // Asking again changes nothing. The running job is the only one.
    game.send(1, AcademyPassBuff);
    let outcome = Outcome { held: held(None, &[(101, 1440, 80)]), passed: true };
    game.app.world_mut().resource_mut::<Training>().answer_for_test(101, outcome);
    game.app.update();
    let (mut cleared, mut received) = (0, Vec::new());
    while let Some(packet) = game.people[1].1.sent() {
        match packet.opcode() {
            0x3C82 => {
                assert!(matches!(packet.into_packet(), Ok(AcademyTraining::Cleared)));
                cleared += 1;
            },
            0xB483 => received.extend(packet.into_packet::<AcademyShares>().ok()),
            _ => {},
        }
    }
    assert_eq!(cleared, 1);
    let [AcademyShares::Received { shares }] = &received[..] else { panic!("{received:?}") };
    assert_eq!((shares.len(), shares[0].member, shares[0].points), (1, 101, 80));
    // The points of the guardian are read again and shown with the sender.
    assert_eq!(game.app.world().resource::<Training>().working_for_test(100), Some("read"));
    let outcome = Outcome { held: held(None, &[(101, 1440, 20)]), passed: false };
    game.app.world_mut().resource_mut::<Training>().answer_for_test(100, outcome);
    game.app.update();
    let received = game.got::<AcademyShares>(0);
    assert!(matches!(&received[..], [AcademyShares::Received { shares }] if shares[0].points == 20), "{received:?}");
}

#[test]
fn an_absent_guardian_receives_nothing() {
    let mut game = duo();
    hold(&mut game, 1, true, held(Some((120, 100)), &[]));
    let guardian = game.e(0);
    game.app.world_mut().despawn(guardian);
    game.app.update();
    game.send(1, AcademyPassBuff);
    assert_eq!(game.got::<AcademyShares>(1), [AcademyShares::GuardianOffline]);
    assert_eq!(game.app.world().resource::<Training>().working_for_test(101), None);
}

#[test]
fn buffs_end_before_the_farewell() {
    let mut game = duo();
    hold(&mut game, 0, false, held(None, &[(101, 60, 20)]));
    hold(&mut game, 1, true, held(Some((10, 30)), &[(101, 60, 50)]));
    game.app.update();
    assert!(matches!(&game.got::<AcademyShares>(0)[..], [AcademyShares::Shown { .. }]));
    game.quiet();
    let left = group(2, &[(100, Guardian), (102, Apprentice)]);
    game.academies().learn(Report { groups: vec![left], exits: vec![(101, Exit::Left)], ..default() });
    game.app.update();
    // The order on the wire: 0xe00090 reads the own entry, which the farewell removes.
    let mut order = Vec::new();
    while let Some(packet) = game.people[1].1.sent() {
        order.push(packet.opcode());
    }
    let last_buff = order.iter().rposition(|&opcode| opcode == 0x3C82 || opcode == 0xB483).expect("cleared");
    let farewell = order.iter().position(|&opcode| opcode == 0x3C80 || opcode == 0x3C81).expect("a farewell");
    assert!(order.contains(&0x3C82) && order.contains(&0xB483) && last_buff < farewell, "{order:x?}");
    // The guardian loses what came from the member who left.
    assert!(matches!(&game.got::<AcademyShares>(0)[..], [AcademyShares::Cleared { shares }] if shares[0].member == 101));
}
