use super::super::fixture::{join, received};
use super::*;
use crate::comp::visibility::Visibility;
use crate::comp::GameEntity;
use crate::game::party::Parties;
use crate::game::stall::tests::{definition, stack};
use crate::world::EntityLookup;
use silkroad_game_base::Inventory;
use silkroad_protocol::chat::{ChatTarget, ChatUpdate};
use skrillax_server::DetachedPeer;

fn app(on: bool) -> App {
    let mut config = GameConfig::default();
    config.systems.item_links = on;
    let mut app = App::new();
    app.insert_resource(config)
        .init_resource::<Time>()
        .init_resource::<EntityLookup>()
        .init_resource::<Parties>()
        .init_resource::<super::super::guild::Directory>()
        .add_message::<PlayerInputEvent<ChatMessage>>()
        .add_systems(Update, handle_chat);
    install(&mut app);
    app
}

/// A player with five potions in the first bag slot.
fn writer(app: &mut App, id: u32, name: &str) -> (Entity, DetachedPeer) {
    let (entity, peer) = join(app, id, name);
    let mut inventory = PlayerInventory::for_test(45);
    let mut bag = Inventory::new(45);
    bag.set_item(MainInventorySlot::from_raw(17).unwrap(), stack(definition("ITEM_ETC_TEST", true), 5)).unwrap();
    inventory.apply_quest_inventory(bag);
    app.world_mut().entity_mut(entity).insert((
        GameEntity { unique_id: id, ref_id: 1907 },
        Visibility::with_radius(100.0),
        inventory,
    ));
    app.world_mut().resource_mut::<EntityLookup>().add_player(name.into(), entity, id);
    (entity, peer)
}

fn create(app: &mut App, from: Entity, peer: &DetachedPeer, slot: u32) -> Option<u64> {
    let request = ItemLinkCreate { slot, name: "Pot\u{2}ion".into() };
    app.world_mut().write_message(PlayerInputEvent::new(from, request));
    app.update();
    match received::<ItemLinkCreated>(peer).pop() {
        Some(ItemLinkCreated::Success { link, name }) => {
            assert_eq!(name, "Potion");
            Some(link)
        },
        _ => None,
    }
}

fn announce(app: &mut App, from: Entity, to: &str, links: &[u64]) {
    app.world_mut().write_message(PlayerInputEvent::new(
        from,
        ItemLinkAnnounce { target: ChatTarget::PrivateMessage, recipient: Some(to.into()), links: links.to_vec() },
    ));
}

fn whisper(app: &mut App, from: Entity, to: &str, text: &str) {
    app.world_mut().write_message(PlayerInputEvent::new(
        from,
        ChatMessage {
            target: ChatTarget::PrivateMessage,
            index: 0,
            contains_link: true,
            unknown: 0,
            recipient: Some(to.into()),
            message: text.into(),
        },
    ));
}

/// Packets in the order in which the client gets them.
fn heard(peer: &DetachedPeer) -> Vec<String> {
    std::iter::from_fn(|| peer.sent())
        .filter_map(|packet| match packet.into_packet::<LinkedItems>() {
            Ok(LinkedItems::Success { items }) => {
                Some(items.iter().map(|item| format!("item {}", item.link)).collect::<Vec<_>>().join(","))
            },
            Err(packet) => packet.into_packet::<ChatUpdate>().ok().map(|update| update.message),
        })
        .collect()
}

#[test]
fn the_items_arrive_before_the_line_for_both_sides() {
    let mut app = app(true);
    let (writer_, writer_peer) = writer(&mut app, 1, "Writer");
    let (_, reader_peer) = writer(&mut app, 2, "Reader");
    let (_, other_peer) = writer(&mut app, 3, "Other");
    let first = create(&mut app, writer_, &writer_peer, 17).unwrap();
    let second = create(&mut app, writer_, &writer_peer, 17).unwrap();
    assert_ne!(first, second);
    // Both requests can arrive in one tick.
    announce(&mut app, writer_, "Reader", &[first, second]);
    let text = format!("sell \u{2}{first}\u{3} \u{2}{second}\u{3}\n!");
    whisper(&mut app, writer_, "Reader", &text);
    app.update();
    let items = format!("item {first},item {second}");
    assert_eq!(heard(&reader_peer), [items.clone(), format!("sell \u{2}{first}\u{3} \u{2}{second}\u{3} !")]);
    assert_eq!(heard(&writer_peer), [items]);
    assert!(heard(&other_peer).is_empty());
}

