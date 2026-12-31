use super::*;
use crate::comp::{EntityReference, GameEntity};
use crate::game::contest::Side;
use crate::game::companions::tests::main_bag;
use crate::game::jobs::{tests::outfit, Career};

#[test]
fn charge_only_crosses_a_bar_if_the_loss_exceeds_current_exp() {
    let death = |current, start, rate| {
        let mut level = Leveled::new(current, current);
        let mut xp = Experienced::new(start, 17);
        let lost = LostExperience::charge(&mut level, &mut xp, rate, None, |l| Some(if l == current { 100_000 } else { 80_000 }));
        assert_eq!(level.max_level_reached(), current);
        assert_eq!(xp.sp_experience(), 17);
        let sent: Vec<_> = xp.experience_gains().iter().map(|gain| gain.exp).collect();
        if lost.amount == 0 {
            assert!(sent.is_empty());
        } else {
            assert_eq!(sent, [-(lost.amount as i64)]);
        }
        (level.current_level(), xp.experience(), lost.amount)
    };
    assert_eq!(death(140, 50_000, 2), (140, 48_000, 2_000));
    assert_eq!(death(140, 2_000, 2), (140, 0, 2_000));
    assert_eq!(death(140, 1_999, 2), (139, 79_999, 2_000));
    assert_eq!(death(140, 0, 2), (139, 78_000, 2_000));
    assert_eq!(death(6, 0, 2), (5, 78_000, 2_000));
    assert_eq!(death(5, 50, 2), (5, 0, 50));
    assert_eq!(death(4, 50, 2), (4, 50, 0));
    assert_eq!(death(20, 50_000, 0), (20, 50_000, 0));
    assert_eq!(death(20, 50_000, 255), (19, 30_000, 100_000));
    assert_eq!(death(20, 0, 100), (19, 0, 80_000));
}

#[test]
fn a_refund_can_restore_the_old_level_without_a_second_award() {
    for (start, rate, expected) in [(0, 60, (139, 9_920)), (80, 60, (140, 0)), (100, 60, (140, 20)), (44, 100, (140, 44))] {
        let mut level = Leveled::new(140, 140);
        let mut xp = Experienced::new(start, 9);
        let lost = LostExperience::charge(&mut level, &mut xp, 2, None, |_| Some(10_000));
        assert_eq!(level.current_level(), 139);
        lost.refund(rate, &mut level, &mut xp, false);
        assert_eq!((level.current_level(), xp.experience()), expected);
        assert_eq!((level.max_level_reached(), xp.sp_experience()), (140, 9));
        assert_eq!(xp.experience_gains().len(), 1);
        assert_eq!(xp.experience_gains()[0].new_level, None);

        // Without a reset the client hears of the gain, and of the level once it is back.
        let mut level = Leveled::new(140, 140);
        let mut xp = Experienced::new(start, 9);
        let lost = LostExperience::charge(&mut level, &mut xp, 2, None, |_| Some(10_000));
        lost.refund(rate, &mut level, &mut xp, true);
        assert_eq!((level.current_level(), xp.experience()), expected);
        assert_eq!((level.max_level_reached(), xp.sp_experience()), (140, 9));
        let told: Vec<_> = xp.experience_gains().iter().map(|gain| (gain.exp, gain.new_level)).collect();
        let back = i64::from(rate) * 2;
        assert_eq!(told, [(-200, None), (back, (expected.0 == 140).then_some(140))]);
    }
    let (mut level, mut xp) = (Leveled::new(20, 20), Experienced::new(500, 0));
    LostExperience::for_test(100).refund(0, &mut level, &mut xp, true);
    assert!(xp.experience_gains().is_empty(), "nothing came back, nothing to tell");
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local archive with levels through 140"]
fn earning_the_lost_level_again_grants_no_extra_stats() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    WorldData::load_data_from(&media).unwrap();
    let required = |l| WorldData::levels().get_exp_for_level(l);
    let penalty = required(140).unwrap() * 2 / 100;
    let mut level = Leveled::new(140, 140);
    let mut xp = Experienced::new(penalty - 1, 399);
    let mut sp = crate::comp::exp::SP::new(13);
    let lost = LostExperience::charge(&mut level, &mut xp, 2, None, required);
    assert_eq!(lost.amount, penalty);
    assert_eq!((level.current_level(), xp.experience()), (139, required(139).unwrap() - 1));
    crate::game::exp::apply_gain(&mut level, &mut xp, &mut sp, 140, 45, 2, None, |_| panic!("repeat stat award"));
    assert_eq!((level.current_level(), level.max_level_reached(), xp.experience()), (140, 140, 44));
    assert_eq!((sp.current(), xp.sp_experience()), (14, 1));
    assert_eq!(xp.experience_gains().last().unwrap().new_level, Some(140));
}

