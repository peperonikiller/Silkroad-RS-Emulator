use super::super::fixture::{join, received};
use super::super::links;
use super::super::system::handle_chat;
use super::*;
use crate::config::GameConfig;
use crate::game::party::Parties;
use crate::game::spend_item::{bag, ticket};
use crate::world::EntityLookup;
use silkroad_protocol::item_link::{ItemLinkAnnounce, ItemLinkCreate, ItemLinkCreated, LinkedItems};
use skrillax_server::DetachedPeer;

struct Game {
    app: App,
    people: Vec<(Entity, DetachedPeer)>,
}

fn scroll(type_id: TypeId, amount: u32) -> Item {
    let mut item = ticket(24639, "ITEM_ETC_GLOBAL_CHATTING_BASIC", amount);
    let mut reference = item.reference.clone();
    reference.common.type_id = type_id;
    item.reference = Box::leak(Box::new(reference));
    item
}

/// Four players with normal scrolls in slot 20, VIP scrolls in 21 and
/// something else in 22. The last one is still loading.
fn game(scrolls: u32) -> Game {
    let mut config = GameConfig::default();
    config.systems.item_links = true;
    let mut app = App::new();
    app.insert_resource(config)
        .init_resource::<Time>()
        .init_resource::<EntityLookup>()
        .init_resource::<Parties>()
        .init_resource::<super::super::guild::Directory>()
        .add_message::<PlayerInputEvent<ChatMessage>>()
        .add_systems(Update, handle_chat);
    links::install(&mut app);
    install(&mut app);
    let people: Vec<_> = (1..=4).map(|id| join(&mut app, id, &format!("P{id}"))).collect();
    for (entity, _) in &people {
        let items = [(20, scroll(SCROLL, scrolls)), (21, scroll(VIP_SCROLL, scrolls)), (22, ticket(9, "OTHER", 1))];
        app.world_mut().entity_mut(*entity).insert((bag(&items), Health::new(100)));
    }
    let loading = people[3].0;
    app.world_mut().get_mut::<Player>(loading).unwrap().character.state = SpawningState::Loading;
    Game { app, people }
}

fn body(links: u8, text: &str) -> Vec<u8> {
    let mut extra = vec![links];
    extra.extend_from_slice(&(text.len() as u16).to_le_bytes());
    extra.extend_from_slice(text.as_bytes());
    extra
}

impl Game {
    fn use_item(&mut self, i: usize, slot: u8, kind: TypeId, extra: Vec<u8>) -> Result<u16, u16> {
        let request = ItemUseRequest { slot, type_id: kind.to_packed_le_bytes(), extra };
        self.app.world_mut().write_message(PlayerInputEvent::new(self.people[i].0, request));
        self.app.update();
        match std::iter::from_fn(|| self.people[i].1.sent()).find_map(|p| p.into_packet::<ItemUseResponse>().ok()) {
            Some(ItemUseResponse::Success { slot: answered, remaining_amount, type_id }) => {
                assert_eq!((answered, type_id), (slot, kind.to_packed_le_bytes()));
                Ok(remaining_amount)
            },
            Some(ItemUseResponse::Failure { error_code }) => Err(error_code),
            None => panic!("no answer"),
        }
    }

    fn say(&mut self, i: usize, text: &str) -> Result<u16, u16> {
        self.use_item(i, 20, SCROLL, body(0, text))
    }

    fn left(&self, i: usize, slot: u8) -> u16 {
        let bag = self.app.world().get::<PlayerInventory>(self.people[i].0).unwrap();
        bag.get_item_at(bag.slot_from_raw(slot).unwrap()).map_or(0, Item::stack_size)
    }

    fn heard(&self, i: usize) -> Vec<ChatUpdate> {
        received(&self.people[i].1)
    }
}

