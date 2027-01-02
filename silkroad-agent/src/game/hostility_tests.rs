use super::*;
use crate::comp::player::StatPoints;
use crate::event::{DamageHitInstance, EntityDeath, SkillDefinition};
use crate::game::{
    combat_stats::vital_limits,
    damage::{attack_player, handle_damage},
    status::{build_skill_buff, tests::dummy_skill},
};
use silkroad_data::skilldata::SkillType;
use silkroad_definitions::rarity::EntityRarity;
use silkroad_game_base::{BadStatusType, GlobalPosition, Heading, Stats};

fn ext(tag: &str, values: &[u32]) -> SkillParam {
    SkillParam::Extension { tag: tag.into(), values: values.to_vec() }
}


fn area(area_type: u8, area_size: u16, limit: u8, whom: u32) -> SkillParam {
    SkillParam::AOE { origin: 1, area_type, area_size, unknown_type: limit, val1: 0, val2: whom as _ }
}

fn skill(params: Vec<SkillParam>) -> &'static RefSkillData {
    Box::leak(Box::new(dummy_skill(SkillType::Action, params)))
}

fn taunt(points: u32, percent: u16) -> SkillParam {
    SkillParam::IncreaseTaunt { taunt_value: points, aggro_percent: percent }
}

struct Ground(App);

impl Ground {
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EntityLookup>()
            .init_resource::<SynchronizationCollector>()
            .init_resource::<ActionIdCounter>()
            .init_resource::<crate::game::pulses::Pulses>()
            .insert_resource(Navmesh::flat_for_test(Self::at(0.).position().region()))
            .add_message::<DamageReceiveEvent>()
            .add_message::<EntityDeath>()
            .add_message::<Strike>()
            .add_systems(Update, (strike, handle_damage, attack_player).chain());
        Self(app)
    }

    fn at(x: f32) -> Position {
        Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
    }

    fn spawn(&mut self, uid: u32, x: f32) -> EntityReference {
        let id = GameEntity { unique_id: uid, ref_id: uid };
        let entity = self.0.world_mut().spawn((
            id, Self::at(x), Health::new(1_000), AgentStateQueue::default(), DamageReceiver::default(),
            ActiveStatusEffects::default(), GoalTracker::default(),
        )).id();
        self.0.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        EntityReference(entity, id)
    }

    fn player(&mut self, uid: u32, x: f32) -> EntityReference {
        let reference = self.spawn(uid, x);
        self.0.world_mut().entity_mut(reference.0).insert(Player::for_test("player"));
        reference
    }

    fn mob(&mut self, uid: u32, x: f32) -> EntityReference {
        let reference = self.spawn(uid, x);
        let mut stroll = RandomStroll::new(Self::at(x).location(), 500., 1..2);
        stroll.leash = 500.;
        let monster = Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) };
        self.0.world_mut().entity_mut(reference.0).insert((monster, stroll));
        reference
    }

    fn hit(&mut self, source: EntityReference, target: EntityReference, amount: u32, skill: &'static RefSkillData) {
        self.0.world_mut().write_message(DamageReceiveEvent {
            primary: target, source, target, threat_pct: 100,
            attack: SkillDefinition { origin: DamageOrigin::Direct, skill, instance: source.1.unique_id, prepared: false },
            hits: vec![DamageHitInstance {
                amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
            }],
        });
        self.0.update();
    }

    fn cast(&mut self, caster: EntityReference, center: EntityReference, skill: &'static RefSkillData) {
        self.0.world_mut().write_message(Strike { caster, center: center.0, skill, instance: 77 });
        self.0.update();
    }

    fn chases(&self, mob: EntityReference) -> Option<Entity> {
        self.0.world().get::<GoalTracker>(mob.0).unwrap().attack_target()
    }

    fn status(&mut self, who: EntityReference) -> Mut<'_, ActiveStatusEffects> {
        self.0.world_mut().get_mut::<ActiveStatusEffects>(who.0).unwrap()
    }
}

#[test]
fn a_shout_draws_the_nearest_monsters_and_leaves_players_alone() {
    let mut field = Ground::new();
    let [warrior, mage] = [(1, 0.), (2, 10.)].map(|(uid, x)| field.player(uid, x));
    let mobs = [(11, 20.), (12, 40.), (13, 60.), (14, 260.)].map(|(uid, x)| field.mob(uid, x));
    for mob in mobs {
        field.hit(mage, mob, 100, skill(vec![]));
        assert_eq!(field.chases(mob), Some(mage.0));
    }
    let shout = skill(vec![area(1, 200, 2, 16), taunt(500, 0)]);
    assert!(strikes_around(shout) && !spreads(shout));
    field.cast(warrior, warrior, shout);
    // Two at most, the nearest first. The last one is out of reach in any case.
    assert_eq!(mobs.map(|mob| field.chases(mob)), [Some(warrior.0), Some(warrior.0), Some(mage.0), Some(mage.0)]);
    assert!(field.status(mage).buffs.is_empty() && field.status(warrior).buffs.is_empty());
    // A shout is no damage, so it earns no share of the kill.
    let receiver = field.0.world().get::<DamageReceiver>(mobs[0].0).unwrap();
    assert_eq!((receiver.total_damage_of(1), receiver.total_damage_of(2)), (0, 100));
}

