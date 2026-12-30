use super::*;
use crate::comp::{EntityReference, GameEntity};
use silkroad_game_base::{Heading, Item, LocalPosition};
use skrillax_server::{Connection, DetachedPeer};

fn gear(rarity: RefItemRarity) -> Item {
    let mut reference = crate::game::loot::fake_gold_item(77);
    reference.rarity = rarity;
    Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference: Box::leak(Box::new(reference)),
        variance: None,
        type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
    }
}

fn drop_of(item: Item, owned: bool, shared_party: Option<u32>) -> Drop {
    let owner = EntityReference(Entity::from_bits(1), GameEntity { unique_id: 1, ref_id: 1907 });
    Drop {
        owner: owned.then_some(owner),
        owner_character: owned.then_some(1),
        shared_party,
        item,
        quest_id: None,
        trader: None,
        claimed: false,
    }
}

fn field() -> Position {
    let place = LocalPosition(silkroad_definitions::Region::new(25000), cgmath::Vector3::new(500., 0., 500.));
    Position::new(place.to_global(), Heading(0.))
}

#[test]
fn only_a_rare_find_from_a_monster_is_news() {
    let news = |drop: Drop| found(&drop, false, "Ann", &field());
    let expected = Some(News::Item(ItemNews::Found { player: "Ann".into(), region: 25000, item: 77 }));
    assert_eq!(news(drop_of(gear(RefItemRarity::Seal), true, None)), expected);
    assert_eq!(news(drop_of(gear(RefItemRarity::Legend), false, Some(4))), expected);
    assert_eq!(news(drop_of(gear(RefItemRarity::General), true, None)), None);
    // A player laid it down.
    assert_eq!(news(drop_of(gear(RefItemRarity::Seal), false, None)), None);
    // It was the loot of somebody who left it lying.
    let left = drop_of(gear(RefItemRarity::Seal), false, None);
    assert_eq!(found(&left, true, "Ann", &field()), expected);
    let gold = Item { type_data: ItemTypeData::Gold { amount: 5 }, ..gear(RefItemRarity::Seal) };
    assert_eq!(news(drop_of(gold, true, None)), None);
}

#[test]
fn alchemy_and_boxes_have_their_limits() {
    let sword = gear(RefItemRarity::Legend).reference;
    assert_eq!(reinforced("Ann", sword, LOWEST_PLUS - 1), None);
    assert!(matches!(reinforced("Ann", sword, LOWEST_PLUS), Some(News::Reinforcement(ReinforcementNews { plus: 10, .. }))));
    assert!(matches!(promoted("Ann", sword), Some(News::Legend(_))));
    assert_eq!(promoted("Ann", gear(RefItemRarity::Seal).reference), None);
    let kinds: Vec<u8> = (0..=9).filter(|&kind| unpacked(kind, 77, "Ann").is_some()).collect();
    assert_eq!(kinds, [1, 3, 4]);
}

#[test]
fn everybody_in_the_world_hears_the_news_once() {
    let mut app = App::new();
    app.insert_resource(GameConfig::default());
    app.world_mut().resource_mut::<GameConfig>().systems.announcements = true;
    install(&mut app);
    let mut join = |state| -> DetachedPeer {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test("Ann");
        player.character.state = state;
        app.world_mut().spawn((Client(connection), player));
        peer
    };
    let (here, loading) = (join(SpawningState::Finished), join(SpawningState::Loading));
    let win = MagicPopWin { item: 77, amount: 1 };
    app.world_mut().write_message(News::MagicPop(win));
    app.update();
    app.update();
    assert_eq!(crate::chat::fixture::received::<MagicPopWin>(&here), [win]);
    assert!(crate::chat::fixture::received::<MagicPopWin>(&loading).is_empty());
    app.world_mut().resource_mut::<GameConfig>().systems.announcements = false;
    app.world_mut().write_message(News::MagicPop(win));
    app.update();
    assert!(crate::chat::fixture::received::<MagicPopWin>(&here).is_empty());
}