#[test]
fn only_own_announced_links_survive_in_a_line() {
    let mut app = app(true);
    let (writer_, writer_peer) = writer(&mut app, 1, "Writer");
    let (thief, _thief_peer) = writer(&mut app, 2, "Thief");
    let (_, reader_peer) = writer(&mut app, 3, "Reader");
    let link = create(&mut app, writer_, &writer_peer, 17).unwrap();
    let text = format!("\u{2}{link}\u{3}");
    let plain = link.to_string();
    // Not announced.
    whisper(&mut app, writer_, "Reader", &text);
    app.update();
    assert_eq!(heard(&reader_peer), [plain.clone()]);
    // Somebody else's link.
    announce(&mut app, thief, "Reader", &[link]);
    whisper(&mut app, thief, "Reader", &text);
    app.update();
    assert_eq!(heard(&reader_peer), [plain.clone()]);
    // Announced for another reader.
    announce(&mut app, writer_, "Thief", &[link]);
    whisper(&mut app, writer_, "Reader", &text);
    app.update();
    assert_eq!(heard(&reader_peer), [plain.clone()]);
    // An announcement counts for one line.
    announce(&mut app, writer_, "Reader", &[link]);
    whisper(&mut app, writer_, "Reader", &text);
    whisper(&mut app, writer_, "Reader", &text);
    app.update();
    assert_eq!(heard(&reader_peer), [format!("item {link}"), text, plain]);
}

#[test]
fn empty_worn_and_impossible_slots_make_no_link() {
    let mut app = app(true);
    let (writer_, peer) = writer(&mut app, 1, "Writer");
    for slot in [0, 6, 16, 18, 200, 273, u32::MAX] {
        assert_eq!(create(&mut app, writer_, &peer, slot), None, "slot {slot}");
    }
    let made = (0..10).filter(|_| create(&mut app, writer_, &peer, 17).is_some()).count();
    assert_eq!(made, 6, "the rate is limited");
}

#[test]
fn old_links_expire_and_a_player_who_left_is_forgotten() {
    let mut app = app(true);
    let (writer_, peer) = writer(&mut app, 1, "Writer");
    let first = create(&mut app, writer_, &peer, 17).unwrap();
    for _ in 0..KEPT_LINKS {
        app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
        create(&mut app, writer_, &peer, 17).unwrap();
    }
    announce(&mut app, writer_, "Writer", &[first]);
    app.update();
    assert!(app.world().resource::<ItemLinks>().shelves[&writer_].waiting.is_empty());
    app.world_mut().despawn(writer_);
    app.update();
    assert!(app.world().resource::<ItemLinks>().shelves.is_empty());
}

#[test]
fn nothing_answers_while_the_switch_is_off() {
    let mut app = app(false);
    let (writer_, peer) = writer(&mut app, 1, "Writer");
    assert_eq!(create(&mut app, writer_, &peer, 17), None);
    assert!(peer.sent().is_none());
}

#[test]
fn a_linked_line_keeps_only_whole_marks() {
    assert_eq!(linked_line("a \u{2}7\u{3} b").as_deref(), Some("a \u{2}7\u{3} b"));
    assert_eq!(linked_line("\u{2}7\u{3}\u{2}x\u{3}\u{2}8").as_deref(), Some("\u{2}7\u{3}x8"));
    assert_eq!(linked_line("\u{2}7\u{3}\r\nFake: hi").as_deref(), Some("\u{2}7\u{3}  Fake: hi"));
    assert_eq!(marks("\u{2}7\u{3}\u{2}\u{3}\u{2}+8\u{3}\u{2}9\u{3}"), [7, 9]);
    assert_eq!(linked_line(&format!("\u{2}7\u{3}{}", "x".repeat(300))), None);
}

#[test]
fn a_blocked_whisper_brings_no_items_either() {
    use crate::game::block_list::BlockList;
    use silkroad_protocol::block_list::BlockKind;

    let mut app = app(true);
    let (writer_, writer_peer) = writer(&mut app, 1, "Writer");
    let (reader, reader_peer) = writer(&mut app, 2, "Reader");
    app.world_mut().entity_mut(reader).insert(BlockList::for_test(BlockKind::Whisper, 1, "Writer"));
    let link = create(&mut app, writer_, &writer_peer, 17).unwrap();
    announce(&mut app, writer_, "Reader", &[link]);
    whisper(&mut app, writer_, "Reader", &format!("\u{2}{link}\u{3}"));
    app.update();
    assert!(reader_peer.sent().is_none());
}

#[test]
fn a_linked_title_reaches_both_sides_before_the_line() {
    let mut app = app(true);
    let (from, own) = writer(&mut app, 1, "Writer");
    let (_, other) = writer(&mut app, 2, "Reader");
    assert!(create(&mut app, from, &own, 17).unwrap() > 1_000_000, "item links never look like a title");
    let mut links = app.world_mut().resource_mut::<ItemLinks>();
    links.announce_titles(from, ChatTarget::PrivateMessage, Some("Reader".into()), &[5]);
    whisper(&mut app, from, "Reader", "see \u{2}5\u{3}");
    app.update();
    for peer in [&own, &other] {
        let titles = LinkedTitles::Success { titles: vec![5] };
        let packet = peer.sent().unwrap().into_packet::<TitleResponse>().unwrap();
        assert_eq!(packet, TitleResponse::Linked { titles });
    }
    assert_eq!(heard(&other), ["see \u{2}5\u{3}"]);
    // The next line needs its own announcement.
    whisper(&mut app, from, "Reader", "\u{2}5\u{3}");
    app.update();
    assert_eq!(heard(&other), ["5"]);
}