#[test]
fn taunts_count_points_weapon_and_stance() {
    let mut field = Ground::new();
    let [warrior, mage] = [(1, 0.), (2, 10.)].map(|(uid, x)| field.player(uid, x));
    let mob = field.mob(11, 20.);
    field.hit(mage, mob, 300, skill(vec![]));
    field.hit(warrior, mob, 10, skill(vec![taunt(300, 0)]));
    assert_eq!(field.chases(mob), Some(warrior.0), "310 threat beats 300 immediately");
    // 2000% of a weapon with 5 attack is another 100 points.
    field.status(warrior).weapon_attack = [5.0, 0.0];
    field.hit(warrior, mob, 1, skill(vec![ext("pwtt", &[2000])]));
    assert_eq!(field.chases(mob), Some(warrior.0));

    let stance = build_skill_buff(skill(vec![SkillParam::Duration(900_000), taunt(0, 300)]), 5, 100, 100);
    field.status(warrior).buffs.push(stance);
    let event = |origin, hits: usize| DamageReceiveEvent {
        primary: mob, source: warrior, target: mob, threat_pct: 250,
        attack: SkillDefinition { origin, skill: skill(vec![taunt(137, 150)]), instance: 1, prepared: false },
        hits: vec![DamageHitInstance { amount: 1, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false }; hits],
    };
    let status = field.status(warrior).clone();
    assert_eq!(Temper::of(&event(DamageOrigin::Direct, 1), &status), Temper { threat_pct: 1_000, taunt: 137, calm: 0 });
    assert_eq!(Temper::of(&event(DamageOrigin::Effect, 1), &status).taunt, 0, "a later tick does not taunt again");
    assert_eq!(Temper::of(&event(DamageOrigin::Effect, 0), &status).taunt, 137);
}

#[test]
fn calmed_monsters_change_their_target_or_let_go() {
    let mut field = Ground::new();
    let [bard, mage, archer] = [(1, 0.), (2, 10.), (3, 15.)].map(|(uid, x)| field.player(uid, x));
    let mob = field.mob(11, 20.);
    field.hit(archer, mob, 100, skill(vec![]));
    field.hit(mage, mob, 200, skill(vec![]));
    assert_eq!(field.chases(mob), Some(mage.0));
    let wave = |points| skill(vec![area(1, 100, 4, 16), ext("dtnt", &[points, 0])]);
    field.cast(bard, bard, wave(20));
    assert_eq!(field.chases(mob), Some(mage.0));
    field.cast(bard, bard, wave(150));
    assert_eq!(field.chases(mob), Some(archer.0));
    field.cast(bard, bard, wave(1_000));
    // 30 points towards the mage are left, then nobody.
    assert_eq!(field.chases(mob), Some(mage.0));
    field.cast(bard, bard, wave(1_000));
    assert_eq!(field.chases(mob), None, "the bard must not become the target");
    let receiver = field.0.world().get::<DamageReceiver>(mob.0).unwrap();
    assert_eq!(receiver.total_damage(), 300);
    // An attack that calms still earns its share of the kill.
    let other = field.mob(12, 20.);
    field.hit(mage, other, 40, skill(vec![ext("dtnt", &[10, 0])]));
    assert_eq!(field.0.world().get::<DamageReceiver>(other.0).unwrap().total_damage_of(2), 40);
    // A calm monster stays calm.
    field.cast(bard, bard, wave(1_000));
    assert_eq!(field.chases(mob), None);
}

#[test]
fn states_reach_everybody_the_area_allows() {
    let mut field = Ground::new();
    let caster = field.player(1, 0.);
    let friend = field.player(2, 10.);
    let [chosen, near, far] = [(11, 50.), (12, 70.), (13, 200.)].map(|(uid, x)| field.mob(uid, x));
    let fear = |shape, whom| skill(vec![
        area(shape, 60, 5, whom),
        SkillParam::Frostbite { unknown: 100, chance: 100 },
    ]);
    let bitten = |field: &mut Ground, who| field.status(who).bad_status.has(BadStatusType::Frostbite);
    field.cast(caster, chosen, fear(2, PLAYERS.into()));
    assert!(!bitten(&mut field, near), "players only");
    field.cast(caster, chosen, fear(2, 24));
    assert!(bitten(&mut field, near));
    // The chosen one got the effect from the cast itself.
    assert!(!bitten(&mut field, chosen) && !bitten(&mut field, far) && !bitten(&mut field, friend));
    field.cast(caster, caster, fear(1, 24));
    assert!(bitten(&mut field, chosen) && !bitten(&mut field, friend) && !bitten(&mut field, caster));
    assert_eq!(field.chases(chosen), Some(caster.0));
}

#[test]
fn stances_cost_what_the_client_prints() {
    let of = |params| {
        let mut status = ActiveStatusEffects::default();
        status.buffs.push(build_skill_buff(skill(params), 5, 1_000, 1_000));
        status
    };
    let points = StatPoints::new(Stats::new_preallocated(100, 100), 0);
    let limits = |status: &ActiveStatusEffects| vital_limits(50, &points, Default::default(), Some(status));
    let (hp, mp) = limits(&ActiveStatusEffects::default());
    let life_control = of(vec![ext("pmhp", &[900_000, 0, 50, 2])]);
    assert_eq!(limits(&life_control), ((f64::from(hp) / 2.0).round() as u32, mp));
    let dagger = of(vec![ext("pmdp", &[900_000, 70, 40, 2])]).aggregate_modifiers();
    assert_eq!((dagger.phy_def_pct, dagger.mag_def_pct), (-70.0, -40.0));
    let vital = of(vec![taunt(0, 300), ext("pmdg", &[900_000, 35, 35, 2])]).aggregate_modifiers();
    assert_eq!((vital.phy_atk_pct, vital.mag_atk_pct, vital.threat_pct), (-35.0, -35.0, 300.0));
    assert_eq!(of(vec![ext("dcri", &[50])]).aggregate_modifiers().critical_evasion, 50.0);
    assert_eq!(of(vec![ext("pola", &[1, 80])]).aggregate_modifiers().quiet_level, 80);
}

