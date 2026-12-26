use super::*;
use crate::game::status::tests::dummy_skill;
use silkroad_data::skilldata::SkillType;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_game_base::{BadStatusType, GlobalPosition, Heading};
use std::time::Duration;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn flower(ref_id: u32, whom: u32, limit: u8, effects: Vec<SkillParam>) -> &'static RefSkillData {
    let mut params = vec![
        SkillParam::Duration(600_000),
        SkillParam::AOE { origin: 3, area_type: 1, area_size: 200, unknown_type: limit, val1: 0, val2: whom as _ },
    ];
    params.extend(effects);
    let mut skill = dummy_skill(SkillType::Action, params);
    (skill.ref_id, skill.group) = (ref_id, ref_id);
    Box::leak(Box::new(skill))
}

struct Garden(App);

impl Garden {
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<Time>().init_resource::<Gifts>().init_resource::<Parties>()
            .init_resource::<ActionIdCounter>().init_resource::<SynchronizationCollector>()
            .add_message::<DamageReceiveEvent>().add_systems(Update, bloom);
        Self(app)
    }

    fn body(&mut self, uid: u32, x: f32) -> Entity {
        let mut health = Health::new(1_000);
        health.reduce(500);
        self.0.world_mut().spawn((GameEntity { unique_id: uid, ref_id: uid }, at(x), health, Mana::with_max(1_000), ActiveStatusEffects::default())).id()
    }

    fn player(&mut self, uid: u32, x: f32) -> Entity {
        let entity = self.body(uid, x);
        let mut player = Player::for_test("player");
        player.character.id = uid;
        self.0.world_mut().entity_mut(entity).insert(player);
        entity
    }

    fn mob(&mut self, uid: u32, x: f32) -> Entity {
        let entity = self.body(uid, x);
        self.0.world_mut().entity_mut(entity).insert(Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) });
        entity
    }

    fn plant(&mut self, skill: &'static RefSkillData, character: u32) -> Entity {
        self.0.world_mut().spawn((at(0.), Flower::new(skill, character), Despawn::despawn_after_seconds(600))).id()
    }

    fn step(&mut self, ms: u64) {
        self.0.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        self.0.update();
    }

    fn go(&mut self, who: Entity, x: f32) {
        *self.0.world_mut().get_mut::<Position>(who).unwrap() = at(x);
    }

    fn status(&self, who: Entity) -> &ActiveStatusEffects {
        self.0.world().get::<ActiveStatusEffects>(who).unwrap()
    }

    fn buffs(&self, who: Entity) -> Vec<u32> {
        self.status(who).buffs.iter().map(|buff| buff.skill_id).collect()
    }

    fn health(&self, who: Entity) -> u32 {
        self.0.world().get::<Health>(who).unwrap().current_health
    }
}

#[test]
fn a_life_flower_heals_the_party_near_it_every_five_seconds() {
    let mut garden = Garden::new();
    let [planter, friend, stranger, away] = [(1, 0.), (2, 190.), (3, 10.), (4, 210.)].map(|(uid, x)| garden.player(uid, x));
    garden.0.insert_resource(Parties::for_test(&[planter, friend, away], 0));
    let skill = flower(37195, 5, 8, vec![
        SkillParam::Interval(5_000),
        SkillParam::Heal { hp_abs: 0, hp_percentage: 3, mp_abs: 0, mp_percentage: 3 },
    ]);
    assert!(helps(skill));
    garden.plant(skill, 1);
    garden.step(10);
    assert_eq!([planter, friend, stranger, away].map(|who| garden.buffs(who)), [vec![37195], vec![37195], vec![], vec![]]);
    assert_eq!([planter, friend, stranger, away].map(|who| garden.health(who)), [530, 530, 500, 500]);
    garden.step(4_900);
    assert_eq!(garden.health(friend), 530);
    garden.step(200);
    assert_eq!(garden.health(friend), 560);
    // The planter may walk away. The flower stays with the party.
    garden.go(planter, 900.);
    garden.step(5_000);
    assert_eq!((garden.health(planter), garden.health(friend)), (560, 590));
    assert!(garden.buffs(planter).is_empty() && garden.buffs(friend) == [37195]);
}

#[test]
fn a_flower_buff_ends_outside_and_with_the_flower_and_never_doubles() {
    let mut garden = Garden::new();
    let [planter, friend] = [(1, 0.), (2, 10.)].map(|(uid, x)| garden.player(uid, x));
    garden.0.insert_resource(Parties::for_test(&[planter, friend], 0));
    let skill = flower(37196, 5, 8, vec![SkillParam::IncreaseDamage { phys: 15, mag: 15 }]);
    let first = garden.plant(skill, 1);
    let second = garden.plant(skill, 2);
    garden.step(10);
    garden.step(1_000);
    for who in [planter, friend] {
        assert_eq!(garden.buffs(who), [37196]);
        assert_eq!(garden.status(who).aggregate_modifiers().phy_atk_pct, 15.);
    }
    garden.0.world_mut().despawn(first);
    garden.step(10);
    garden.step(10);
    assert_eq!(garden.buffs(planter), [37196], "the other flower takes over");
    garden.go(friend, 300.);
    garden.step(10);
    assert!(garden.buffs(friend).is_empty());
    garden.0.world_mut().entity_mut(second).insert(Dead);
    garden.step(10);
    assert!(garden.buffs(planter).is_empty());
    assert!(garden.0.world().resource::<Gifts>().0.is_empty());
}

