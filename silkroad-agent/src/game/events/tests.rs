use super::balloon::{step, Balloon, Step};
use super::claims::Claim;
use super::config::EventsConfig;
use super::doors::{host, Doors};
use super::rewards::{Items, Reward, Rewards};
use super::talk::Topic;
use super::*;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity};
use crate::config::SystemsConfig;
use crate::ext::DbPool;
use crate::game::inventory::checkout::Progress;
use crate::game::spend_item::{bag, ticket};
use crate::persistence::ProgressionWrites;
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use chrono::NaiveDateTime;
use silkroad_data::DataMap;
use silkroad_game_base::{ChangeTracked, Heading, Item, LocalPosition};
use silkroad_protocol::balloon::{BalloonLevel, BalloonNotice, BalloonSummoned, PumpError, PumpResult, TackResult};
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::quest::{QuestDialogue, QuestDialogueSelection};
use skrillax_server::{Connection, DetachedPeer};
use silkroad_protocol::world::{NpcTalkRequest, NPC_OPTION_TALK_START};

const RAINBOW: u32 = 38358;
const TOKEN: u32 = 3657;

pub(super) fn items() -> Items {
    let single = |id, code: &str| {
        let mut item = ticket(id, code, 1).reference.clone();
        item.max_stack_size = 1;
        item
    };
    Box::leak(Box::new(DataMap::new(vec![
        single(RAINBOW, "ITEM_ETC_E101216_BALLOON_RAINBOW"),
        single(38359, "ITEM_ETC_E101216_BALLOON_TREASUREBOX"),
        single(38360, "ITEM_ETC_E101216_BALLOON_UFO"),
        single(38361, "ITEM_ETC_E101216_BALLOON_POTION"),
        single(38362, "ITEM_ETC_E101216_BALLOON_UNICORN"),
        ticket(TOKEN, "TOKEN", 1).reference.clone(),
        ticket(8, "POTION", 1).reference.clone(),
    ])))
}

fn at(text: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap()
}

fn today(event: &str) -> Claim {
    Claim::daily(event, 3, at("2026-12-23 12:00"))
}

fn rainbow() -> Item {
    ticket(RAINBOW, "ITEM_ETC_E101216_BALLOON_RAINBOW", 1)
}

/// The bag as the client shows it: slot, item and amount.
fn held(draft: &Draft) -> Vec<(u8, u32, u16)> {
    let mut held: Vec<_> =
        draft.inventory.items().map(|(slot, item)| (slot.as_raw(), item.reference.common.ref_id, item.stack_size())).collect();
    held.sort();
    held
}

fn full(first: Item) -> PlayerInventory {
    let mut stacks = vec![(17, first)];
    stacks.extend((18..45).map(|slot| (slot, ticket(9, "OTHER", 10))));
    bag(&stacks)
}

#[test]
fn socks_spend_one_item_and_only_commit_a_complete_exchange() {
    use silkroad_protocol::christmas::SockReply;
    let gift = Reward::item("POTION", 1, 1.0);
    let sock = |n| ticket(3657, christmas::SOCK, n);
    let live = full(sock(1));
    let mut draft = Draft::new(&live, GoldPouch::new(10));
    christmas::plan(&mut draft, &gift, items()).unwrap();
    assert_eq!(held(&draft)[0], (17, 8, 1));
    assert_eq!(draft.debits.len(), 2);
    assert_eq!(christmas::plan(&mut draft, &gift, items()), Err(SockReply::Failure(3)));
    let live = full(sock(2));
    let mut draft = Draft::new(&live, GoldPouch::new(10));
    assert_eq!(christmas::plan(&mut draft, &gift, items()), Err(SockReply::Failure(4)));
    assert_eq!(held(&Draft::new(&live, GoldPouch::new(10)))[0], (17, 3657, 2));
    let mut draft = Draft::new(&live, GoldPouch::new(10));
    christmas::plan(&mut draft, &Reward::gold(20, 1.0), items()).unwrap();
    assert_eq!(held(&draft)[0], (17, 3657, 1));
    assert_eq!(draft.gold.amount(), 30);
    let mask = christmas::menu(5, true);
    // The fortress manager bit (0x15) is independent of the socks entry (0x15).
    assert_eq!(mask, 5 | (1 << 0x11));
    assert_eq!(christmas::menu(mask, false), 5);
    assert_eq!(christmas::menu(mask | (1 << 0x15), false), 5 | (1 << 0x15));
    assert!(!Doors::at(&GameConfig::default(), at("2026-12-25 12:00")).socks);
}

fn sock_fair() -> Fair {
    use crate::comp::npc::{NpcMenu, NPC};
    use silkroad_protocol::christmas::SockRequest;
    let mut settings = GameConfig::default();
    let day = schedule::now().date();
    let source = format!(
        "[christmas-socks]\nschedule = [{{first-date = \"{day}\", last-date = \"{day}\"}}]\ngifts = [{{gold = 1}}]"
    );
    settings.events = ::config::Config::builder()
        .add_source(::config::File::from_str(&source, ::config::FileFormat::Toml))
        .build().unwrap().try_deserialize().unwrap();
    let mut fair = Fair::new(Host::SoOk, settings);
    fair.app.add_message::<PlayerInputEvent<SockRequest>>().add_systems(Update, christmas::exchange.after(checkout::finish));
    fair.app.world_mut().entity_mut(fair.npc).insert(NPC {
        raw_heading: 0, menu: NpcMenu::Standard, option_mask: christmas::menu(5, true), travel: None,
    });
    fair.app.world_mut().resource_mut::<Doors>().socks = true;
    fair
}