#[test]
fn the_weapon_strengthens_heals() {
    let mut healer = ActiveStatusEffects::default();
    let heal = skill(vec![SkillParam::MWHH(150)]);
    assert_eq!(weapon_heal(heal, &healer), (0, 0));
    healer.weapon_attack = [900.0, 400.0];
    assert_eq!(weapon_heal(heal, &healer), (600, 0));
    assert_eq!(weapon_heal(skill(vec![ext("mwmh", &[90])]), &healer), (0, 360));
    assert_eq!(weapon_heal(skill(vec![]), &healer), (0, 0));
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_skills_around_the_caster_and_weapon_heals() {
    let family = |id: &str| id.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_').trim_end_matches("_A").to_owned();
    let mut around = std::collections::BTreeSet::new();
    let (mut heals, mut quiet) = (0, 0);
    let mut healer = ActiveStatusEffects::default();
    healer.weapon_attack = [100.0; 2];
    for skill in crate::world::packed_test_skills().iter().filter(|skill| {
        skill.mastery.is_some() && (skill.id.starts_with("SKILL_EU_") || skill.id.starts_with("SKILL_CH_"))
            && !matches!(skill.type_, SkillType::Passive)
    }) {
        if strikes_around(skill) {
            around.insert(family(&skill.id));
        }
        heals += usize::from(weapon_heal(skill, &healer) != (0, 0));
        quiet += usize::from(build_skill_buff(skill, 1, 1, 1).mods.quiet_level > 0);
    }
    assert_eq!(around.into_iter().collect::<Vec<_>>(), [
        "SKILL_CH_COLD_BINGPAN_B", "SKILL_CH_COLD_BINGPAN_D",
        "SKILL_EU_ROG_POISONA_ROUND", "SKILL_EU_ROG_POISONA_ROUND_B", "SKILL_EU_ROG_POISONA_ROUND_C",
        "SKILL_EU_WARLOCK_CONFUSIONA_AGGROLOW", "SKILL_EU_WARLOCK_CONFUSIONA_AGGROLOW_B",
        "SKILL_EU_WARRIOR_FRENZYA_TOUNT_AREA", "SKILL_EU_WARRIOR_FRENZYA_TOUNT_AREA_B",
        "SKILL_EU_WIZARD_PSYCHICA_UNTOUCH_B",
    ]);
    assert!(heals > 150 && quiet > 40, "{heals} {quiet}");
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_traps_and_mana_dry_carry_their_state() {
    let (mut traps, mut dry) = ([0, 0], 0);
    let reference = EntityReference(Entity::PLACEHOLDER, GameEntity { unique_id: 1, ref_id: 1 });
    for skill in crate::world::packed_test_skills().iter().filter(|skill| skill.mastery.is_some()) {
        if skill.id.contains("_BLOODA_EXPLOSION_") {
            let mut status = ActiveStatusEffects::default();
            for _ in 0..200 {
                Trap::plant(skill, reference, 0, &mut status);
            }
            let trap = status.trap.unwrap_or_else(|| panic!("{} plants nothing", skill.id));
            assert!((2_000..100_000).contains(&trap.damage) && TRAP_FUSES_MS.contains(&trap.left_ms), "{} {trap:?}", skill.id);
            assert_eq!(spreads(skill), skill.id.contains("_EXPLOSION_B_"), "{}", skill.id);
            traps[usize::from(spreads(skill))] += 1;
        }
        if skill.id.contains("_COLDA_MANADRY_") {
            let states = crate::game::status::extract_skill_debuffs(skill);
            assert!(states.iter().any(|state| state.0 == BadStatusType::Combustion && (80..=90).contains(&state.1) && state.3 == 30_000), "{}", skill.id);
            dry += 1;
        }
    }
    assert_eq!((traps, dry), ([10, 6], 20));
}

fn wait(field: &mut Ground, seconds: u64) {
    for _ in 0..seconds {
        field.0.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_secs(1));
        field.0.update();
    }
    field.0.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::ZERO);
}

fn health(field: &Ground, who: EntityReference) -> u32 {
    field.0.world().get::<Health>(who.0).unwrap().current_health
}

#[test]
fn a_blood_trap_explodes_on_its_bearer_after_a_while() {
    let mut field = Ground::new();
    field.0.add_systems(Update, explode.before(handle_damage));
    let warlock = field.player(1, 0.);
    let [bearer, cured, near] = [(11, 50.), (12, 55.), (13, 60.)].map(|(uid, x)| field.mob(uid, x));
    let trap = skill(vec![ext("tb", &[84_545_280, 100, 9, 300])]);
    for mob in [bearer, cured] {
        Trap::plant(trap, warlock, 50, &mut field.status(mob));
        assert!(field.status(mob).bad_status.has(BadStatusType::TimeBomb));
    }
    wait(&mut field, 4);
    assert_eq!([bearer, cured].map(|mob| health(&field, mob)), [1_000, 1_000], "the shortest fuse is five seconds");
    field.status(cured).bad_status.cure(BadStatusType::TimeBomb);
    wait(&mut field, 12);
    assert_eq!([bearer, cured, near].map(|mob| health(&field, mob)), [650, 1_000, 1_000]);
    assert!(field.status(bearer).trap.is_none() && field.status(bearer).bad_status.is_empty());
    assert!(field.status(cured).trap.is_none());
    assert_eq!(field.chases(bearer), Some(warlock.0), "the damage belongs to the warlock");
}

/// Every B0BC since the last call, as text.
fn numbers(field: &mut Ground) -> Vec<String> {
    let updates = field.0.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
    updates.iter().map(|update| format!("{update:?}")).filter(|update| update.contains("LooseDamage")).collect()
}

