//! The buff of the special resurrection, from the acceptance to its end.
use super::*;
use crate::agent::state::AgentStateQueue;
use crate::comp::{damage::DamageReceiver, player::StatPoints, GameEntity, Health, Mana};
use crate::event::EntityDeath;
use crate::game::status::{build_skill_buff, tests::dummy_skill, tick_status_and_buffs};
use crate::sync::SynchronizationCollector;
use crate::world::EntityLookup;
use silkroad_data::skilldata::SkillType;
use silkroad_game_base::{GlobalPosition, Heading, Stats};

#[test]
fn special_resurrection_asks_before_applying_the_linked_effect() {
    let mut skill = dummy_skill(SkillType::Action, vec![SkillParam::Heal {
        hp_abs: 152,
        hp_percentage: 0,
        mp_abs: 152,
        mp_percentage: 0,
    }]);
    let plain = Cast::new(&skill, 20, 100).unwrap();
    assert!(matches!(plain.invitation(10), PartyInvitation::Resurrection { inviter: 10 }));
    skill.params.push(SkillParam::Extension { tag: "rmut".into(), values: vec![10275] });
    let special = Cast::new(&skill, 20, 100).unwrap();
    assert!(matches!(special.invitation(10), PartyInvitation::SpecialResurrection { inviter: 10 }));

    let target = Entity::PLACEHOLDER;
    let mut offers = Offers::default();
    for answer in [0, 1] {
        offers.0.insert(target, (Duration::from_secs(30), special.restore));
        let result = offers.answer(target, Duration::ZERO, InvitationAnswer::Accept { answer });
        assert_eq!(result.and_then(|effect| effect.followup), (answer == 1).then_some(10275));
        assert!(!offers.has_prompt(target, Duration::ZERO));
    }
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_special_resurrection_prompts_match_the_cleric_ranks() {
    let mut special = Vec::new();
    for skill in crate::world::packed_test_skills().iter() {
        if !skill.params.iter().any(|p| matches!(p, SkillParam::Resurrect { .. })) {
            continue;
        }
        let Some(cast) = Cast::new(skill, 20, 100) else { continue };
        let mutation = matches!(cast.invitation(10), PartyInvitation::SpecialResurrection { inviter: 10 });
        assert_eq!(mutation, skill.id.starts_with("SKILL_EU_CLERIC_REBIRTHA_SPECIAL_"), "{}", skill.id);
        if mutation {
            special.push(skill.ref_id);
        }
    }
    special.sort_unstable();
    assert_eq!(special, [10263, 10264, 10265, 10266, 10267, 10273, 10274]);
}

fn risen_buff() -> ActiveSkillBuff {
    let tag = |tag: &str, values: &[u32]| SkillParam::Extension { tag: tag.into(), values: values.to_vec() };
    build_skill_buff(&dummy_skill(SkillType::Action, vec![
        SkillParam::Duration(120_000),
        SkillParam::IncreaseHP { absolute: 0, percent: 65 },
        SkillParam::AbsorbDamage { level: 12, percent: 65 },
        tag("chcr", &[40]),
        tag("cmcr", &[25]),
        tag("pmdg", &[120_000, 50, 50, 2]),
    ]), 5, 1_000, 500)
}

fn world(buff: ActiveSkillBuff) -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<EntityLookup>()
        .init_resource::<SynchronizationCollector>()
        .add_message::<EntityDeath>()
        .add_systems(Update, tick_status_and_buffs);
    let place = Position::new(GlobalPosition(cgmath::Vector3::new(1., 0., 1.)), Heading(0.));
    let mut status = ActiveStatusEffects::default();
    status.buffs.push(buff);
    let mut health = Health::new(1_650);
    health.current_health = 1_000;
    let player = app.world_mut().spawn((
        GameEntity { unique_id: 1, ref_id: 1907 }, place, health, Mana::with_max(400), status,
        DamageReceiver::default(), AgentStateQueue::default(),
    )).id();
    (app, player)
}

fn vitals(app: &App, player: Entity) -> (u32, u32) {
    (app.world().get::<Health>(player).unwrap().current_health, app.world().get::<Mana>(player).unwrap().current_mana)
}