#[test]
fn socks_require_an_open_menu_and_a_nearby_selected_so_ok() {
    use silkroad_protocol::christmas::{SockReply, SockRequest};
    let mut fair = sock_fair();
    let (player, peer) = fair.join(5, &[]);
    fair.app.world_mut().resource_mut::<Doors>().socks = false;
    fair.send(player, SockRequest);
    assert!(got::<SockReply>(&peer).is_empty());
    fair.app.world_mut().resource_mut::<Doors>().socks = true;
    fair.send(player, SockRequest);
    assert_eq!(got::<SockReply>(&peer), [SockReply::Failure(3)]);
    fair.app.world_mut().entity_mut(player).insert(place(JANGAN + 3));
    fair.send(player, SockRequest);
    assert!(got::<SockReply>(&peer).is_empty());
    fair.app.world_mut().entity_mut(player).insert(place(JANGAN));
    fair.app.world_mut().entity_mut(fair.npc).insert(Host::CarnivalManager);
    fair.send(player, SockRequest);
    assert!(got::<SockReply>(&peer).is_empty());
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, temporary tables only"]
fn sock_checkout_pays_once_for_two_requests_and_keeps_the_saved_balance() {
    use silkroad_protocol::christmas::{SockReply, SockRequest};
    let mut fair = sock_fair();
    let pool = fair._runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            })).connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await.unwrap();
        sqlx::raw_sql("CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
            INSERT INTO characters VALUES (5,1,NULL,0);
            CREATE TEMP TABLE character_items (character_id int, slot smallint, item_obj_id int,
                upgrade_level smallint, variance bigint, amount smallint, durability int, magic bigint[],
                advanced smallint, sockets bigint[], PRIMARY KEY(character_id,slot));
            INSERT INTO character_items VALUES (5,17,3657,0,NULL,1,NULL,'{}',0,'{-1,-1,-1}');").execute(&pool).await.unwrap();
        pool
    });
    fair.app.insert_resource(DbPool::from(pool.clone()))
        .add_message::<crate::event::ClientDisconnectedEvent>()
        .add_systems(Update, checkout::finish);
    let (player, peer) = fair.join(5, &[(17, ticket(3657, christmas::SOCK, 1))]);
    fair.app.world_mut().write_message(PlayerInputEvent::new(player, SockRequest));
    fair.send(player, SockRequest);
    for _ in 0..500 {
        fair.app.update();
        if !fair.busy(player) { break; }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    assert!(!fair.busy(player));
    assert_eq!(got::<SockReply>(&peer), [SockReply::Success]);
    fair.send(player, SockRequest);
    assert_eq!(got::<SockReply>(&peer), [SockReply::Failure(3)]);
    let saved: (i64, i64) = fair._runtime.block_on(sqlx::query_as(
        "SELECT gold, (SELECT count(*) FROM character_items) FROM characters WHERE id=5"
    ).fetch_one(&pool)).unwrap();
    assert_eq!(saved, (1, 0));
}

#[test]
fn a_pump_grows_bursts_or_reaches_the_top() {
    let settings = EventsConfig::default().balloon;
    let pump = |level, roll| step(&settings, level, BalloonRequest::Pump, roll, 10);
    assert_eq!(pump(1, 0.0), Step::Grown(2));
    assert_eq!(pump(1, 0.89), Step::Grown(2));
    let burst = |level| Step::Over { gift: Some(1), reply: BalloonReply::Pump(PumpResult::Failed(PumpError::Burst { level })) };
    assert_eq!(pump(1, 0.9), burst(1));
    assert_eq!(pump(5, 0.5), burst(5));
    let top = BalloonReply::Pump(PumpResult::Grown { level: 6, points: Some(10) });
    assert_eq!(pump(5, 0.49), Step::Over { gift: Some(6), reply: top });
    let tack = Step::Over { gift: Some(4), reply: BalloonReply::Tack(TackResult::Done) };
    assert_eq!(step(&settings, 4, BalloonRequest::Tack, 0.99, 10), tack);

    // A chance of 0 never succeeds and a chance of 1 always does.
    let mut settings = settings;
    settings.chances = vec![0.0, 1.0, 1.0, 1.0, 1.0];
    assert_eq!(step(&settings, 1, BalloonRequest::Pump, 0.0, 10), burst(1));
    assert_eq!(step(&settings, 2, BalloonRequest::Pump, 0.999, 10), Step::Grown(3));
}

#[test]
fn the_end_of_a_balloon_takes_its_item_and_gives_one_gift() {
    let mut settings = EventsConfig::default().balloon;
    settings.rewards = vec![Rewards::new(vec![Reward::item("POTION", 5, 1.0)]); 6];
    // The place of the balloon is free for the gift, so a full bag is no problem.
    let live = full(rainbow());
    let mut draft = Draft::new(&live, GoldPouch::new(7));
    balloon::finish(&settings, &mut draft, &Balloon::new(RAINBOW, 17), Some(3), items(), &mut rand::rng()).unwrap();
    assert_eq!(held(&draft)[0], (17, 8, 5));
    assert!(matches!(draft.progress, Some(Progress::Event(_))), "the day counts it in the same transaction");
    assert_eq!(draft.debits.len(), 2, "first the empty slot, then the gift");
    // Nothing is left for a second one.
    assert!(balloon::finish(&settings, &mut draft, &Balloon::new(RAINBOW, 17), Some(3), items(), &mut rand::rng()).is_none());

    let mut burst = Draft::new(&live, GoldPouch::new(7));
    balloon::finish(&settings, &mut burst, &Balloon::new(RAINBOW, 17), Some(1), items(), &mut rand::rng()).unwrap();
    assert_eq!(held(&burst)[0], (17, 8, 5));

    let sold = bag(&[(20, ticket(8, "POTION", 1))]);
    let mut draft = Draft::new(&sold, GoldPouch::new(0));
    assert!(balloon::finish(&settings, &mut draft, &Balloon::new(RAINBOW, 17), Some(6), items(), &mut rand::rng()).is_none());
}

#[test]
fn finishing_the_second_identical_balloon_never_spends_the_first() {
    let live = bag(&[(17, rainbow()), (18, rainbow())]);
    let mut draft = Draft::new(&live, GoldPouch::new(0));
    let active = Balloon::new(RAINBOW, 18);
    let settings = EventsConfig::default().balloon;
    balloon::finish(&settings, &mut draft, &active, Some(1), items(), &mut rand::rng()).unwrap();
    assert_eq!(held(&draft), [(17, RAINBOW, 1)]);
    assert!(balloon::finish(&settings, &mut draft, &active, Some(1), items(), &mut rand::rng()).is_none());
}