#[test]
fn damage_without_a_swing_shows_its_number() {
    let mut field = Ground::new();
    field.0.add_systems(Update, explode.before(handle_damage));
    let warlock = field.player(1, 0.);
    let mob = field.mob(11, 50.);
    let mut strike = |field: &mut Ground, origin, amounts: &[u32]| {
        let plain = skill(vec![]);
        field.0.world_mut().write_message(DamageReceiveEvent {
            primary: mob, source: warlock, target: mob, threat_pct: 100,
            attack: SkillDefinition { origin, skill: plain, instance: 5, prepared: false },
            hits: amounts.iter().map(|&amount| DamageHitInstance {
                amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false,
            }).collect(),
        });
        field.0.update();
        numbers(field)
    };
    let shown = strike(&mut field, DamageOrigin::Effect, &[40]);
    assert_eq!(shown.len(), 1);
    // The bearer and everybody who sees them.
    let number = "Number { unused: 0, flags: 0, target: 11, hits: [LooseHit { low: 40, high: 0 }] }";
    assert_eq!(shown[0].matches(number).count(), 2, "{}", shown[0]);
    assert!(strike(&mut field, DamageOrigin::Effect, &[]).is_empty(), "a debuff has no number");
    assert!(strike(&mut field, DamageOrigin::Effect, &[0]).is_empty());
    assert!(strike(&mut field, DamageOrigin::Direct, &[40]).is_empty(), "a swing shows its own");

    Trap::plant(skill(vec![ext("tb", &[84_545_280, 100, 9, 300])]), warlock, 0, &mut field.status(mob));
    let mut shown = vec![];
    for _ in 0..16 {
        wait(&mut field, 1);
        shown.extend(numbers(&mut field));
    }
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].matches("BloodyTrap { flags: 0, target: 11, amount: 300 }").count(), 2, "{}", shown[0]);
}

#[test]
fn a_blood_trap_does_nothing_without_its_warlock_or_a_fight() {
    let mut field = Ground::new();
    field.0.add_systems(Update, explode.before(handle_damage));
    let [warlock, peaceful] = [(1, 0.), (2, 10.)].map(|(uid, x)| field.player(uid, x));
    let mob = field.mob(11, 50.);
    let trap = skill(vec![ext("tb", &[84_545_280, 100, 9, 300])]);
    for bearer in [peaceful, mob] {
        Trap::plant(trap, warlock, 0, &mut field.status(bearer));
    }
    // Neither turned on free PvP.
    wait(&mut field, 1);
    let trapped = field.status(peaceful).trap.is_some();
    assert!(trapped);
    field.0.world_mut().despawn(warlock.0);
    wait(&mut field, 16);
    assert_eq!([peaceful, mob].map(|who| health(&field, who)), [1_000, 1_000]);
    let missing = skill(vec![ext("tb", &[84_545_280, 0, 9, 300])]);
    Trap::plant(missing, mob, 0, &mut field.status(mob));
    assert!(field.status(mob).trap.is_none(), "the chance decides");
}

#[test]
fn a_mask_of_horror_stuns_only_attackers_who_are_close() {
    use crate::{comp::status::Origin, game::links::{Effect, Link}};
    let mut field = Ground::new();
    let [warlock, friend] = [(1, 0.), (2, 10.)].map(|(uid, x)| field.player(uid, x));
    let [close, archer] = [(11, 50.), (12, 400.)].map(|(uid, x)| field.mob(uid, x));
    let mask = skill(vec![SkillParam::Duration(120_000)]);
    let mut buff = build_skill_buff(mask, 7, 1_000, 0);
    let effect = Effect::Horror { reach: 150, chance: 100, level: 3, duration_ms: 5_000 };
    buff.origin = Origin {
        caster: 1,
        skill: Some(mask),
        link: Some(Link { partner: warlock.0, token: 8, caster: false, effect, range: 1_500. }),
        ..Default::default()
    };
    field.status(friend).buffs.push(buff);
    for mob in [close, archer] {
        field.hit(mob, friend, 10, skill(vec![]));
    }
    let stunned = |field: &mut Ground, who| field.status(who).bad_status.has(BadStatusType::Stun);
    assert!(stunned(&mut field, close) && !stunned(&mut field, archer) && !stunned(&mut field, friend));
    // The caster wears the other end and has no protection.
    let other = field.mob(13, 40.);
    field.hit(other, warlock, 10, skill(vec![]));
    assert!(!stunned(&mut field, other));
}

#[test]
fn a_scorned_player_turns_to_the_rogue() {
    use crate::{agent::goal::AgentGoal, config::GameConfig, game::free_pvp::FreePvp};
    let mut field = Ground::new();
    let mut config = GameConfig::default();
    config.systems.free_pvp = true;
    field.0.insert_resource(config).add_systems(Update, scorned);
    let [rogue, victim, friend] = [(1, 0.), (2, 50.), (3, 60.)].map(|(uid, x)| field.player(uid, x));
    for (team, who) in [(1, rogue), (2, victim), (1, friend)] {
        field.0.world_mut().entity_mut(who.0).insert(FreePvp::in_team(team));
    }
    let scorn = skill(vec![
        SkillParam::Duration(9_000), ext("hitm", &[]),
        SkillParam::Linked { level: 16, distance: std::num::NonZeroU32::new(200), max_links: 1, damage_share: true },
    ]);
    assert!(crate::game::status::is_timed_curse(scorn));
    let aim = |field: &mut Ground, at: EntityReference| {
        field.0.world_mut().get_mut::<GoalTracker>(victim.0).unwrap().switch_goal(AgentGoal::attacking(at.0));
        field.0.update();
        field.chases(victim)
    };
    assert_eq!(aim(&mut field, friend), Some(friend.0));
    field.status(victim).add_curse(build_skill_buff(scorn, 9, 1_000, 0), 1);
    assert_eq!(aim(&mut field, friend), Some(rogue.0));
    // Too far apart: the scorn is over and stays over.
    *field.0.world_mut().get_mut::<Position>(rogue.0).unwrap() = Ground::at(400.);
    assert_eq!(aim(&mut field, friend), Some(friend.0));
    assert!(field.status(victim).scorn().is_none() && field.status(victim).buffs.is_empty());
}

#[test]
fn a_charge_carries_the_warrior_to_the_target() {
    let mut field = Ground::new();
    let warrior = field.player(1, 0.);
    let mob = field.mob(11, 200.);
    let charge = skill(vec![ext("tel3", &[500, 250])]);
    let x = |field: &Ground| field.0.world().get::<Position>(warrior.0).unwrap().position().0.x - 10_000.;
    field.hit(warrior, mob, 10, skill(vec![]));
    assert_eq!(x(&field), 0.);
    field.hit(warrior, mob, 10, charge);
    assert!((x(&field) - 180.).abs() < 0.5, "{}", x(&field));
    assert!(field.0.world().get::<Position>(warrior.0).unwrap().dashed());
    // Already there: a plain blow.
    field.hit(warrior, mob, 10, charge);
    assert!((x(&field) - 180.).abs() < 0.5);
    assert_eq!(health(&field, mob), 970);
}