#[tokio::test]
async fn portal_global_spends_one_scroll_and_rejects_replay_and_other_accounts() {
    use crate::chat::web;
    use crate::comp::pos::Position;
    use crate::game::macro_settings::hunt::Run;
    use silkroad_game_base::{GlobalPosition, Heading};
    let mut game = game(2);
    game.app.add_systems(Update, web::dispatch.before(use_scroll));
    let sender = game.people[0].0;
    let run = Run::new(Position::new(GlobalPosition(cgmath::Vector3::new(0., 0., 0.)), Heading(0.)));
    let player = game.app.world().get::<Player>(sender).unwrap();
    let (owner, id) = (player.user.id, player.character.id as i32);
    web::attach(&run.mail, game.app.world().get::<Client>(sender).unwrap(), "test-session", owner, id);
    let client = game.app.world().get::<Client>(sender).unwrap();
    let mut rare = ticket(9, "RARE", 1);
    let mut reference = rare.reference.clone();
    reference.rarity = silkroad_data::itemdata::RefItemRarity::Seal;
    rare.reference = Box::leak(Box::new(reference));
    web::picked(client, &rare);
    assert!(run.mail.lock().unwrap().rares.is_empty());
    run.mail.lock().unwrap().active = true;
    web::picked(client, &rare);
    web::picked(client, &rare);
    assert_eq!(run.mail.lock().unwrap().rares[0].2, 2);
    game.app.world_mut().entity_mut(sender).insert(run);
    game.app.update();
    let request = |account| axum::Json(serde_json::from_value(serde_json::json!({
        "owner": account, "character": id, "session": "test-session",
        "send":{"channel":"Global","text":"hello","recipient":"","sequence":1}
    })).unwrap());
    assert!(web::endpoint(request(owner + 1)).await.is_err());
    assert!(web::endpoint(request(owner)).await.is_ok());
    std::thread::sleep(Duration::from_millis(300));
    game.app.update();
    assert!(web::endpoint(request(owner)).await.is_err());
    assert_eq!(game.heard(1)[0].message, "hello");
    assert_eq!((game.left(0, 20), game.left(0, 21)), (1, 2));
}

#[test]
fn relay_gets_one_accepted_scroll_regardless_of_audience_and_no_refused_lines() {
    use crate::game::community::Broadcasts;
    let mut game = game(2);
    game.app.init_resource::<Broadcasts>();
    assert!(game.say(0, "").is_err());
    assert_eq!(game.say(0, "Greetings"), Ok(1));
    assert_eq!(game.app.world().resource::<Broadcasts>().queued(), &[(Some("P1".into()), "Greetings".into())]);
}

#[test]
fn one_scroll_reaches_every_player_who_is_in_the_world() {
    let mut game = game(2);
    let sender = game.people[0].0;
    game.app.world_mut().write_message(PlayerInputEvent::new(
        sender,
        ItemUseRequest { slot: 20, type_id: SCROLL.to_packed_le_bytes(), extra: body(0, "hi\nall 안녕") },
    ));
    game.app.update();
    for i in 0..3 {
        let lines = game.heard(i);
        assert_eq!(lines.len(), 1, "player {i}");
        assert!(matches!(&lines[0].source, ChatSource::Global { sender } if sender == "P1"));
        assert_eq!(lines[0].message, "hi all 안녕");
    }
    assert!(game.heard(3).is_empty(), "a loading client cannot read it");
    assert_eq!((game.left(0, 20), game.left(0, 21)), (1, 2));
    assert_eq!(game.say(0, "last"), Ok(0));
    assert_eq!(game.left(0, 20), 0);
}

#[test]
fn a_vip_scroll_works_too() {
    let mut game = game(1);
    assert_eq!(game.use_item(0, 21, VIP_SCROLL, body(0, "hi")), Ok(0));
    assert!(matches!(&game.heard(1)[0].source, ChatSource::Global { sender } if sender == "P1"));
}

