use super::*;
use crate::chat::fixture::player;
use crate::comp::{EntityReference, GameEntity};
use crate::event::{DamageOrigin, DamageReceiveEvent, SkillDefinition};
use crate::game::status::tests::dummy_skill;
use crate::sync::SynchronizationCollector;
use silkroad_data::skilldata::SkillType;

struct Game {
    app: App,
    who: Entity,
}

impl Game {
    /// 100 of 568 HP and 50 of 400 MP.
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SynchronizationCollector>()
            .add_message::<DamageReceiveEvent>()
            .add_systems(Update, tick);
        let who = app
            .world_mut()
            .spawn((
                player(1, "One"),
                GameEntity { unique_id: 1, ref_id: 1907 },
                NaturalRecovery::default(),
                Health { current_health: 100, max_health: 568, change: None },
                Mana { current_mana: 50, max_mana: 400, change: None },
                ActiveStatusEffects::default(),
            ))
            .id();
        app.update();
        Self { app, who }
    }

    fn with(bundle: impl Bundle) -> Self {
        let mut game = Self::new();
        game.app.world_mut().entity_mut(game.who).insert(bundle);
        game
    }

    fn pass(&mut self, seconds: u64) -> (u32, u32) {
        for _ in 0..seconds {
            self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
            self.app.update();
        }
        let who = self.app.world().entity(self.who);
        (who.get::<Health>().unwrap().current_health, who.get::<Mana>().unwrap().current_mana)
    }

    fn afflict(&mut self, kind: BadStatusType) {
        let mut status = self.app.world_mut().get_mut::<ActiveStatusEffects>(self.who).unwrap();
        status.bad_status.apply(kind, 60_000, 0, 1, 2);
    }
}

#[test]
fn standing_health_matches_the_recorded_steps() {
    for (max, amount) in [(200, 1), (214, 1), (356, 2), (1543, 8)] {
        assert_eq!(step(max, STANDING_BASIS_POINTS, 0), amount);
    }
    assert_eq!(step(u32::MAX, SITTING_BASIS_POINTS, u32::MAX), u32::MAX);
}

#[test]
fn skipped_ticks_do_not_accumulate_and_sitting_changes_the_next_step() {
    use crate::agent::state::MovementTarget;
    let mut game = Game::with(Moving::new(MovementTarget::Direction(silkroad_game_base::Heading(0.))));
    assert_eq!(game.pass(9), (100, 50));
    game.app.world_mut().entity_mut(game.who).remove::<Moving>().insert(Sitting);
    assert_eq!(game.pass(2), (100, 50));
    assert_eq!(game.pass(1), (111, 58));
    game.app.world_mut().entity_mut(game.who).remove::<Sitting>();
    assert_eq!(game.pass(4), (114, 60));
    game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(30));
    game.app.update();
    assert_eq!(game.pass(0), (117, 62));
}

#[test]
fn hp_and_mp_come_back_and_faster_while_sitting() {
    assert_eq!(Game::new().pass(3), (100, 50));
    assert_eq!(Game::new().pass(4), (103, 52));
    assert_eq!(Game::new().pass(8), (106, 54));
    assert_eq!(Game::with(Sitting).pass(4), (111, 58));
}

#[test]
fn recovery_stops_at_the_maximum_without_messages() {
    let mut game = Game::with((
        Health { current_health: 565, max_health: 568, change: None },
        Mana { current_mana: 400, max_mana: 400, change: None },
    ));
    assert_eq!(game.pass(4), (568, 400));
    assert_eq!(game.app.world().get::<Mana>(game.who).unwrap().collect_change(), None);
    game.app.world_mut().entity_mut(game.who).insert(Health { current_health: 568, max_health: 568, change: None });
    assert_eq!(game.pass(10), (568, 400));
    assert_eq!(game.app.world().get::<Health>(game.who).unwrap().collect_change(), None);
}

#[test]
fn stationary_combat_does_not_reset_the_clock() {
    for hits in [true, false] {
        let mut game = Game::new();
        let other = GameEntity { unique_id: 2, ref_id: 1933 };
        let other = EntityReference(game.app.world_mut().spawn(other).id(), other);
        let own = EntityReference(game.who, GameEntity { unique_id: 1, ref_id: 1907 });
        let (source, target) = if hits { (own, other) } else { (other, own) };
        game.pass(3);
        game.app.world_mut().write_message(DamageReceiveEvent {
            primary: target,
            source,
            target,
            attack: SkillDefinition {
                origin: DamageOrigin::Direct,
                skill: Box::leak(Box::new(dummy_skill(SkillType::Action, vec![]))),
                instance: 1,
                prepared: false,
            },
            hits: vec![],
            threat_pct: 100,
        });
        assert_eq!(game.pass(1), (103, 52));
    }
}