#[test]
fn a_tempted_monster_attacks_its_neighbours_for_a_while() {
    let mut field = Ground::new();
    field.0.add_systems(Update, tempted.after(attack_player));
    let bard = field.player(1, 0.);
    let [charmed, near, far] = [(11, 50.), (12, 80.), (13, 200.)].map(|(uid, x)| field.mob(uid, x));
    field.hit(bard, charmed, 10, skill(vec![]));
    assert_eq!(field.chases(charmed), Some(bard.0));
    field.status(charmed).bad_status.apply(BadStatusType::Confusion, 10_000, 0, 3, 1);
    field.0.update();
    assert_eq!(field.chases(charmed), Some(near.0));
    // Neither a blow of the bard nor the blow on the neighbour changes anything.
    field.hit(bard, charmed, 10, skill(vec![]));
    field.hit(charmed, near, 25, skill(vec![]));
    assert_eq!((field.chases(charmed), field.chases(near), health(&field, near)), (Some(near.0), None, 975));
    field.0.world_mut().entity_mut(near.0).insert(Dead);
    field.0.update();
    assert_eq!(field.chases(charmed), Some(far.0));
    field.status(charmed).bad_status.cure(BadStatusType::Confusion);
    field.0.update();
    assert_eq!(field.chases(charmed), Some(bard.0), "it remembers who hit it");
}

#[test]
fn stronger_monsters_are_not_tempted() {
    let mut field = Ground::new();
    field.0.add_systems(Update, tempted);
    let [champion, near] = [(11, 50.), (12, 80.)].map(|(uid, x)| field.mob(uid, x));
    field.0.world_mut().get_mut::<Monster>(champion.0).unwrap().rarity = EntityRarity::new(false, EntityRarityType::Champion);
    for mob in [champion, near] {
        field.status(mob).bad_status.apply(BadStatusType::Confusion, 10_000, 0, 3, 1);
    }
    field.0.update();
    assert_eq!((field.chases(champion), field.chases(near)), (None, Some(champion.0)));
    assert!(field.status(champion).bad_status.is_empty());
}

#[test]
fn owner_and_pet_compete_for_threat_but_pool_actual_damage() {
    let mut field = Ground::new();
    let owner = field.player(1, 0.);
    let other = field.player(2, 10.);
    let pet = field.spawn(3, 0.);
    field.0.world_mut().entity_mut(pet.0).insert(crate::game::companions::CombatPet(owner.0));
    let mob = field.mob(11, 20.);
    let bite = |field: &mut Ground, amount| {
        field.0.world_mut().write_message(DamageReceiveEvent {
            primary: mob, source: owner, target: mob, threat_pct: 100,
            attack: SkillDefinition { origin: DamageOrigin::Companion(3), skill: skill(vec![]), instance: 4, prepared: false },
            hits: vec![DamageHitInstance { amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false }],
        });
        field.0.update();
    };
    field.hit(owner, mob, 100, skill(vec![]));
    bite(&mut field, 5);
    assert_eq!(field.chases(mob), Some(owner.0));
    bite(&mut field, 95);
    assert_eq!(field.chases(mob), Some(owner.0));
    bite(&mut field, 1);
    assert_eq!(field.chases(mob), Some(pet.0));
    field.hit(owner, mob, 2, skill(vec![]));
    assert_eq!(field.chases(mob), Some(owner.0));
    field.hit(other, mob, 103, skill(vec![]));
    assert_eq!(field.chases(mob), Some(other.0));
    let ledger = field.0.world().get::<DamageReceiver>(mob.0).unwrap();
    assert_eq!((ledger.total_damage_of(1), ledger.total_damage_of(3)), (203, 0));
}

#[test]
fn pooled_party_beats_the_solo_finisher_and_credits_the_strongest_member() {
    let mut field = Ground::new();
    let a = field.player(1, 0.);
    let b = field.player(2, 10.);
    let c = field.player(3, 10.);
    let mob = field.mob(11, 20.);
    field.0.insert_resource(crate::game::party::Parties::for_test(&[a.0, b.0], 0));
    field.hit(a, mob, 200, skill(vec![]));
    field.hit(b, mob, 350, skill(vec![]));
    field.hit(c, mob, 10_000, skill(vec![]));
    let mut deaths = field.0.world_mut().resource_mut::<Messages<EntityDeath>>();
    let death = deaths.drain().next().unwrap();
    assert!(death.killer == Some(b));
}

#[test]
fn a_champion_reacts_to_the_first_hit_mid_walk() {
    use crate::agent::{
        component::AgentGoalReachedEvent,
        state::{Idle, MovementTarget, Moving, StateTransitionEvent, run_transitions},
    };
    for (returning, distance, crowded, reacts) in [
        (false, 10., false, true),
        (true, 10., false, true),
        (true, 500., false, true),
        (true, 501., false, false),
        (true, 10., true, false),
    ] {
        let mut field = Ground::new();
        field.0.add_message::<StateTransitionEvent>()
            .add_message::<AgentGoalReachedEvent>()
            .add_systems(Update, run_transitions.after(attack_player));
        let player = field.player(1, distance);
        if crowded {
            for uid in 20..26 {
                let other = field.mob(uid, 0.);
                field.0.world_mut().get_mut::<GoalTracker>(other.0).unwrap()
                    .switch_goal(AgentGoal::attacking(player.0));
            }
        }
        let mob = field.mob(11, 0.);
        let mut actor = field.0.world_mut().entity_mut(mob.0);
        actor.get_mut::<Monster>().unwrap().rarity = EntityRarity::new(false, EntityRarityType::Champion);
        let mut stroll = actor.get_mut::<RandomStroll>().unwrap();
        stroll.returning = returning;
        stroll.home = Ground::at(-100.).location();
        let end = Ground::at(-100.).position();
        actor.get_mut::<GoalTracker>().unwrap().switch_goal(AgentGoal::moving_to(end));
        actor.insert(Moving::new(MovementTarget::Location(end)));

        let mut targets = Vec::new();
        for _ in 0..3 {
            field.hit(player, mob, 10, skill(vec![]));
            targets.push(field.chases(mob));
        }
        let actor = field.0.world().entity(mob.0);
        assert_eq!(health(&field, mob), 970);
        assert_eq!(targets, [reacts.then_some(player.0); 3], "returning={returning}, distance={distance}, crowded={crowded}");
        assert_eq!(actor.contains::<Moving>(), !reacts);
        assert_eq!(actor.contains::<Idle>(), reacts);
        assert_eq!(actor.get::<RandomStroll>().unwrap().returning, returning && !reacts);
    }
}