#[test]
fn a_cancelled_flower_buff_stays_away_and_brings_no_heal() {
    let mut garden = Garden::new();
    let planter = garden.player(1, 0.);
    let skill = flower(37195, 5, 8, vec![
        SkillParam::Interval(5_000),
        SkillParam::Heal { hp_abs: 0, hp_percentage: 3, mp_abs: 0, mp_percentage: 3 },
    ]);
    garden.plant(skill, 1);
    garden.step(10);
    garden.0.world_mut().get_mut::<ActiveStatusEffects>(planter).unwrap().cancel_buff(37195).unwrap();
    garden.step(6_000);
    assert_eq!((garden.buffs(planter), garden.health(planter)), (vec![], 530));
}

#[test]
fn flowers_for_monsters_slow_the_near_ones_and_draw_them_to_a_planter_beside_it() {
    let mut garden = Garden::new();
    let planter = garden.player(1, 0.);
    let [near, far] = [(11, 100.), (12, 210.)].map(|(uid, x)| garden.mob(uid, x));
    let slow = flower(37194, 16, 8, vec![SkillParam::Interval(2_000), SkillParam::DullDebuff { duration: 600_000, chance: 100, level: 10 }]);
    let draw = flower(37193, 16, 8, vec![SkillParam::Interval(2_000), SkillParam::TantUnkn { unknown: 1_000, unknown_2: 0 }]);
    assert!(!helps(slow) && !helps(draw));
    garden.plant(slow, 1);
    garden.plant(draw, 1);
    garden.step(10);
    let dull = |garden: &Garden, who| garden.status(who).bad_status.in_bit_order().find(|state| state.kind == BadStatusType::Dull).map(|state| state.remaining_ms);
    assert_eq!((dull(&garden, near), dull(&garden, far)), (Some(4_000), None));
    let drawn = |garden: &mut Garden| garden.0.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain()
        .map(|event| (event.source.0, event.target.0)).collect::<Vec<_>>();
    assert_eq!(drawn(&mut garden), [(planter, near)]);
    garden.go(planter, 500.);
    garden.step(2_000);
    assert!(drawn(&mut garden).is_empty(), "nobody is drawn to a planter who left");
    assert!(garden.buffs(planter).is_empty());
}

#[test]
fn flowers_do_not_grow_in_towns_the_temple_and_the_secret_tomb() {
    // Jangan, the seven parts of the temple, both floors of the tomb.
    for region in [25_000].into_iter().chain(0x800A..=0x8010).chain([0x801B, 0x801C]) {
        assert!(forbidden(Region::new(region)), "{region:#x}");
    }
    // A field, the Donwhang cave, the places around the temple and the tomb.
    for region in [0x8001, 0x8009, 0x8011, 0x801A, 0x801D] {
        assert!(!forbidden(Region::new(region)), "{region:#x}");
    }
    assert!(!forbidden(at(0.).location().region()));
}

#[test]
#[ignore = "requires local Media.pk2"]
fn packed_flowers_have_their_circle_and_effect() {
    let flowers: Vec<_> = crate::world::packed_test_skills().iter().filter(|skill| skill.id.starts_with("SKILL_SUMMON_FLOWER_")).collect();
    assert_eq!(flowers.len(), 5);
    for skill in flowers {
        let circle = circle(skill).unwrap_or_else(|| panic!("{}", skill.id));
        let kind = skill.id.trim_start_matches("SKILL_SUMMON_FLOWER_");
        assert_eq!((circle.radius, circle.limit, circle.party), (200., 8, kind >= "03"), "{}", skill.id);
        let mods = build_skill_buff(skill, 1, 1, 1).mods;
        match kind {
            "01" => assert!(draws(skill)),
            "02" => assert_eq!(extract_skill_debuffs(skill)[0].0, BadStatusType::Dull),
            "03" => assert!(skill.params.iter().any(|param| matches!(param, SkillParam::Heal { hp_percentage: 3, mp_percentage: 3, .. }))),
            "04" => assert_eq!((mods.phy_atk_pct, mods.mag_atk_pct), (15., 15.)),
            _ => assert_eq!((mods.absorb_physical_pct, mods.absorb_magical_pct), (15., 15.)),
        }
    }
}