#[test]
fn a_loss_is_a_negative_amount_for_the_client() {
    let mut experience = Experienced::new(500, 7);
    experience.lose(200, None);
    experience.lose(900, None);
    assert_eq!((experience.experience(), experience.sp_experience()), (0, 7));
    let sent: Vec<_> = experience.experience_gains().iter().map(|gain| (gain.exp as u64, gain.sp_exp)).collect();
    assert_eq!(sent, [((-200i64) as u64, 0), ((-300i64) as u64, 0)]);
    experience.restore(60);
    assert_eq!((experience.experience(), experience.experience_gains().len()), (60, 2));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn only_a_death_by_a_monster_outside_of_contests_costs_experience() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let whole = WorldData::levels().get_exp_for_level(20).unwrap();
    let price = whole * 2 / 100;
    assert!(price > 0);

    let mut app = App::new();
    app.init_resource::<GameConfig>().add_message::<EntityDeath>().add_systems(Update, lose_experience);
    app.world_mut().resource_mut::<GameConfig>().death_experience_loss = 2;
    let of = |entity| EntityReference(entity, GameEntity { unique_id: 1, ref_id: 1 });
    let monster = app.world_mut().spawn_empty().id();
    let gone = app.world_mut().spawn_empty().id();
    app.world_mut().despawn(gone);
    let opponent = app.world_mut().spawn(Player::for_test("opponent")).id();
    let mut dies = |killer: Option<Entity>, dress: &dyn Fn(&mut EntityWorldMut)| {
        let mut victim =
            app.world_mut().spawn((Player::for_test("victim"), Leveled::new(20, 20), Experienced::new(whole / 2, 0)));
        dress(&mut victim);
        let victim = victim.id();
        app.world_mut().write_message(EntityDeath { died: of(victim), killer: killer.map(of) });
        app.update();
        let lost = whole / 2 - app.world().get::<Experienced>(victim).unwrap().experience();
        assert_eq!(app.world().get::<LostExperience>(victim).map(|last| last.amount).unwrap_or(0), lost);
        app.world_mut().despawn(victim);
        lost
    };
    let plain = |_: &mut EntityWorldMut| {};
    let contest = |kind| move |victim: &mut EntityWorldMut| {
        let mut contests = Contests::default();
        contests.join(Side { kind, id: 1, side: 1 });
        victim.insert(contests);
    };
    let team = |team| move |victim: &mut EntityWorldMut| { victim.insert(FreePvp::in_team(team)); };
    // A monster, or poison that nobody can be named for.
    assert_eq!((dies(Some(monster), &plain), dies(None, &plain)), (price, price));
    assert_eq!((dies(Some(opponent), &plain), dies(Some(monster), &team(0))), (0, price));
    // A cape or a job outfit does not protect from a monster. Organised fights do.
    let killers = [Some(monster), Some(opponent), None, Some(gone)];
    assert_eq!(killers.map(|killer| dies(killer, &team(1))), [price, 0, 0, 0]);
    // Thief, hunter and the later hunter outfit. Hunters also trade in 1.696.
    for kind in [2, 3, 7] {
        let dressed = |victim: &mut EntityWorldMut| { victim.insert((Career::default(), main_bag(&[(8, outfit(kind))]))); };
        assert_eq!(killers.map(|killer| dies(killer, &dressed)), [price, 0, 0, 0], "outfit {kind}");
    }
    assert_eq!(dies(Some(monster), &|victim| { victim.insert((Career::default(), main_bag(&[]))); }), price);
    for kind in [ContestKind::Fortress, ContestKind::Arena, ContestKind::Flag] {
        assert_eq!(dies(Some(monster), &contest(kind)), 0, "{kind:?}");
    }
    // A guild war lasts for days. Only what an opponent does is spared.
    let war = contest(ContestKind::GuildWar);
    assert_eq!((dies(Some(monster), &war), dies(Some(opponent), &war), dies(None, &war)), (price, 0, 0));
    assert_eq!((dies(Some(gone), &war), dies(Some(gone), &plain)), (0, price));
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn resurrection_skills_name_the_part_that_comes_back() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    for (skill, percent) in [(152, 1), (19883, 36), (10076, 30)] {
        let skill = WorldData::skills().find_id(skill).unwrap();
        let cast = crate::game::revival::Cast::new(skill, 1, 100).unwrap();
        assert_eq!(cast.restore.experience, percent, "{}", skill.id);
    }
}