#[test]
fn returning_monsters_ignore_damage_ticks_and_blocked_hits_but_respond_to_a_pet() {
    let mut field = Ground::new();
    let owner = field.player(1, 10.);
    let pet = field.spawn(2, 20.);
    field.0.world_mut().entity_mut(pet.0).insert(crate::game::companions::CombatPet(owner.0));
    let mob = field.mob(11, 0.);
    field.0.world_mut().get_mut::<RandomStroll>(mob.0).unwrap().returning = true;

    let mut hit = |origin, blocked| {
        field.0.world_mut().write_message(DamageReceiveEvent {
            primary: mob, source: owner, target: mob, threat_pct: 100,
            attack: SkillDefinition { origin, skill: skill(vec![]), instance: 1, prepared: false },
            hits: vec![DamageHitInstance {
                amount: 10, is_crit: false, is_blocked: blocked, is_knockdown: false, is_knockback: false,
            }],
        });
        field.0.update();
        (health(&field, mob), field.chases(mob))
    };
    assert_eq!(hit(DamageOrigin::Periodic, false), (990, None));
    assert_eq!(hit(DamageOrigin::Direct, true), (990, None));
    assert_eq!(hit(DamageOrigin::Companion(2), false), (980, Some(pet.0)));
    let actor = field.0.world().entity(mob.0);
    assert!(!actor.get::<RandomStroll>().unwrap().returning);
    assert_eq!(actor.get::<DamageReceiver>().unwrap().total_damage_of(1), 20);
}

#[test]
fn fresh_monsters_wait_five_seconds_for_sight_but_fight_back_immediately() {
    use crate::agent::component::MovementState;
    use std::time::Duration;
    let mut field = Ground::new();
    field.0.init_resource::<crate::config::GameConfig>()
        .add_systems(PreUpdate, crate::game::movement::movement_monster);
    let player = field.player(1, 10.);
    let spawn = |field: &mut Ground, uid| {
        let mob = field.mob(uid, 0.);
        let mut actor = field.0.world_mut().entity_mut(mob.0);
        actor.insert(MovementState::default_monster());
        actor.get_mut::<RandomStroll>().unwrap().sight = 70.;
        mob
    };
    let tick = |field: &mut Ground, ms| {
        field.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        field.0.update();
    };
    let first = spawn(&mut field, 11);
    tick(&mut field, 4750);
    assert_eq!(field.chases(first), None);
    let second = spawn(&mut field, 12);
    tick(&mut field, 250);
    assert_eq!(field.chases(first), Some(player.0));
    assert_eq!(field.chases(second), None);
    field.hit(player, second, 10, skill(vec![]));
    assert_eq!(field.chases(second), Some(player.0));
}

#[test]
fn proximity_handoff_and_unique_reset_follow_living_bodies() {
    use crate::agent::{component::MovementState, state::Idle};
    use crate::comp::visibility::Invisible;
    use std::time::Duration;
    let mut field = Ground::new();
    field.0.init_resource::<crate::config::GameConfig>()
        .add_systems(PreUpdate, crate::game::movement::movement_monster);
    let owner = field.player(1, 100.);
    let pet = field.spawn(3, 10.);
    field.0.world_mut().entity_mut(pet.0).insert(crate::game::companions::CombatPet(owner.0));
    let mob = field.mob(11, 0.);
    let mut actor = field.0.world_mut().entity_mut(mob.0);
    actor.insert((Idle, MovementState::default_monster()));
    actor.get_mut::<RandomStroll>().unwrap().sight = 70.;
    actor.get_mut::<Monster>().unwrap().rarity = EntityRarity::new(false, EntityRarityType::Unique);
    let tick = |field: &mut Ground, ms| {
        field.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        field.0.update();
    };
    tick(&mut field, 4750);
    assert_eq!(field.chases(mob), None);
    tick(&mut field, 250);
    assert_eq!(field.chases(mob), Some(pet.0));
    field.hit(owner, mob, 200, skill(vec![]));
    assert_eq!(field.chases(mob), Some(owner.0));
    field.0.world_mut().get_mut::<DamageReceiver>(mob.0).unwrap().record_attacker(1, 3, 1, 100);
    field.0.world_mut().entity_mut(owner.0).insert(Invisible::from_command());
    tick(&mut field, 1);
    assert_eq!(field.chases(mob), Some(pet.0));
    field.0.world_mut().entity_mut(owner.0).remove::<Invisible>();
    tick(&mut field, 251);
    assert_eq!(field.chases(mob), Some(owner.0));
    field.0.world_mut().get_mut::<Health>(owner.0).unwrap().current_health = 0;
    tick(&mut field, 1);
    assert_eq!(field.chases(mob), Some(pet.0));
    field.0.world_mut().despawn(pet.0);
    tick(&mut field, 1);
    assert_eq!(field.chases(mob), None);
    tick(&mut field, 5_000);
    assert_eq!(health(&field, mob), 800);
    field.0.world_mut().get_mut::<Health>(owner.0).unwrap().current_health = 100;
    field.hit(owner, mob, 100, skill(vec![]));
    assert_eq!(field.0.world().get::<DamageReceiver>(mob.0).unwrap().total_damage_of(1), 301);
    field.0.world_mut().entity_mut(owner.0).insert(Ground::at(2_000.));
    tick(&mut field, 1);
    tick(&mut field, 30_001);
    assert_eq!(health(&field, mob), 700);
    assert_eq!(field.0.world().get::<DamageReceiver>(mob.0).unwrap().total_damage(), 301);
    tick(&mut field, 60_000);
    assert_eq!(health(&field, mob), 1_000);
    assert_eq!(field.0.world().get::<DamageReceiver>(mob.0).unwrap().total_damage(), 0);
}