#[test]
fn a_refused_line_keeps_the_scroll() {
    let mut game = game(9);
    let long = "x".repeat(TEXT_LIMIT + 1);
    for text in ["", "  ", "\r\n", &long] {
        assert_eq!(game.say(0, text), Err(BAD_TEXT), "{text:?}");
    }
    let short_count = [&body(0, "hello")[..5], &[0, 200, 0, b'x']].map(<[u8]>::to_vec);
    let trailing = [body(0, "hello"), vec![0]].concat();
    for extra in [vec![], vec![0], vec![0, 1, 0, 0xff], body(4, "hi"), trailing].into_iter().chain(short_count) {
        assert_eq!(game.use_item(0, 20, SCROLL, extra.clone()), Err(BAD_TEXT), "{extra:?}");
    }
    assert_eq!(game.use_item(0, 20, VIP_SCROLL, body(0, "hi")), Err(INVALID_ITEM));
    game.app.world_mut().get_mut::<PlayerInventory>(game.people[0].0).unwrap().quest_pending = true;
    assert_eq!(game.say(0, "hi"), Err(BUSY));
    game.app.world_mut().get_mut::<PlayerInventory>(game.people[0].0).unwrap().quest_pending = false;
    game.app.world_mut().get_mut::<Health>(game.people[0].0).unwrap().reduce(1000);
    assert_eq!(game.say(0, "hi"), Err(DEAD));
    assert_eq!((game.left(0, 20), game.left(0, 21)), (9, 9));
    assert!(game.heard(1).is_empty());
    assert_eq!(game.say(1, &"가".repeat(TEXT_LIMIT)), Ok(8), "the limit counts characters");
}

#[test]
fn the_rate_is_limited_for_each_player() {
    let mut game = game(20);
    let results: Vec<_> = (0..8).map(|_| game.say(0, "hi").is_ok()).collect();
    assert_eq!(results, [vec![true; 6], vec![false; 2]].concat());
    assert_eq!(game.say(0, "hi"), Err(TOO_SOON));
    assert_eq!(game.left(0, 20), 14);
    assert_eq!(game.say(1, "hi"), Ok(19));
    game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(1));
    assert_eq!(game.say(0, "hi"), Ok(13));
}

#[test]
fn a_linked_item_arrives_before_the_line() {
    let mut game = game(3);
    let sender = game.people[0].0;
    let world = game.app.world_mut();
    world.write_message(PlayerInputEvent::new(sender, ItemLinkCreate { slot: 22, name: "Thing".into() }));
    game.app.update();
    let Some(ItemLinkCreated::Success { link, .. }) = received(&game.people[0].1).pop() else { panic!("no link") };
    let text = format!("{} \u{2}{link}\u{3}", "x".repeat(TEXT_LIMIT - 1));
    let announce = ItemLinkAnnounce { target: ChatTarget::Global, recipient: None, links: vec![link] };
    game.app.world_mut().write_message(PlayerInputEvent::new(sender, announce));
    assert_eq!(game.use_item(0, 20, SCROLL, body(1, &text)), Ok(2));
    let first = game.people[1].1.sent().unwrap().into_packet::<LinkedItems>().unwrap();
    assert!(matches!(first, LinkedItems::Success { items } if items.len() == 1 && items[0].link == link));
    assert_eq!(game.heard(1)[0].message, text);
    // Without an announcement the mark is only text.
    assert_eq!(game.use_item(0, 20, SCROLL, body(1, &format!("\u{2}{link}\u{3}"))), Ok(1));
    assert_eq!(game.heard(1)[0].message, link.to_string());
}

#[test]
fn the_chat_request_itself_cannot_name_the_channel() {
    use crate::comp::visibility::Visibility;
    use crate::comp::GameEntity;
    let mut game = game(3);
    let sender = game.people[0].0;
    game.app.world_mut().entity_mut(sender).insert((GameEntity { unique_id: 1, ref_id: 1907 }, Visibility::with_radius(9.0)));
    let chat = ChatMessage {
        target: ChatTarget::Global,
        index: 0,
        contains_link: false,
        unknown: 0,
        recipient: None,
        message: "free".into(),
    };
    game.app.world_mut().write_message(PlayerInputEvent::new(sender, chat));
    game.app.update();
    assert!((0..3).all(|i| game.heard(i).is_empty()));
    assert_eq!(game.left(0, 20), 3);
}