#[test]
fn the_risen_are_hard_to_kill_and_weak_and_pay_at_the_end() {
    let buff = risen_buff();
    assert_eq!((buff.bonus_hp, buff.bonus_mp, buff.remaining_ms), (650, 0, 120_000));
    let (mut app, player) = world(buff);
    let status = app.world().get::<ActiveStatusEffects>(player).unwrap();
    assert_eq!((status.after_absorption(1_000, false), status.after_absorption(1_000, true)), (350, 350));
    let mods = status.aggregate_modifiers();
    assert_eq!((mods.phy_atk_pct, mods.mag_atk_pct), (-50., -50.));
    let mut pass = |app: &mut App, ms| {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        app.update();
    };
    pass(&mut app, 119_999);
    assert_eq!(vitals(&app, player), (1_000, 400));
    pass(&mut app, 1);
    assert_eq!(vitals(&app, player), (600, 300));
    assert!(app.world().get::<ActiveStatusEffects>(player).unwrap().buffs.is_empty());
    pass(&mut app, 60_000);
    assert_eq!(vitals(&app, player), (600, 300), "it is paid once");
}

#[test]
fn the_price_never_kills() {
    let mut buff = risen_buff();
    buff.mods.end_loss_pct = (100, 100);
    let mut health = Health::new(10);
    let mut mana = Mana::with_max(10);
    buff.pay_end(&mut health, Some(&mut mana));
    assert_eq!((health.current_health, mana.current_mana), (1, 0));
    buff.pay_end(&mut health, None);
    assert_eq!(health.current_health, 1);
}

#[test]
fn signing_out_keeps_the_buff_and_its_time_runs_on() {
    let ids = ActionIdCounter::default();
    let seconds = Duration::from_secs;
    let mut plain = risen_buff();
    (plain.skill_id, plain.group_id, plain.mods.end_loss_pct) = (1, 1, (0, 0));
    let mut status = ActiveStatusEffects::default();
    status.buffs.extend([plain, risen_buff()]);
    let mut kept = Kept::default();
    kept.store(7, &status, seconds(100));
    let back = |kept: &mut Kept, character, now| {
        let mut status = ActiveStatusEffects::default();
        kept.restore(character, &mut status, seconds(now), &ids);
        status.buffs.iter().map(|buff| (buff.skill_id, buff.remaining_ms, buff.bonus_hp)).collect::<Vec<_>>()
    };
    assert_eq!(back(&mut kept, 8, 101), [], "somebody else");
    assert_eq!(back(&mut kept, 7, 130), [(9001, 90_000, 650)]);
    assert_eq!(back(&mut kept, 7, 130), [], "only once");
    // It ran out while the character was away. The price is still due.
    kept.store(7, &status, seconds(100));
    assert_eq!(back(&mut kept, 7, 900), [(9001, 1_000, 650)]);
    kept.store(7, &ActiveStatusEffects::default(), seconds(100));
    assert!(kept.0.is_empty());
}

/// Every rank, with the numbers of the data.
#[test]
#[ignore = "requires local Media.pk2"]
fn packed_buffs_of_the_special_resurrection() {
    let points = StatPoints::new(Stats::new(100, 100), 0);
    let mut seen = Vec::new();
    for skill in crate::world::packed_test_skills().iter().filter(|skill| is_followup(&skill.id)) {
        let (hp, _) = crate::game::combat_stats::vital_limits(100, &points, Default::default(), None);
        let buff = build_skill_buff(skill, 1, hp, 500);
        let mods = buff.mods;
        assert_eq!((buff.remaining_ms, mods.phy_atk_pct, mods.mag_atk_pct), (120_000, -50., -50.), "{}", skill.id);
        assert_eq!(mods.absorb_physical_pct, mods.absorb_magical_pct);
        assert_eq!(mods.end_loss_pct.0, mods.end_loss_pct.1);
        let mut status = ActiveStatusEffects::default();
        status.buffs.push(buff);
        let more = crate::game::combat_stats::vital_limits(100, &points, Default::default(), Some(&status)).0 - hp;
        seen.push((skill.ref_id, (u64::from(more) * 100).div_ceil(u64::from(hp)) as u32, mods.absorb_physical_pct as u32, mods.end_loss_pct.0));
    }
    seen.sort_unstable();
    assert_eq!(seen, [
        (10268, 45, 45, 20), (10269, 50, 50, 25), (10270, 55, 55, 30), (10271, 60, 60, 35), (10272, 65, 65, 40),
        (10275, 70, 70, 45), (10276, 75, 75, 50),
    ]);
}