#[test]
fn a_monster_back_home_rests_heals_slowly_and_stops_when_attacked() {
    use crate::agent::{component::MovementState, state::Idle};
    use std::time::Duration;
    let mut field = Ground::new();
    field.0.init_resource::<crate::config::GameConfig>()
        .add_systems(PreUpdate, crate::game::movement::movement_monster);
    field.0.init_resource::<SynchronizationCollector>()
        .add_systems(PostUpdate, crate::sync::system_collect_bars_update);
    let [near, far] = [(1, 100.), (2, 2_000.)].map(|(uid, x)| field.player(uid, x));
    let mob = field.mob(11, 0.);
    field.0.world_mut().entity_mut(mob.0).insert((Idle, MovementState::default_monster()));
    let tick = |field: &mut Ground, ms| {
        field.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        // It may wander while it heals.
        field.0.world_mut().get_mut::<GoalTracker>(mob.0).unwrap().reset();
        field.0.update();
    };
    let life = |field: &mut Ground, who: EntityReference, hp| {
        field.0.world_mut().get_mut::<Health>(who.0).unwrap().current_health = hp;
    };
    // The enemy dies: no health at once, then nothing for 30 seconds.
    field.hit(near, mob, 600, skill(vec![]));
    assert_eq!(field.chases(mob), Some(near.0));
    life(&mut field, near, 0);
    field.0.update();
    assert_eq!((field.chases(mob), health(&field, mob)), (None, 400));
    tick(&mut field, 29_900);
    assert_eq!(health(&field, mob), 400);
    // Then 600 points in a minute.
    tick(&mut field, 100);
    tick(&mut field, 10_000);
    assert_eq!(health(&field, mob), 500);
    field.0.world_mut().resource_mut::<SynchronizationCollector>().collect_updates();
    field.0.world_mut().get_mut::<Health>(mob.0).unwrap().change = None;
    tick(&mut field, 20_000);
    assert_eq!(health(&field, mob), 700);
    // Everybody around sees the bar grow.
    let told: Vec<_> = field.0.world_mut().resource_mut::<SynchronizationCollector>().collect_updates()
        .iter().map(|update| format!("{update:?}")).filter(|line| line.contains("EntityBarsUpdate")).collect();
    assert!(told.len() == 1 && told[0].contains("700") && told[0].contains("Regen"), "{told:?}");
    // An attack ends it, and the fight goes on with the shares so far.
    life(&mut field, near, 1_000);
    field.hit(near, mob, 100, skill(vec![]));
    assert_eq!(field.chases(mob), Some(near.0));
    for _ in 0..10 {
        field.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(10));
        field.0.update();
        assert_eq!((field.chases(mob), health(&field, mob)), (Some(near.0), 600));
    }
    assert_eq!(field.0.world().get::<DamageReceiver>(mob.0).unwrap().total_damage_of(1), 700);
    // Somebody it cannot pursue interrupts it too, and the rest begins again.
    life(&mut field, near, 0);
    field.0.update();
    tick(&mut field, 30_000);
    tick(&mut field, 30_000);
    assert_eq!(health(&field, mob), 800);
    field.hit(far, mob, 50, skill(vec![]));
    tick(&mut field, 1_000);
    tick(&mut field, 29_000);
    assert_eq!((field.chases(mob), health(&field, mob)), (None, 750));
    tick(&mut field, 1_000);
    tick(&mut field, 60_000);
    assert_eq!(health(&field, mob), 1_000);
    assert_eq!(field.0.world().get::<DamageReceiver>(mob.0).unwrap().total_damage(), 0);
}

#[test]
fn changing_party_drops_only_the_changing_players_contribution_and_pet_threat() {
    use crate::game::party::Parties;
    let mut field = Ground::new();
    let a = field.player(1, 0.);
    let b = field.player(2, 10.);
    let c = field.player(3, 10.);
    let mob = field.mob(11, 20.);
    field.0.insert_resource(Parties::for_test(&[a.0, b.0], 0))
        .add_systems(PreUpdate, crate::game::credit::reset);
    field.hit(a, mob, 100, skill(vec![]));
    field.hit(c, mob, 200, skill(vec![]));
    field.0.world_mut().get_mut::<DamageReceiver>(mob.0).unwrap().record_attacker(3, 4, 300, 100);
    let mut parties = field.0.world_mut().resource_mut::<Parties>();
    let id = parties.formed(a.0).unwrap().0;
    parties.join_for_test(id, c.0);
    field.0.update();
    let ledger = field.0.world().get::<DamageReceiver>(mob.0).unwrap();
    assert_eq!(ledger.total_damage_of(3), 0);
    assert_eq!(ledger.total_damage_of(1), 100);
    assert_eq!(ledger.highest_threat_attacker(None), Some(1));
}

