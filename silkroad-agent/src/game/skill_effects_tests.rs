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
    use silkroad_protocol::world::{BuffAdded, SingleBuffRemoved};
    // The token, and the time left of a buff that starts.
    let told = |peer: &DetachedPeer| -> Vec<(u32, Option<u32>)> {
        std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| match packet.as_packet::<BuffAdded>() {
                Some(added) => {
                    assert_eq!((added.entity, added.skill_id), (1, 77));
                    Some((added.token, added.remaining_ms))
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
    see(&mut app, bystander, &[owner]);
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

fn curse(token: u32) -> crate::comp::status::ActiveSkillBuff {
    let points = |tag: &str, value| SkillParam::Extension { tag: tag.into(), values: vec![value] };
    let skill = dummy_skill(SkillType::Action, vec![SkillParam::Duration(10_000), points("thrd", 63), points("terd", 43)]);
    assert!(crate::game::status::is_timed_curse(&skill));
    crate::game::status::build_skill_buff(&skill, token, 100, 100)
}

#[test]
fn a_curse_on_hit_and_parry_rate_ends_with_time_or_with_the_fight_and_not_by_its_victim() {
    use silkroad_protocol::world::SingleBuffRemoved;
    let removed = |peer: &DetachedPeer| -> Vec<u32> {
        std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| packet.as_packet::<SingleBuffRemoved>().map(|gone| gone.token))
            .collect()
    };
    for (change, wait, ends) in [("none", 10, false), ("time", 10_000, true), ("source off", 10, true)] {
        let mut app = arena();
        app.add_systems(Update, tick_status_and_buffs);
        let (a, _pa) = player(&mut app, 1, 1, field(0.));
        let (b, own) = player(&mut app, 2, 2, field(0.));
        let (bystander, near) = player(&mut app, 3, 0, field(0.));
        see(&mut app, b, &[a, bystander]);
        see(&mut app, bystander, &[b]);
        let mut status = ActiveStatusEffects::default();
        status.note_player_source(1);
        assert!(status.add_curse(curse(70), 1).is_empty());
        assert_eq!(status.add_curse(curse(71), 1), [70], "a second cast replaces the first");
        let mods = status.aggregate_modifiers();
        assert_eq!((mods.hit_rate_flat, mods.parry_rate_flat), (-63., -43.));
        assert!(status.cancel_buff(71).is_none() && status.cancel_buff(9001).is_none());
        put(&mut app, b, status);
        if change == "source off" {
            put(&mut app, a, FreePvp::default());
        }
        step(&mut app, wait);
        let told = if ends { vec![71] } else { vec![] };
        assert_eq!((removed(&own), removed(&near)), (told.clone(), told), "{change}");
        let status = app.world().get::<ActiveStatusEffects>(b.0).unwrap();
        assert_eq!((status.buffs.is_empty(), status.curses.is_empty()), (ends, ends), "{change}");
    }
}

#[test]
fn damage_goes_back_to_an_attacker_in_reach_and_only_once() {
    use crate::game::{damage::handle_damage, reflect::reflect};
    let (swing, magic) = (5, 10);
    // chance, place, kind of attack, damage, both reflect: health of the attacker and of the victim
    for (chance, x, kind, damage, both, left) in [
        (100, 0., swing, 40, false, (80, 60)),
        (100, 0., swing, 40, true, (80, 60)),
        (0, 0., swing, 40, false, (100, 60)),
        (100, 90., swing, 40, false, (80, 60)),
        (100, 120., swing, 40, false, (100, 60)),
        (100, 0., magic, 40, false, (96, 60)),
        (100, 0., swing, 0, false, (100, 100)),
        (100, 0., swing, 100, false, (100, 0)),
    ] {
        let mut app = arena();
        app.add_systems(Update, (reflect, handle_damage).chain());
        let (victim, _peer) = player(&mut app, 1, 0, field(0.));
        let monster = mob(&mut app, 2, field(x));
        let values = vec![chance, 50, 10, 100];
        let skill = dummy_skill(SkillType::Passive, vec![SkillParam::Extension { tag: "dmgr".into(), values }]);
        for target in if both { vec![victim, monster] } else { vec![victim] } {
            let mut status = ActiveStatusEffects::default();
            status.passives.push(crate::game::status::build_skill_buff(&skill, 0, 100, 100));
            put(&mut app, target, status);
        }
        hit(&mut app, monster, victim, damage, strike(vec![SkillParam::Attack { kind, phys: 100, min: 0, max: 0, mag: 0 }]));
        for _ in 0..4 {
            step(&mut app, 10);
        }
        assert_eq!((hp(&app, monster), hp(&app, victim)), left, "chance {chance}, distance {x}, damage {damage}");
    }
}

#[test]
fn red_berserk_sends_the_actual_run_rate_to_both_clients_and_restores_it() {
    use crate::comp::exp::Leveled;
    use crate::comp::player::{Buffed, SpeedDrugBuff};
    use crate::ext::DbPool;
    use crate::persistence::ProgressionWrites;
    use crate::tasks::TaskCreator;
    use silkroad_protocol::world::BerserkRequest;

    let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = arena();
    app.init_resource::<ProgressionWrites>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .add_message::<PlayerInputEvent<BerserkRequest>>()
        .add_systems(Update, crate::game::hwan::update)
        .add_systems(PostUpdate, sync_run_speed.before(crate::sync::synchronize_updates));
    let (runner, own) = player(&mut app, 1, 0, field(0.));
    let (viewer, other) = player(&mut app, 2, 0, field(0.));
    see(&mut app, runner, &[viewer]);
    see(&mut app, viewer, &[runner]);
    put(&mut app, runner, (Leveled::new(25, 25), Buffed::default()));
    let check = |app: &App, rate: f32| {
        let agent = app.world().get::<Agent>(runner.0).unwrap();
        let mode = app.world().get::<MovementState>(runner.0).unwrap();
        assert_eq!(agent.get_speed_value(**mode), rate);
        for peer in [&own, &other] {
            assert_eq!(speeds(peer), vec![(1, 16., rate)]);
        }
    };
    let activate = |app: &mut App| {
        app.world_mut().get_mut::<Player>(runner.0).unwrap().character.berserk_points = 5;
        app.world_mut().write_message(PlayerInputEvent::new(runner.0, BerserkRequest(1)));
        step(app, 1);
    };
    activate(&mut app);
    check(&app, 100.);
    step(&mut app, 500);
    assert!(speeds(&own).is_empty() && speeds(&other).is_empty());
    app.world_mut().get_mut::<Buffed>(runner.0).unwrap().speed_drug = Some(SpeedDrugBuff {
        bonus_percent: 50, base_run_speed: 50., token: 42, skill_id: 42, duration_ms: 120_000,
        expires_at: Duration::from_secs(120), expires_at_unix_ms: i64::MAX,
    });
    step(&mut app, 1);
    check(&app, 150.);
    step(&mut app, 59_499);
    check(&app, 75.);
    activate(&mut app);
    check(&app, 150.);
    app.world_mut().get_mut::<Buffed>(runner.0).unwrap().speed_drug = None;
    step(&mut app, 1);
    check(&app, 100.);
    app.world_mut().get_mut::<Health>(runner.0).unwrap().reduce(100);
    step(&mut app, 1);
    check(&app, 50.);
}
