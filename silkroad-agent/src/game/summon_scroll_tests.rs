use super::*;
use crate::comp::{monster::Monster, Despawn};
use crate::ext::EntityIdPool;
use crate::game::companions::tests::item;
use crate::world::WorldData;
use silkroad_data::itemdata::RefItemData;
use silkroad_game_base::{Heading, LocalPosition};
use skrillax_server::{Connection, DetachedPeer};
use std::num::NonZeroU8;

const FIELD: u16 = 24744;

#[test]
fn the_monster_fits_the_level_of_the_player() {
    let monsters = [(1, 10), (5, 52), (5, 51), (5, 52), (20, 200)];
    let found = |level| fitting(monsters.into_iter(), level);
    assert_eq!(found(5), [51, 52]);
    assert_eq!(found(19), [51, 52]);
    assert_eq!(found(140), [200]);
    assert_eq!(fitting([(3, 30), (4, 40)].into_iter(), 1), [30], "below all of them the weakest");
    assert!(fitting([].into_iter(), 50).is_empty());
}

#[test]
fn only_the_scroll_belongs_here() {
    let mut bag = PlayerInventory::for_test(40);
    for (raw, kind) in [(17, SCROLL), (18, TypeId(3, 3, 3, 6))] {
        let slot = bag.slot_from_raw(raw).unwrap();
        bag.set_item(slot, item(raw.into(), kind, 2)).unwrap();
    }
    let claims = |slot| claims_item_use(&bag, &ItemUseRequest { slot, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] });
    assert_eq!([17, 17 | 0x80, 18, 19, 6, 127].map(claims), [true, true, false, false, false, false]);
}

fn at(region: u16) -> Position {
    Position::new(LocalPosition(region.into(), cgmath::Vector3::new(900., 0., 900.)).to_global(), Heading(0.))
}

/// The field with nests of monsters for the levels 1 to 140.
fn field() -> App {
    let mut app = App::new();
    app.insert_resource(GameConfig::default())
        .insert_resource(Navmesh::flat_for_test(FIELD.into()))
        .init_resource::<Parties>()
        .init_resource::<EntityIdPool>()
        .init_resource::<Time>()
        .add_systems(Update, crate::game::spawn::do_spawn_mobs.after(call))
        .add_systems(PostUpdate, crate::game::drop::tick_drop)
        .add_message::<PlayerInputEvent<ItemUseRequest>>()
        .add_message::<SpawnMonster>()
        .add_systems(Update, call);
    let settings = GameConfig::default();
    for monster in WorldData::load_characters_for_test().iter().filter(|one| one.common.id.starts_with("MOB_CH_")) {
        app.world_mut().spawn((Spawner::new(&settings.spawner, monster, None), at(FIELD)));
    }
    app
}

fn player(app: &mut App, level: u8, least: u8) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let mut scroll = item(10148, SCROLL, 3);
    scroll.reference =
        Box::leak(Box::new(RefItemData { required_level: NonZeroU8::new(least), ..scroll.reference.clone() }));
    let mut bag = PlayerInventory::for_test(40);
    let slot = bag.slot_from_raw(17).unwrap();
    bag.set_item(slot, scroll).unwrap();
    let mut player = Player::for_test("Caller");
    player.character.state = SpawningState::Finished;
    let who = app.world_mut().spawn((
        Client(connection), player, bag, Health::new(100), at(FIELD), ActiveStatusEffects::default(), Leveled::new(level, level),
    )).id();
    (who, peer)
}

fn employ(app: &mut App, (who, peer): (Entity, &DetachedPeer)) -> Result<u16, u16> {
    let input = ItemUseRequest { slot: 17, type_id: SCROLL.to_packed_le_bytes(), extra: vec![] };
    app.world_mut().write_message(PlayerInputEvent::new(who, input));
    app.update();
    let answer = peer.sent().expect("an answer").into_packet::<ItemUseResponse>().ok().unwrap();
    assert!(peer.sent().is_none(), "one answer");
    match answer {
        ItemUseResponse::Success { remaining_amount, .. } => Ok(remaining_amount),
        ItemUseResponse::Failure { error_code } => Err(error_code),
    }
}

fn called(app: &mut App) -> Vec<(u32, u32, Position)> {
    let mut query = app.world_mut().query_filtered::<(&crate::comp::GameEntity, &Health, &Position, &Monster, &SpawnedBy), With<Despawn>>();
    query.iter(app.world()).map(|(model, health, place, monster, origin)| {
        assert!(matches!(origin, SpawnedBy::Scroll) && SpawnedBy::pays(Some(origin)));
        assert!(monster.rarity == EntityRarityType::Giant && !monster.rarity.is_party());
        (model.ref_id, health.max_health, *place)
    }).collect()
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn one_giant_comes_for_each_member_and_leaves_after_five_minutes() {
    let mut app = field();
    let (one, seen) = player(&mut app, 20, 10);
    assert_eq!(employ(&mut app, (one, &seen)), Ok(2));
    let found = called(&mut app);
    let [(id, health, place)] = found[..] else { panic!("{} monsters", found.len()) };
    let monster = WorldData::characters().find_id(id).unwrap();
    assert!((15..=20).contains(&monster.level), "{} {}", monster.common.id, monster.level);
    assert_eq!(health, monster.hp * 20, "the client expects twenty times as much of a giant");
    assert!(place.gap_to(&at(FIELD)) <= 91. * 91.);

    let (two, _) = player(&mut app, 20, 10);
    let (three, _) = player(&mut app, 20, 10);
    app.insert_resource(Parties::for_test(&[one, two, three], 0));
    assert_eq!(employ(&mut app, (one, &seen)), Ok(1));
    assert_eq!(called(&mut app).len(), 4);
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(299));
    app.update();
    assert_eq!(called(&mut app).len(), 4);
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(2));
    app.update();
    assert!(called(&mut app).is_empty());
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn a_refused_scroll_stays_in_the_bag() {
    let mut app = field();
    let (low, seen) = player(&mut app, 29, 30);
    assert_eq!(employ(&mut app, (low, &seen)), Err(LEVEL_TOO_LOW));
    let (who, seen) = player(&mut app, 30, 30);
    *app.world_mut().get_mut::<Position>(who).unwrap() = at(25000);
    assert!(crate::world::monster_data::is_town(25000.into()), "Jangan");
    assert_eq!(employ(&mut app, (who, &seen)), Err(NOT_NOW));
    *app.world_mut().get_mut::<Position>(who).unwrap() = at(FIELD);
    app.world_mut().get_mut::<Health>(who).unwrap().current_health = 0;
    assert_eq!(employ(&mut app, (who, &seen)), Err(BUSY));
    assert!(called(&mut app).is_empty());
    app.world_mut().get_mut::<Health>(who).unwrap().current_health = 100;
    assert_eq!(employ(&mut app, (who, &seen)), Ok(2), "nothing was used before");
}

#[test]
#[ignore = "requires SILKROAD_MEDIA_PK2"]
fn packed_scrolls_have_this_type() {
    let items = crate::world::packed_test_items();
    for id in [3936, 10124, 10148, 32898, 43789] {
        let scroll = items.find_id(id).unwrap();
        assert!(scroll.common.type_id == SCROLL, "{} {:?}", scroll.common.id, scroll.common.service);
    }
}