#[test]
fn six_per_body_even_for_a_burst_of_hits_and_replacement_after_a_death() {
    use crate::agent::{component::MovementState, state::Idle};
    let mut field = Ground::new();
    field.0.init_resource::<crate::config::GameConfig>()
        .add_systems(PreUpdate, (crate::game::movement::movement_monster, crate::game::target_limit::admit).chain());
    let owner = field.player(1, 0.);
    let pet = field.spawn(2, 5.);
    field.0.world_mut().entity_mut(pet.0).insert(crate::game::companions::CombatPet(owner.0));
    let mobs: Vec<_> = (11..24).map(|id| {
        let mob = field.mob(id, 20.);
        let mut actor = field.0.world_mut().entity_mut(mob.0);
        actor.insert((Idle, MovementState::default_monster()));
        actor.get_mut::<RandomStroll>().unwrap().sight = 0.;
        mob
    }).collect();
    for &mob in &mobs {
        field.0.world_mut().write_message(DamageReceiveEvent {
            primary: mob, source: owner, target: mob, threat_pct: 100,
            attack: SkillDefinition { origin: DamageOrigin::Direct, skill: skill(vec![]), instance: 4, prepared: false },
            hits: vec![DamageHitInstance { amount: 10, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false }],
        });
    }
    field.0.update();
    let count = |field: &Ground, target| mobs.iter().filter(|mob| {
        field.0.world().get::<Health>(mob.0).is_some_and(|hp| !hp.is_dead()) && field.chases(**mob) == Some(target)
    }).count();
    assert_eq!(count(&field, owner.0), 6);
    assert_eq!(count(&field, pet.0), 0);
    let tick = |field: &mut Ground| {
        field.0.world_mut().resource_mut::<Time>().advance_by(std::time::Duration::from_millis(251));
        field.0.update();
    };
    let first = mobs.iter().find(|&&mob| field.chases(mob) == Some(owner.0)).unwrap();
    field.0.world_mut().get_mut::<Health>(first.0).unwrap().current_health = 0;
    tick(&mut field);
    assert_eq!(count(&field, owner.0), 6, "passive mobs retry without a new hit");
    for mob in &mobs {
        field.0.world_mut().get_mut::<RandomStroll>(mob.0).unwrap().sight = 100.;
    }
    tick(&mut field);
    assert_eq!(count(&field, owner.0), 6);
    assert_eq!(count(&field, pet.0), 6);
    for &mob in &mobs {
        assert_eq!(field.0.world().get::<DamageReceiver>(mob.0).unwrap().total_damage_of(1), 10);
    }
}

#[test]
fn monsters_go_for_the_guardian_stone_until_a_player_is_hated_more() {
    use crate::game::instance::stone::{Besieger, GuardianStone};
    let mut field = Ground::new();
    field.0.init_resource::<crate::config::GameConfig>()
        .add_systems(Update, crate::game::movement::movement_monster.after(attack_player));
    let hero = field.player(1, 0.);
    field.0.world_mut().get_mut::<Player>(hero.0).unwrap().character.state = silkroad_game_base::SpawningState::Finished;
    let stone = field.spawn(9, 200.);
    field.0.world_mut().entity_mut(stone.0).insert(GuardianStone);
    let mob = field.mob(11, 50.);
    field.0.world_mut().entity_mut(mob.0).insert((Besieger { stone: stone.0 }, crate::agent::component::MovementState::default_monster()));
    field.0.world_mut().get_mut::<Health>(mob.0).unwrap().max_health = 1_000_000;
    field.0.world_mut().get_mut::<Health>(mob.0).unwrap().current_health = 1_000_000;
    field.0.world_mut().get_mut::<DamageReceiver>(mob.0).unwrap().provoke(9, 100_000);
    field.0.update();
    assert_eq!(field.chases(mob), Some(stone.0));
    field.hit(mob, stone, 30, skill(vec![]));
    // No player can hurt it.
    field.hit(hero, stone, 30, skill(vec![]));
    assert_eq!(health(&field, stone), 970);
    field.hit(hero, mob, 100_000, skill(vec![]));
    assert_eq!(field.chases(mob), Some(stone.0), "not 15% more than the stone");
    field.hit(hero, mob, 20_000, skill(vec![]));
    assert_eq!(field.chases(mob), Some(hero.0));
    // The hero falls, and the monster turns back.
    field.0.world_mut().get_mut::<Health>(hero.0).unwrap().reduce(1_000);
    field.0.update();
    assert_eq!(field.chases(mob), Some(stone.0));
    field.hit(mob, stone, 2_000, skill(vec![]));
    assert_eq!(health(&field, stone), 0);
    assert!(field.0.world().resource::<Messages<EntityDeath>>().is_empty());
}

#[test]
fn seventh_besieger_keeps_attacking_the_stone_when_the_player_is_full() {
    use crate::game::instance::stone::{Besieger, GuardianStone};
    let mut field = Ground::new();
    field.0.init_resource::<crate::config::GameConfig>()
        .add_systems(Update, crate::game::movement::movement_monster.after(attack_player));
    let hero = field.player(1, 0.);
    field.0.world_mut().get_mut::<Player>(hero.0).unwrap().character.state = silkroad_game_base::SpawningState::Finished;
    let stone = field.spawn(9, 200.);
    field.0.world_mut().entity_mut(stone.0).insert(GuardianStone);
    let wave: Vec<_> = (11..18).map(|uid| {
        let mob = field.mob(uid, 50.);
        field.0.world_mut().entity_mut(mob.0).insert((Besieger { stone: stone.0 }, crate::agent::component::MovementState::default_monster()));
        field.0.world_mut().get_mut::<DamageReceiver>(mob.0).unwrap().provoke(9, 10);
        mob
    }).collect();
    field.0.update();
    for &mob in &wave {
        assert_eq!(field.chases(mob), Some(stone.0));
        field.hit(hero, mob, 100, skill(vec![]));
    }
    for &mob in &wave[..6] {
        assert_eq!(field.chases(mob), Some(hero.0));
    }
    assert_eq!(field.chases(wave[6]), Some(stone.0));
    field.0.world_mut().get_mut::<Health>(hero.0).unwrap().reduce(1_000);
    field.0.update();
    for mob in wave {
        assert_eq!(field.chases(mob), Some(stone.0));
    }
}