#[test]
fn the_dead_and_players_between_two_places_do_not_recover() {
    assert_eq!(Game::with(Dead).pass(20), (100, 50));
    assert_eq!(Game::with(Health { current_health: 0, max_health: 568, change: None }).pass(20), (0, 50));
    let mut game = Game::new();
    game.app.world_mut().get_mut::<Player>(game.who).unwrap().character.state = SpawningState::Loading;
    assert_eq!(game.pass(20), (100, 50));
}

#[test]
fn some_bad_states_stop_one_of_the_two() {
    for (kind, expected) in [
        (BadStatusType::Zombie, (100, 52)),
        (BadStatusType::Combustion, (103, 50)),
        (BadStatusType::Panic, (103, 50)),
        (BadStatusType::Poison, (103, 52)),
    ] {
        let mut game = Game::new();
        game.afflict(kind);
        assert_eq!(game.pass(4), expected, "{kind:?}");
    }
}

#[test]
fn harmony_speeds_it_up() {
    let harmony = || SkillParam::Extension { tag: "irgc".into(), values: vec![390, 20] };
    assert_eq!(faster([harmony(), SkillParam::Duration(1), harmony()].iter()), (780, 40));
    assert_eq!((step(568, 50, 0), step(568, 50, 390), step(1, 50, 0)), (3, 14, 1));
}

/// Gear that adds this percentage to the recovery of HP and MP.
fn wear(game: &mut Game, hp: u16, mp: u16) {
    let mut status = game.app.world_mut().get_mut::<ActiveStatusEffects>(game.who).unwrap();
    (status.equipment.hp_recovery_pct, status.equipment.mp_recovery_pct) = (hp, mp);
}

#[test]
fn worn_gear_speeds_it_up_until_it_is_taken_off() {
    let mut game = Game::new();
    wear(&mut game, 220, 220);
    // 568 * 0.5% * 3.2 and 400 * 0.5% * 3.2
    assert_eq!(game.pass(4), (109, 56));
    wear(&mut game, 0, 0);
    assert_eq!(game.pass(4), (112, 58));
    wear(&mut game, 220, 0);
    assert_eq!(game.pass(4), (121, 60));
}

#[test]
fn gear_changes_the_amount_and_not_who_recovers() {
    let mut game = Game::with(Sitting);
    wear(&mut game, 100, 100);
    assert_eq!(game.pass(4), (123, 66));
    let mut game = Game::with(Dead);
    wear(&mut game, 220, 220);
    assert_eq!(game.pass(20), (100, 50));
    let mut game = Game::new();
    wear(&mut game, 220, 220);
    game.afflict(BadStatusType::Zombie);
    assert_eq!(game.pass(4), (100, 56));
    let mut game = Game::with(Health { current_health: 567, max_health: 568, change: None });
    wear(&mut game, 220, 220);
    assert_eq!(game.pass(4), (568, 56));
}

#[test]
fn gear_and_buffs_add_up_before_the_one_rounding() {
    // Harmony with 390% and armour with 220% are 610% on top, not 4.9 * 3.2.
    assert_eq!(total((390, 20), &gear(220, 100)), (610, 120));
    assert_eq!(step(568, STANDING_BASIS_POINTS, 610), 20);
    assert_eq!(total((u32::MAX, 0), &gear(220, 0)), (u32::MAX, 0));
}

fn gear(hp: u16, mp: u16) -> BlueBonuses {
    let mut gear = BlueBonuses::default();
    (gear.hp_recovery_pct, gear.mp_recovery_pct) = (hp, mp);
    gear
}

