//! Skill effects between players and monsters, as the clients around them see them.
use super::*;
use crate::game::status::sync_run_speed;
use silkroad_protocol::movement::ChangeSpeed;

fn speeds(peer: &DetachedPeer) -> Vec<(u32, f32, f32)> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| packet.as_packet::<ChangeSpeed>().map(|s| (s.entity, s.walk_speed, s.running_speed)))
        .collect()
}

#[test]
fn frostbite_and_dull_slow_players_and_monsters_until_they_end() {
    for kind in [BadStatusType::Frostbite, BadStatusType::Dull] {
        let mut app = arena();
        app.add_systems(Update, tick_status_and_buffs)
            .add_systems(PostUpdate, sync_run_speed.before(crate::sync::synchronize_updates));
        let (victim, own) = player(&mut app, 1, 0, field(0.));
        let (bystander, near) = player(&mut app, 2, 0, field(0.));
        let monster = mob(&mut app, 3, field(0.));
        let corpse = mob(&mut app, 4, field(0.));
        see(&mut app, victim, &[bystander, monster]);
        see(&mut app, bystander, &[victim, monster, corpse]);
        see(&mut app, monster, &[victim, bystander]);
        see(&mut app, corpse, &[bystander]);
        step(&mut app, 10);
        assert_eq!((speeds(&own), speeds(&near)), (vec![], vec![]), "nothing to tell");
        app.world_mut().get_mut::<Health>(corpse.0).unwrap().reduce(1_000);
        for target in [victim, monster, corpse] {
            let mut status = app.world_mut().get_mut::<ActiveStatusEffects>(target.0).unwrap();
            status.bad_status.apply(kind, 5_000, 0, 1, 99);
        }
        step(&mut app, 10);
        let sorted = |peer| { let mut all = speeds(peer); all.sort_by_key(|s| s.0); all };
        let slow = vec![(1, 16. * 0.65, 32.5), (3, 16. * 0.65, 32.5)];
        assert_eq!((sorted(&own), sorted(&near)), (slow.clone(), slow));
        let agent = app.world().get::<Agent>(monster.0).unwrap();
        assert_eq!((agent.walking_speed, agent.running_speed, agent.berserk_speed), (16. * 0.65, 32.5, 100.));
        step(&mut app, 100);
        assert_eq!((speeds(&own), speeds(&near)), (vec![], vec![]), "told once");
        step(&mut app, 5_000);
        let normal = vec![(1, 16., 50.), (3, 16., 50.)];
        assert_eq!((sorted(&own), sorted(&near)), (normal.clone(), normal));
    }
}

#[test]
fn everybody_near_sees_a_flower_buff_start_change_and_end_once() {
    use crate::comp::player::{Buffed, FlowerBuff};
    use crate::game::inventory::{expire_flower_buffs, start_flower_buff};
    use silkroad_protocol::world::{SingleBuffRemoved, TimedItemBuffAdded};
    // The token, and the time left of a buff that starts.
    let told = |peer: &DetachedPeer| -> Vec<(u32, Option<u32>)> {
        std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| match packet.as_packet::<TimedItemBuffAdded>() {
                Some(added) => {
                    assert_eq!((added.entity, added.skill_id), (1, 77));
                    Some((added.token, Some(added.remaining_ms)))
                },
                None => packet.as_packet::<SingleBuffRemoved>().map(|gone| (gone.token, None)),
            })
            .collect()
    };
    let mut app = arena();
    app.add_systems(Update, expire_flower_buffs);
    let (owner, own) = player(&mut app, 1, 0, field(0.));
    let (bystander, near) = player(&mut app, 2, 0, field(0.));
    let (_, far) = player(&mut app, 3, 0, field(0.));
    see(&mut app, owner, &[bystander]);
    let mut buffs = Buffed::default();
    for token in [5, 6] {
        let flower = FlowerBuff { token, skill_id: 77, expires_at: Duration::from_secs(10) };
        start_flower_buff(&mut buffs, flower, owner.0, 1, 10_000, app.world().resource());
    }
    put(&mut app, owner, buffs);
    step(&mut app, 10);
    let start = vec![(5, Some(10_000)), (5, None), (6, Some(10_000))];
    assert_eq!((told(&own), told(&near)), (start.clone(), start));
    step(&mut app, 9_000);
    assert_eq!((told(&own), told(&near)), (vec![], vec![]));
    step(&mut app, 1_000);
    step(&mut app, 1_000);
    assert_eq!((told(&own), told(&near)), (vec![(6, None)], vec![(6, None)]));
    assert_eq!(told(&far), vec![], "out of sight");
}