#[test]
fn the_manager_gives_two_balloons_if_there_is_room() {
    let gift = || today("balloon-gift");
    let mut draft = Draft::new(&bag(&[]), GoldPouch::new(0));
    let line = balloon::hand_out(&mut draft, items(), gift(), &mut rand::rng()).unwrap();
    let held = held(&draft);
    assert!(held.len() == 2 && held.iter().all(|slot| (RAINBOW..38362).contains(&slot.1)));
    assert!(line.ends_with("_C_1"));
    assert_eq!(draft.inventory.changes().len(), 2, "both gifts must reach checkout");
    assert_eq!(draft.progress, Some(Progress::Event(gift())));
    let mut draft = Draft::new(&full(ticket(9, "OTHER", 10)), GoldPouch::new(0));
    assert!(balloon::hand_out(&mut draft, items(), gift(), &mut rand::rng()).is_none());
}

fn offers(chance: f64) -> EventsConfig {
    let text = format!(
        "prize-draw.schedule = [{{ from = \"00:00\", to = \"24:00\" }}]
         [[prize-draw.offers]]
         id = 4
         min-level = 10
         max-level = 20
         daily-limit = 3
         costs = [{{ item = \"POTION\", amount = 3 }}, {{ item = \"{}\", amount = 1 }}]
         prize = {{ item = \"ITEM_ETC_E101216_BALLOON_UFO\", chance = {chance:?} }}",
        "TOKEN"
    );
    let source = ::config::File::from_str(&text, ::config::FileFormat::Toml);
    ::config::Config::builder().add_source(source).build().unwrap().try_deserialize().unwrap()
}

#[test]
fn an_entry_takes_all_costs_and_gives_the_prize_only_to_a_winner() {
    let live = bag(&[(20, ticket(8, "POTION", 2)), (25, ticket(8, "POTION", 2)), (30, ticket(TOKEN, "TOKEN", 1))]);
    let enter = |live: &PlayerInventory, chance, level| {
        let events = offers(chance);
        let mut draft = Draft::new(live, GoldPouch::new(0));
        draw::plan(&events.prize_draw.offers[0], &mut draft, today("draw"), level, items(), &mut rand::rng())
            .map(|won| (won, held(&draft)))
    };
    assert_eq!(enter(&live, 1.0, 10), Ok((true, vec![(17, 38360, 1), (25, 8, 1)])));
    assert_eq!(enter(&live, 1e-300, 20), Ok((false, vec![(25, 8, 1)])));
    assert_eq!(enter(&live, 1.0, 9), Err(PrizeResult::NotAllowed));
    assert_eq!(enter(&live, 1.0, 21), Err(PrizeResult::NotAllowed));
    let few = bag(&[(20, ticket(8, "POTION", 2)), (30, ticket(TOKEN, "TOKEN", 1))]);
    assert_eq!(enter(&few, 1.0, 10), Err(PrizeResult::NotAllowed));
    let mut stacks: Vec<_> = (19..45).map(|slot| (slot, ticket(9, "OTHER", 10))).collect();
    stacks.extend([(17, ticket(8, "POTION", 10)), (18, ticket(TOKEN, "TOKEN", 5))]);
    // The refusal comes before the roll, so it does not depend on the result.
    assert_eq!(enter(&bag(&stacks), 1e-300, 10), Err(PrizeResult::BagFull));
}

#[test]
fn managed_carnival_ends_at_midnight_and_stays_closed() {
    let mut settings = GameConfig::default();
    settings.systems.balloon_event = true;
    let end = at("2026-12-28 00:00");
    let ms = end.and_local_timezone(chrono::Local).single().unwrap().timestamp_millis();
    let plan = serde_json::json!({"enabled":true,"start":ms-86_400_000,"end":ms});
    let managed = Some(serde_json::from_value(plan.clone()).unwrap());
    let run = |offset| Doors::scheduled(&settings, end + chrono::Duration::milliseconds(offset), managed, ms + offset);
    assert!(run(-86_400_001).balloon.is_none());
    assert!(run(-86_400_000).balloon.is_some());
    assert!(run(-600_001).giveaway.is_none());
    assert_eq!(run(-600_000).giveaway.unwrap().end, end);
    assert!(run(-1).topic(Host::CarnivalManager).is_some());
    for offset in [0, 1, 86_399_999, 86_400_000] {
        let closed = run(offset);
        assert!(closed.topic(Host::CarnivalManager).is_none());
        assert!(closed.giveaway.is_none());
    }
    assert!(Doors::at(&settings, end).balloon.is_some());
    assert!(Doors::scheduled(&settings, end, Some(Default::default()), ms).balloon.is_none());
}

#[test]
fn a_closed_event_has_no_door_and_no_flag() {
    let mut settings = GameConfig::default();
    let morning = at("2026-12-23 10:05");
    let doors = Doors::at(&settings, morning);
    assert!(doors.balloon.is_some() && doors.draw.is_none());
    assert!(doors.giveaway.is_none());
    assert!(Doors::at(&settings, at("2026-12-23 10:49")).giveaway.is_none());
    assert!(Doors::at(&settings, at("2026-12-23 10:50")).giveaway.is_some());
    assert!(Doors::at(&settings, at("2026-12-23 11:00")).giveaway.is_none());
    assert_eq!(client_flags(&settings), 4);
    assert_eq!(doors.topic(Host::CarnivalManager), Some(Topic::Balloon));
    assert_eq!(doors.topic(Host::SoOk), None);

    settings.events.prize_draw = offers(0.5).prize_draw;
    let doors = Doors::at(&settings, morning);
    assert!(doors.draw.is_some());
    assert_eq!(client_flags(&settings), 0x44);

    settings.systems = SystemsConfig::NONE;
    assert_eq!(Doors::at(&settings, morning), Doors::default());
    assert_eq!(client_flags(&settings), 0);
    assert_eq!(host("NPC_CH_EVENT_KISAENG1"), Some(Host::SoOk));
    assert_eq!(host("NPC_CH_EVENT_KISAENG2"), None);
}

const NPC_ID: u32 = 900;
const JANGAN: u16 = 25000;

fn place(region: u16) -> Position {
    Position::new(LocalPosition(region.into(), cgmath::Vector3::new(500.0, 0.0, 500.0)).to_global(), Heading::from(0u16))
}

struct Fair {
    app: App,
    npc: Entity,
    _runtime: std::sync::Arc<tokio::runtime::Runtime>,
}

impl Fair {
    fn new(host: Host, settings: GameConfig) -> Self {
        let runtime = std::sync::Arc::new(tokio::runtime::Runtime::new().unwrap());
        let _inside = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        drop(_inside);
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<EntityLookup>()
            .init_resource::<checkout::Pending>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<crate::persistence::VitalWrites>()
            .init_resource::<balloon::Scores>()
            .insert_resource(Doors::at(&settings, at("2026-12-23 10:05")))
            .insert_resource(settings)
            .insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource(DbPool::from(pool))
            .add_message::<PlayerInputEvent<NpcTalkRequest>>()
            .add_message::<PlayerInputEvent<QuestDialogueSelection>>()
            .add_message::<PlayerInputEvent<ItemUseRequest>>()
            .add_message::<PlayerInputEvent<BalloonRequest>>()
            .add_message::<PlayerInputEvent<EnterPrizeDraw>>()
            .add_systems(
                Update,
                (crate::game::last_page::dismiss, talk::open, talk::choose, balloon::announce, balloon::summon, balloon::press, balloon::settle, draw::enter)
                    .chain(),
            )
            .add_systems(PostUpdate, balloon::show);
        let npc = app.world_mut().spawn((host, place(JANGAN))).id();
        let topic = app.world().resource::<Doors>().topic(host);
        if let Some(topic) = topic {
            app.world_mut().entity_mut(npc).insert(HoldsEvent(topic));
        }
        app.world_mut().resource_mut::<EntityLookup>().add_entity(NPC_ID, npc);
        Self { app, npc, _runtime: runtime }
    }

    fn join(&mut self, id: u32, items: &[(u8, Item)]) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("Player{id}"));
        player.character.id = id;
        player.character.state = SpawningState::Finished;
        let parts = (
            Client(connection), player, place(JANGAN), bag(items), GoldPouch::new(0), Health::new(100), Leveled::new(15, 15),
            Target::for_test(self.npc), Claims::default(), Visibility::with_radius(500.0), GameEntity { ref_id: 1907, unique_id: id },
        );
        (self.app.world_mut().spawn(parts).id(), peer)
    }

    fn send<T: Send + Sync + 'static>(&mut self, player: Entity, input: T) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    fn talk(&mut self, player: Entity) {
        self.send(player, NpcTalkRequest { unique_id: NPC_ID, option: NPC_OPTION_TALK_START });
    }

    fn summon(&mut self, player: Entity) {
        let mut type_id = rainbow().reference.common.type_id.to_packed_le_bytes();
        // Flags of the item, as the client sends them.
        type_id[0] |= 0x0c;
        self.send(player, ItemUseRequest { slot: 20, type_id, extra: vec![] });
    }

    fn busy(&self, player: Entity) -> bool {
        self.app.world().get::<PlayerInventory>(player).unwrap().busy()
    }
}

/// Everything of one kind that the client got. The rest is dropped.
fn got<T: Clone + 'static>(peer: &DetachedPeer) -> Vec<T> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.as_packet::<T>().map(|packet| (*packet).clone())).collect()
}

fn certain() -> GameConfig {
    let mut settings = GameConfig::default();
    settings.events.balloon.chances = vec![1.0; 5];
    settings.events.balloon.rewards = vec![Rewards::new(vec![Reward::gold(5, 1.0)]); 6];
    settings
}

#[test]
fn the_balloon_grows_and_the_players_around_see_it() {
    let mut fair = Fair::new(Host::CarnivalManager, certain());
    let (owner, peer) = fair.join(5, &[(20, rainbow())]);
    let (viewer, other) = fair.join(6, &[]);
    fair.app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(EntityReference(owner, GameEntity { ref_id: 1907, unique_id: 5 }));
    fair.summon(owner);
    let seen = got::<BalloonSummoned>(&other);
    assert_eq!(seen, [BalloonSummoned::Other { player: 5, item: RAINBOW }]);
    assert_eq!(got::<BalloonSummoned>(&peer), [BalloonSummoned::Own { item: RAINBOW }]);

    fair.send(owner, BalloonRequest::Pump);
    assert_eq!(got::<BalloonReply>(&peer), [BalloonReply::Pump(PumpResult::Grown { level: 2, points: None })]);
    assert_eq!(got::<BalloonLevel>(&other), [BalloonLevel { player: 5, item: RAINBOW, level: 2 }]);
    // A button waits while the bag is locked, and counts once.
    fair.app.world_mut().get_mut::<PlayerInventory>(owner).unwrap().quest_pending = true;
    fair.send(owner, BalloonRequest::Pump);
    fair.send(owner, BalloonRequest::Pump);
    assert_eq!(got::<BalloonReply>(&peer), []);
    fair.app.world_mut().get_mut::<PlayerInventory>(owner).unwrap().quest_pending = false;
    fair.app.update();
    fair.app.update();
    assert_eq!(got::<BalloonReply>(&peer).len(), 1);
    assert_eq!(balloon::level_of(fair.app.world().get::<Balloon>(owner).unwrap()), (3, false));

    // Loading another place ends it without any cost.
    fair.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Loading;
    fair.app.update();
    assert!(fair.app.world().get::<Balloon>(owner).is_none());
    assert_eq!(fair.app.world().get::<PlayerInventory>(owner).unwrap().items().count(), 1);
    // Without a balloon the buttons do nothing.
    fair.send(owner, BalloonRequest::Tack);
    assert!(!fair.busy(owner));
}

#[test]
fn the_top_level_closes_the_window_and_gives_one_gift() {
    let mut fair = Fair::new(Host::CarnivalManager, certain());
    let stack = |amount| ticket(38359, "ITEM_ETC_E101216_BALLOON_TREASUREBOX", amount);
    let (owner, peer) = fair.join(5, &[(20, stack(3))]);
    let (viewer, other) = fair.join(6, &[]);
    let seen = EntityReference(owner, GameEntity { ref_id: 1907, unique_id: 5 });
    fair.app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(seen);
    fair.summon(owner);
    let answer = got::<ItemUseResponse>(&peer);
    assert!(matches!(answer[..], [ItemUseResponse::Success { slot: 20, remaining_amount: 3, .. }]), "{answer:?}");
    for _ in 0..5 {
        fair.send(owner, BalloonRequest::Pump);
    }
    assert!(fair.busy(owner), "the gift is being stored");
    let levels: Vec<_> = got::<BalloonLevel>(&other).iter().map(|update| update.level).collect();
    assert_eq!(levels, [2, 3, 4, 5, 0], "the others lose the model");
    assert_eq!(got::<BalloonReply>(&peer).len(), 4, "level 6 waits for the commit");
    fair.send(owner, BalloonRequest::Tack);
    assert_eq!(got::<BalloonReply>(&peer), []);
    assert!(fair.app.world().get::<Balloon>(owner).is_none());

    // What the commit sends: the level and the points, then the end.
    let top = BalloonReply::Pump(PumpResult::Grown { level: 6, points: Some(10) });
    let client = fair.app.world().get::<Client>(owner).unwrap();
    Reply::Settled(top).send(client);
    assert_eq!(got::<BalloonReply>(&peer), [top, BalloonReply::Tack(TackResult::Done)]);
    let done = BalloonReply::Tack(TackResult::Done);
    Reply::Settled(done).send(client);
    assert_eq!(got::<BalloonReply>(&peer), [done], "a tack closes the window by itself");
    let burst = BalloonReply::Pump(PumpResult::Failed(PumpError::Burst { level: 3 }));
    Reply::Settled(burst).send(client);
    assert_eq!(got::<BalloonReply>(&peer), [burst]);
}

#[test]
fn a_balloon_ends_without_its_item_and_its_end_is_stored_once() {
    let mut fair = Fair::new(Host::CarnivalManager, certain());
    let (owner, peer) = fair.join(5, &[(20, rainbow())]);
    fair.summon(owner);
    got::<ItemUseResponse>(&peer);
    {
        let mut bag = fair.app.world_mut().get_mut::<PlayerInventory>(owner).unwrap();
        let slot = bag.slot_from_raw(20).unwrap();
        bag.remove_from_slot(slot);
    }
    fair.send(owner, BalloonRequest::Pump);
    assert_eq!(got::<BalloonReply>(&peer), [balloon::PUMP_FAILED], "no risk without the item");
    assert!(fair.app.world().get::<Balloon>(owner).is_none());

    let (owner, peer) = fair.join(6, &[(20, rainbow())]);
    fair.summon(owner);
    got::<ItemUseResponse>(&peer);
    fair.send(owner, BalloonRequest::Tack);
    assert!(fair.busy(owner), "the bag is locked until the change is stored");
    fair.send(owner, BalloonRequest::Tack);
    fair.summon(owner);
    assert!(fair.app.world().get::<Balloon>(owner).is_none());
    assert_eq!(got::<BalloonReply>(&peer), [], "nothing is shown before the commit");
}

#[test]
fn a_balloon_needs_its_town_its_time_and_a_free_day() {
    let refusal = |change: &dyn Fn(&mut Fair, Entity)| {
        let mut fair = Fair::new(Host::CarnivalManager, certain());
        let (owner, peer) = fair.join(5, &[(20, rainbow())]);
        change(&mut fair, owner);
        fair.summon(owner);
        match got::<ItemUseResponse>(&peer).as_slice() {
            [ItemUseResponse::Failure { error_code }] => *error_code,
            other => panic!("{other:?}"),
        }
    };
    let set = |region| move |fair: &mut Fair, owner: Entity| *fair.app.world_mut().get_mut::<Position>(owner).unwrap() = place(region);
    assert_eq!(refusal(&set(23687)), 0x1905, "Hotan has no balloons");
    assert_eq!(refusal(&|fair, owner| {
        let mut status = crate::comp::status::ActiveStatusEffects::default();
        status.frenzy_until = Some(std::time::Duration::from_secs(60));
        fair.app.world_mut().entity_mut(owner).insert(status);
    }), 0x190b, "no inflation in Berserker mode");
    assert_eq!(refusal(&|fair, _| *fair.app.world_mut().resource_mut::<Doors>() = Doors::default()), 0x190b);
    assert_eq!(refusal(&|fair, owner| {
        fair.app.world_mut().entity_mut(owner).remove::<Claims>();
    }), 0x190b);
    assert_eq!(refusal(&|fair, owner| {
        fair.app.world_mut().resource_mut::<GameConfig>().events.balloon.daily_limit = 2;
        let settings = fair.app.world().resource::<GameConfig>().events.balloon.clone();
        let mut claims = fair.app.world_mut().get_mut::<Claims>(owner).unwrap();
        for _ in 0..settings.daily_limit {
            claims.record(balloon::finished_today(&settings));
        }
    }), 0x190b);
    assert_eq!(refusal(&|fair, owner| {
        fair.app.world_mut().entity_mut(owner).insert(Balloon::new(RAINBOW, 17));
    }), 0x190b);
    assert_eq!(refusal(&|fair, owner| *fair.app.world_mut().get_mut::<Health>(owner).unwrap() = Health::new(0)), 0x181e);
}

#[test]
fn everyone_hears_the_start_and_the_end() {
    let mut fair = Fair::new(Host::CarnivalManager, certain());
    let (_, peer) = fair.join(5, &[]);
    fair.app.update();
    assert!(got::<BalloonNotice>(&peer).is_empty());
    *fair.app.world_mut().resource_mut::<Doors>() = Doors::at(&certain(), at("2026-12-23 10:50"));
    fair.app.update();
    fair.app.update();
    assert_eq!(got::<BalloonNotice>(&peer), [BalloonNotice::Started]);
    *fair.app.world_mut().resource_mut::<Doors>() = Doors::default();
    fair.app.update();
    assert_eq!(got::<BalloonNotice>(&peer), [BalloonNotice::Ended]);
}

#[test]
fn a_conversation_belongs_to_the_open_event_and_its_npc() {
    let mut fair = Fair::new(Host::CarnivalManager, certain());
    let (player, peer) = fair.join(5, &[]);
    // An answer without a question.
    fair.send(player, QuestDialogueSelection { selection: 5 });
    assert_eq!(got::<QuestDialogue>(&peer), []);
    fair.talk(player);
    let page = got::<QuestDialogue>(&peer);
    assert_eq!(page[0].text_key, "SN_TALK_QEV_CH_EVENT_CLOWN_101216_A");
    assert_eq!(page[0].choices.as_ref().unwrap().text_keys.len(), 3);

    // A second balloon in the same opening is refused.
    let doors = Doors::at(&certain(), at("2026-12-23 10:50"));
    let opening = doors.giveaway.unwrap();
    *fair.app.world_mut().resource_mut::<Doors>() = doors;
    fair.app.world_mut().get_mut::<Claims>(player).unwrap().record(Claim::once(balloon::GIFT, opening));
    fair.send(player, QuestDialogueSelection { selection: 5 });
    assert_eq!(got::<QuestDialogue>(&peer)[0].text_key, "SN_TALK_QEV_CH_EVENT_CLOWN_101216_E_1");
    assert!(!fair.busy(player));
    // The page is used up.
    fair.send(player, QuestDialogueSelection { selection: 5 });
    fair.send(player, QuestDialogueSelection { selection: 5 });
    assert_eq!(got::<QuestDialogue>(&peer), []);

    // Too far away.
    *fair.app.world_mut().get_mut::<Position>(player).unwrap() = place(23687);
    fair.talk(player);
    assert_eq!(got::<QuestDialogue>(&peer), []);
}

#[test]
fn entries_are_refused_away_from_so_ok_or_while_closed() {
    let mut fair = Fair::new(Host::SoOk, GameConfig::default());
    let (player, peer) = fair.join(5, &[(20, ticket(TOKEN, "TOKEN", 1))]);
    let entry = EnterPrizeDraw { offer: 4, button: String::new() };
    fair.send(player, entry.clone());
    assert_eq!(got::<PrizeDrawReply>(&peer), [PrizeDrawReply { offer: 4, result: PrizeResult::NotAllowed }]);

    let mut settings = GameConfig::default();
    settings.events.prize_draw = offers(1.0).prize_draw;
    let mut fair = Fair::new(Host::SoOk, settings);
    let (player, peer) = fair.join(5, &[]);
    for _ in 0..3 {
        let claim = Claim::daily("prize-draw:4", 3, schedule::now());
        fair.app.world_mut().get_mut::<Claims>(player).unwrap().record(claim);
    }
    fair.send(player, entry.clone());
    assert_eq!(got::<PrizeDrawReply>(&peer), [PrizeDrawReply { offer: 4, result: PrizeResult::NoEntriesLeft }]);
    fair.send(player, EnterPrizeDraw { offer: 5, ..entry.clone() });
    *fair.app.world_mut().get_mut::<Position>(player).unwrap() = place(23687);
    fair.send(player, entry);
    assert!(got::<PrizeDrawReply>(&peer).iter().all(|reply| reply.result == PrizeResult::NotAllowed));
    assert!(!fair.busy(player));
}

#[test]
fn the_host_talks_about_the_event_only_while_it_is_open() {
    let mut settings = GameConfig::default();
    settings.events.prize_draw = offers(0.5).prize_draw;
    let mut app = App::new();
    app.init_resource::<Time<Real>>().init_resource::<Doors>().insert_resource(settings).add_systems(Update, doors::watch);
    let npc = app.world_mut().spawn(Host::SoOk).id();
    app.update();
    assert!(app.world().get::<HoldsEvent>(npc).is_some());
    app.world_mut().resource_mut::<GameConfig>().systems.prize_draw = false;
    app.world_mut().resource_mut::<Time<Real>>().advance_by(std::time::Duration::from_secs(2));
    app.update();
    assert!(app.world().get::<HoldsEvent>(npc).is_none());
}

// Use the 1.696 quest type, not the generic ticket type used by other fixtures.
fn quest_drop(id: u32, code: &str, amount: u32) -> Item {
    let mut item = ticket(id, code, amount);
    let mut reference = item.reference.clone();
    reference.common.type_id = silkroad_definitions::TypeId(3, 3, 9, 0);
    item.reference = Box::leak(Box::new(reference));
    item
}

#[test]
fn carnival_rubber_can_be_picked_by_hand_but_other_quest_items_stay_locked() {
    use crate::agent::state::{PickingUp, PickupParameter};
    use crate::comp::drop::Drop;
    use crate::game::quest::{is_quest_item, QuestPickup};
    use silkroad_protocol::inventory::InventoryOperationResult;

    let mut fair = Fair::new(Host::CarnivalManager, certain());
    fair.app.init_resource::<crate::game::party::Parties>()
        .add_message::<QuestPickup>()
        .add_systems(Update, crate::agent::system::pickup);
    let rubber = |n| quest_drop(36260, "ITEM_ETC_E101216_RUBBER", n);
    let (owner, peer) = fair.join(5, &[(17, rubber(9))]);
    let (other, _) = fair.join(6, &[]);
    let world = fair.app.world_mut();
    let owner_ref = EntityReference(owner, *world.get::<GameEntity>(owner).unwrap());
    let drop = |item, quest_id| (Drop {
        owner: Some(owner_ref), owner_character: Some(5), item, shared_party: None,
        quest_id, trader: None, claimed: false,
    }, place(JANGAN));
    let piece = world.spawn(drop(rubber(1), None)).id();
    let unrelated = world.spawn(drop(quest_drop(77, "QUEST", 1), None)).id();
    let tracked = world.spawn(drop(rubber(1), Some(77))).id();
    let mut take = |player: Entity, target: Entity| {
        fair.app.world_mut().entity_mut(player).insert(PickingUp::new(PickupParameter { target }));
        fair.app.update();
        fair.app.world().get::<Drop>(target).is_none()
    };
    assert!(is_quest_item(&rubber(1)));
    assert!(!take(other, piece));
    assert!(!take(owner, unrelated));
    assert!(!take(owner, tracked));
    got::<InventoryOperationResult>(&peer);
    assert!(take(owner, piece));
    assert!(matches!(got::<InventoryOperationResult>(&peer).as_slice(), [InventoryOperationResult::Success(_)]));
    let live = fair.app.world().get::<PlayerInventory>(owner).unwrap();
    let mut draft = Draft::new(live, GoldPouch::new(0));
    assert_eq!(held(&draft), [(17, 36260, 10)]);
    assert!(balloon::exchange(&mut draft, items()).is_some());
    assert_eq!(held(&draft), [(17, 38362, 1)]);
}

#[tokio::test]
#[ignore = "requires 1.696 Media.pk2 and SILKROAD_TEST_DATABASE_URL, uses temporary tables"]
async fn packed_carnival_rubber_stacks_and_redeems_in_the_same_slot() -> Result<(), sqlx::Error> {
    use crate::game::alchemy::processing::output;
    use crate::game::inventory::checkout::persist_test_draft;
    let catalog = crate::world::packed_test_items();
    let piece = output(catalog, "ITEM_ETC_E101216_RUBBER").unwrap();
    assert!(crate::game::quest::is_quest_item(&piece));
    assert!(balloon::is_carnival_rubber(&piece));
    assert_eq!(piece.reference.common.ref_id, 36260);
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql("SET search_path=pg_temp,pg_catalog;
        CREATE TEMP TABLE characters(id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
        CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[], advanced smallint,
            sockets bigint[], PRIMARY KEY(character_id,slot));
        INSERT INTO characters VALUES(1,5,NULL,100)").execute(&pool).await?;
    let rows = || sqlx::query_as::<_, (i16, i32, i16)>(
        "SELECT slot,item_obj_id,amount FROM character_items ORDER BY slot").fetch_all(&pool);
    let mut live = bag(&[]);
    let mut pickup = Draft::new(&live, GoldPouch::new(100));
    for _ in 0..10 {
        assert_eq!(pickup.inventory.add_pickup(piece).unwrap().count(), 1);
    }
    persist_test_draft(&pool, &live, &mut pickup).await?;
    assert_eq!(rows().await?, [(17, 36260, 10)]);
    live.accept_merchant(pickup.inventory);
    let mut trade = Draft::new(&live, GoldPouch::new(100));
    assert!(balloon::exchange(&mut trade, catalog).is_some());
    persist_test_draft(&pool, &live, &mut trade).await?;
    assert_eq!(rows().await?, [(17, 38362, 1)]);
    Ok(())
}

#[test]
fn trade_whole_groups_across_stacks_and_preserve_the_remainder() {
    let pieces = |n| ticket(36260, "ITEM_ETC_E101216_RUBBER", n);
    let mut draft = Draft::new(&bag(&[(17, pieces(8)), (22, pieces(9)), (24, pieces(6))]), GoldPouch::new(7));
    assert!(balloon::exchange(&mut draft, items()).unwrap().ends_with("_C"));
    assert_eq!(held(&draft).iter().filter(|(_,id,_)| *id == 38362).count(), 2);
    assert!(held(&draft).contains(&(24,36260,3)));
    assert!(balloon::exchange(&mut draft, items()).is_none());
    assert!(draft.progress.is_none());
}

#[test]
fn carnival_scores_and_level_gap() {
    let settings = EventsConfig::default().balloon;
    for (code, points) in [("UNICORN",2), ("POTION",4), ("UFO",6), ("TREASUREBOX",8), ("RAINBOW",10)] {
        assert_eq!(balloon::points(&settings, &format!("ITEM_ETC_E101216_BALLOON_{code}")), Some(points));
    }
    assert!(balloon::eligible(&settings,100,91,0.09));
    assert!(!balloon::eligible(&settings,100,90,0.0));
    assert!(!balloon::eligible(&settings,100,110,0.0));
    assert!(!balloon::eligible(&settings,100,100,0.10));
}

#[test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, temporary tables only"]
fn giveaway_checkout_pump_and_score_survive_reconnect() {
    use crate::event::ClientDisconnectedEvent;
    let mut settings = certain();
    settings.events.balloon.hourly_claims = 1;
    settings.events.balloon.rewards[5] = Rewards::new(vec![Reward::item("POTION", 5, 1.0)]);
    let mut fair = Fair::new(Host::CarnivalManager, settings);
    let pool = fair._runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .after_connect(|conn, _| Box::pin(async move {
                sqlx::query("SET search_path=pg_temp,pg_catalog").execute(conn).await?;
                Ok(())
            })).connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await.unwrap();
        sqlx::raw_sql("CREATE TEMP TABLE characters (id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
            INSERT INTO characters VALUES (5,1,NULL,0),(6,1,NULL,0);
            CREATE TEMP TABLE character_items (character_id int, slot smallint, item_obj_id int,
                upgrade_level smallint, variance bigint, amount smallint, durability int, magic bigint[],
                advanced smallint, sockets bigint[], PRIMARY KEY(character_id,slot));
            CREATE TEMP TABLE character_event_claims (character_id int, event text, period timestamp, uses int,
                PRIMARY KEY(character_id,event));").execute(&pool).await.unwrap();
        pool
    });
    fair.app.insert_resource(DbPool::from(pool.clone()))
        .insert_resource(Doors::at(&certain(), at("2026-12-23 10:55")))
        .add_message::<ClientDisconnectedEvent>()
        .add_systems(Update, (checkout::finish.before(talk::open), balloon::ranking.after(balloon::announce)));
    let (owner, peer) = fair.join(5, &[]);
    let (late, other) = fair.join(6, &[]);
    let wait = |fair: &mut Fair, actor| {
        for _ in 0..500 {
            fair.app.update();
            if !fair.busy(actor) { return; }
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        panic!("checkout still locked");
    };
    for actor in [owner, late] {
        fair.talk(actor);
        fair.send(actor, QuestDialogueSelection { selection: 5 });
        wait(&mut fair, actor);
    }
    assert_eq!(got::<QuestDialogue>(&other).last().unwrap().text_key, talk::ALREADY_GIVEN);
    let bag = fair.app.world().get::<PlayerInventory>(owner).unwrap();
    assert_eq!(bag.items().count(), 2);
    let (slot, item) = bag.items().next().unwrap();
    let points = (38363 - item.reference.common.ref_id) * 2;
    let request = ItemUseRequest { slot: slot.as_raw() | 0x80, type_id: item.reference.common.type_id.to_packed_le_bytes(), extra: vec![] };
    fair.send(owner, request);
    for _ in 0..5 { fair.send(owner, BalloonRequest::Pump); }
    wait(&mut fair, owner);
    assert!(got::<BalloonNotice>(&peer).contains(&BalloonNotice::Scores { best: points, own: points }));
    assert_eq!(fair.app.world().get::<PlayerInventory>(owner).unwrap().items().count(), 2);
    let saved: (i32,i16,i64) = fair._runtime.block_on(sqlx::query_as(
        "SELECT uses,(SELECT amount FROM character_items WHERE character_id=5 AND item_obj_id=8),(SELECT count(*) FROM character_items)
         FROM character_event_claims WHERE event='balloon-score-1' AND character_id=5"
    ).fetch_one(&pool)).unwrap();
    assert_eq!(saved, (points as i32,5,2));
    // A failed pump still pays level one, merging into the existing
    // stack even when the hourly handout is over.
    *fair.app.world_mut().resource_mut::<Doors>() = Doors::at(&certain(), at("2026-12-23 11:10"));
    {
        let mut game = fair.app.world_mut().resource_mut::<GameConfig>();
        game.events.balloon.chances[0] = 0.;
        game.events.balloon.rewards[0] = Rewards::new(vec![Reward::item("POTION", 1, 1.0)]);
    }
    let bag = fair.app.world().get::<PlayerInventory>(owner).unwrap();
    let (slot, item) = bag.items().find(|(_, item)| item.reference.common.ref_id >= RAINBOW).unwrap();
    let request = ItemUseRequest { slot: slot.as_raw(), type_id: item.reference.common.type_id.to_packed_le_bytes(), extra: vec![] };
    fair.send(owner, request);
    fair.send(owner, BalloonRequest::Pump);
    wait(&mut fair, owner);
    let stacks: Vec<(i32,i16)> = fair._runtime.block_on(sqlx::query_as(
        "SELECT item_obj_id,amount FROM character_items WHERE character_id=5"
    ).fetch_all(&pool)).unwrap();
    assert_eq!(stacks, [(8,6)]);
    fair.app.world_mut().entity_mut(owner).remove::<Claims>();
    fair.app.add_systems(Update, claims::load);
    for _ in 0..500 {
        fair.app.update();
        if fair.app.world().get::<Claims>(owner).is_some() { break; }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    assert_eq!(fair.app.world().get::<Claims>(owner).unwrap().points("balloon-score-1"),points);
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses temporary tables"]
async fn jooa_claim_then_finish_persists_the_pair_and_consumes_only_one() -> Result<(), sqlx::Error> {
    use crate::game::inventory::checkout::persist_test_draft;
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    sqlx::raw_sql("SET search_path=pg_temp,pg_catalog;
        CREATE TEMP TABLE characters(id int PRIMARY KEY, user_id int, deletion_end timestamp, gold bigint);
        CREATE TEMP TABLE character_items (
            character_id int, slot smallint, item_obj_id int, upgrade_level smallint,
            variance bigint, amount smallint, durability int, magic bigint[], advanced smallint,
            sockets bigint[], PRIMARY KEY(character_id,slot));
        CREATE TEMP TABLE character_event_claims(character_id int,event varchar(64),period timestamp,
            uses int, PRIMARY KEY(character_id,event));
        INSERT INTO characters VALUES(1,5,NULL,100)").execute(&pool).await?;
    let mut live = bag(&[]);
    let mut claim = Draft::new(&live, GoldPouch::new(100));
    balloon::hand_out(&mut claim, items(), today("balloon-gift").with_stock(1), &mut rand::rng()).unwrap();
    let pair = held(&claim);
    persist_test_draft(&pool, &live, &mut claim).await?;
    let rows = || sqlx::query_as::<_, (i16, i32, i16)>(
        "SELECT slot,item_obj_id,amount FROM character_items ORDER BY slot").fetch_all(&pool);
    let saved = rows().await?;
    assert_eq!(saved, [(17, pair[0].1 as i32, 1), (18, pair[1].1 as i32, 1)]);
    live.accept_merchant(claim.inventory);

    let mut finish = Draft::new(&live, GoldPouch::new(100));
    let mut settings = EventsConfig::default().balloon;
    settings.rewards[0] = Rewards::new(vec![Reward::item("POTION", 5, 1.0)]);
    balloon::finish(&settings, &mut finish, &Balloon::new(pair[0].1, 17), Some(1), items(), &mut rand::rng()).unwrap();
    persist_test_draft(&pool, &live, &mut finish).await?;
    let result = rows().await?;
    assert_eq!(result.len(), 2);
    assert_eq!(result.iter().filter(|row| row.1 == 8 && row.2 == 5).count(), 1);
    assert_eq!(result.iter().filter(|row| row.1 == pair[1].1 as i32 && row.2 == 1).count(), 1);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_event_claims WHERE uses=1")
        .fetch_one(&pool).await?, 2);
    Ok(())
}

/// The manager still waits for an answer after its last line, the genie does not.
#[test]
fn confirm_closes_the_last_page_once() {
    use silkroad_protocol::world::UnTargetEntityResponse;
    for (host, line) in [(Host::CarnivalManager, talk::BAG_FULL), (Host::Genie, "SN_QEV_GACHA_LAMP_E")] {
        let mut fair = Fair::new(host, certain());
        let (player, peer) = fair.join(5, &[]);
        fair.app.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = host == Host::Genie;
        fair.talk(player);
        if host == Host::CarnivalManager {
            fair.app.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = true;
            fair.send(player, QuestDialogueSelection { selection: 5 });
        }
        assert_eq!(got::<QuestDialogue>(&peer).last().unwrap().text_key, line);
        fair.send(player, QuestDialogueSelection { selection: crate::game::last_page::CONFIRM });
        assert_eq!(got::<UnTargetEntityResponse>(&peer).len(), 1, "{line}");
    }
}