/// The whole way from the worn piece to the tick, with the real items and options.
#[test]
#[ignore = "requires the local 1.696 Media.pk2"]
fn real_avatar_options_speed_it_up_while_worn() {
    use crate::comp::{exp::Leveled, inventory::PlayerInventory, player::StatPoints, skill::SkillBook};
    use crate::game::passive;
    use silkroad_definitions::TypeId;
    use silkroad_game_base::{Item, ItemTypeData, MainInventorySlot, Stats};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        crate::world::BLOWFISH_KEY,
    )
    .unwrap();
    WorldData::load_data_from(&media).unwrap();
    let slot = |raw| MainInventorySlot::from_raw(raw).unwrap();
    let real = |id: u32, magic: &[u64]| {
        let mut item = Item {
            reference: WorldData::items().find_id(id).unwrap(),
            type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
            variance: None,
            magic: [0; 11],
            advanced: 0,
            sockets: [-1; 3],
        };
        item.set_magic(magic);
        item
    };
    // Avatar clothes never wear out, whatever their row says about durability.
    let mut clothes = 0;
    for item in WorldData::items().iter().filter(|item| matches!(item.common.type_id, TypeId(3, 1, 13, _))) {
        for durability in [None, Some(0)] {
            let mut piece = real(item.common.ref_id, &[]);
            piece.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability };
            assert!(!piece.broken(), "{}", item.common.id);
        }
        clothes += 1;
    }
    assert!(clothes > 400);

    let option = |id: u64, value: u64| value << 32 | id;
    let (hp, mp) = (option(255, 25), option(256, 25));
    let mut inventory = PlayerInventory::for_test(40);
    inventory.set_item(slot(17), real(23289, &[mp])).unwrap();
    let mut game = Game::new();
    game.app.add_systems(Update, passive::refresh.before(tick));
    game.app.world_mut().entity_mut(game.who).insert((
        Health { current_health: 1000, max_health: 10_000, change: None },
        Mana { current_mana: 1000, max_mana: 4000, change: None },
        SkillBook::new(&[]),
        Leveled::new(20, 20),
        StatPoints::new(Stats::new(100, 100), 0),
        inventory,
    ));
    let set = |game: &mut Game, raw: u8, item: Option<Item>| {
        let mut inventory = game.app.world_mut().get_mut::<PlayerInventory>(game.who).unwrap();
        inventory.remove_from_slot(slot(raw));
        if let Some(item) = item {
            inventory.set_item(slot(raw), item).unwrap();
        }
    };
    // The hat in the bag gives nothing.
    assert_eq!(game.pass(4), (1050, 1020));
    // Put on between two ticks, by a player who is already hurt: the next tick counts it.
    game.pass(2);
    set(&mut game, 17, None);
    set(&mut game, 13, Some(real(23289, &[mp])));
    assert_eq!(game.pass(2), (1100, 1045));
    // Dress and attachment have the same option: 50%.
    set(&mut game, 14, Some(real(23293, &[hp])));
    set(&mut game, 15, Some(real(24154, &[hp])));
    assert_eq!(game.pass(4), (1175, 1070));
    // A chest piece with 210% on top: 260% and 235%, rounded once.
    let mail = WorldData::items()
        .iter()
        .find(|item| item.common.service && item.common.type_id == TypeId(3, 1, 1, 3) && item.combat.degree() == 11)
        .unwrap()
        .common
        .ref_id;
    set(&mut game, 1, Some(real(mail, &[option(303, 210)])));
    assert_eq!(game.pass(4), (1355, 1137));
    // A new sign-in starts with fresh effects and the stored inventory.
    game.app.world_mut().entity_mut(game.who).remove::<ActiveStatusEffects>();
    game.app.update();
    game.app.world_mut().entity_mut(game.who).insert(ActiveStatusEffects::default());
    assert_eq!(game.pass(4), (1535, 1204));
    // Off again: the plain gains return.
    for raw in [1, 13, 14, 15] {
        set(&mut game, raw, None);
    }
    assert_eq!(game.pass(4), (1585, 1224));
    // A stored value above the table is ignored.
    set(&mut game, 14, Some(real(23293, &[option(255, 26), option(255, 65_561)])));
    assert_eq!(game.pass(4), (1635, 1244));
}

#[test]
fn others_see_it_through_the_ordinary_bar_update() {
    use crate::comp::{net::Client, visibility::Visibility};
    use silkroad_protocol::world::{EntityBarUpdateSource, EntityBarUpdates, EntityBarsUpdate};
    let mut game = Game::new();
    crate::sync::install_bar_sync(&mut game.app);
    let (own, own_peer) = skrillax_server::Connection::detached();
    let (other, other_peer) = skrillax_server::Connection::detached();
    let object = GameEntity { unique_id: 2, ref_id: 1907 };
    let observer = game.app.world_mut().spawn((player(2, "Two"), Client(other), object)).id();
    let mut near = Visibility::with_radius(100.0);
    near.entities_in_radius.insert(EntityReference(observer, object));
    game.app.world_mut().entity_mut(game.who).insert((Client(own), near));
    let mut back = Visibility::with_radius(100.0);
    back.entities_in_radius.insert(EntityReference(game.who, *game.app.world().get::<GameEntity>(game.who).unwrap()));
    game.app.world_mut().entity_mut(observer).insert(back);
    game.pass(4);
    for peer in [own_peer, other_peer] {
        let told = crate::chat::fixture::received::<EntityBarsUpdate>(&peer);
        assert!(matches!(
            told[..],
            [EntityBarsUpdate {
                unique_id: 1,
                source: EntityBarUpdateSource::Regen,
                updates: EntityBarUpdates::Both { hp: 103, mp: 52 },
            }]
        ));
    }
}
