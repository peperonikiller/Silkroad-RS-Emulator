use super::*;
use crate::comp::{EntityReference, GameEntity};
use crate::game::contest::Side;
use crate::game::companions::tests::main_bag;
use crate::game::jobs::{tests::outfit, Career};

#[test]
fn the_price_is_a_part_of_the_level_and_never_the_level() {
    assert_eq!(price(20, 50_000, 100_000, 2), 2_000);
    assert_eq!(price(20, 1_999, 100_000, 2), 1_999);
    assert_eq!(price(20, 0, 100_000, 2), 0);
    assert_eq!((price(4, 50, 100, 2), price(5, 50, 100, 2)), (0, 2));
    assert_eq!((price(20, 50_000, 100_000, 0), price(20, 50_000, 100_000, 255)), (0, 50_000));
    assert_eq!((LostExperience(2_000).part(30), LostExperience(2_000).part(0)), (600, 0));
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
        assert_eq!(app.world().get::<LostExperience>(victim).map(|last| last.0).unwrap_or(0), lost);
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
