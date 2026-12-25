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
