use super::balloon::{step, Balloon, Step};
use super::claims::Claim;
use super::config::EventsConfig;
use super::doors::{host, Doors};
use super::rewards::{Items, Reward, Rewards};
use super::schedule::Schedule;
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
use silkroad_game_base::{Heading, Item, LocalPosition};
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
fn a_pump_grows_bursts_or_reaches_the_top() {
    let settings = EventsConfig::default().balloon;
    let pump = |level, roll| step(&settings, level, BalloonRequest::Pump, roll);
    assert_eq!(pump(1, 0.0), Step::Grown(2));
    assert_eq!(pump(1, 0.89), Step::Grown(2));
    let burst = |level| Step::Over { gift: None, reply: BalloonReply::Pump(PumpResult::Failed(PumpError::Burst { level })) };
    assert_eq!(pump(1, 0.9), burst(1));
    assert_eq!(pump(5, 0.5), burst(5));
    let top = BalloonReply::Pump(PumpResult::Grown { level: 6, points: Some(10) });
    assert_eq!(pump(5, 0.49), Step::Over { gift: Some(6), reply: top });
    let tack = Step::Over { gift: Some(4), reply: BalloonReply::Tack(TackResult::Done) };
    assert_eq!(step(&settings, 4, BalloonRequest::Tack, 0.99), tack);

    // A chance of 0 never succeeds and a chance of 1 always does.
    let mut settings = settings;
    settings.chances = vec![0.0, 1.0, 1.0, 1.0, 1.0];
    assert_eq!(step(&settings, 1, BalloonRequest::Pump, 0.0), burst(1));
    assert_eq!(step(&settings, 2, BalloonRequest::Pump, 0.999), Step::Grown(3));
}

#[test]
fn the_end_of_a_balloon_takes_its_item_and_gives_one_gift() {
    let mut settings = EventsConfig::default().balloon;
    settings.rewards = vec![Rewards::new(vec![Reward::item("POTION", 5, 1.0)]); 6];
    // The place of the balloon is free for the gift, so a full bag is no problem.
    let live = full(rainbow());
    let mut draft = Draft::new(&live, GoldPouch::new(7));
    balloon::finish(&settings, &mut draft, RAINBOW, Some(3), items(), &mut rand::rng()).unwrap();
    assert_eq!(held(&draft)[0], (17, 8, 5));
    assert!(matches!(draft.progress, Some(Progress::Event(_))), "the day counts it in the same transaction");
    assert_eq!(draft.debits.len(), 2, "first the empty slot, then the gift");
    // Nothing is left for a second one.
    assert!(balloon::finish(&settings, &mut draft, RAINBOW, Some(3), items(), &mut rand::rng()).is_none());

    let mut burst = Draft::new(&live, GoldPouch::new(7));
    balloon::finish(&settings, &mut burst, RAINBOW, None, items(), &mut rand::rng()).unwrap();
    assert_eq!((held(&burst).len(), burst.gold.amount()), (27, 7));

    let sold = bag(&[(20, ticket(8, "POTION", 1))]);
    let mut draft = Draft::new(&sold, GoldPouch::new(0));
    assert!(balloon::finish(&settings, &mut draft, RAINBOW, Some(6), items(), &mut rand::rng()).is_none());
}

#[test]
fn the_manager_gives_one_balloon_if_there_is_room() {
    let gift = || today("balloon-gift");
    let mut draft = Draft::new(&bag(&[]), GoldPouch::new(0));
    let line = balloon::hand_out(&mut draft, items(), gift(), &mut rand::rng()).unwrap();
    let held = held(&draft);
    assert!(held.len() == 1 && (RAINBOW..=38362).contains(&held[0].1));
    assert_eq!(line.ends_with("_C"), held[0].1 == 38362, "only the unicorn has its own line");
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
fn a_closed_event_has_no_door_and_no_flag() {
    let mut settings = GameConfig::default();
    let morning = at("2026-12-23 10:05");
    let doors = Doors::at(&settings, morning);
    assert!(doors.balloon.is_some() && doors.draw.is_none());
    assert!(Doors::at(&settings, at("2026-12-23 10:10")).balloon.is_none());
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
                (talk::open, talk::choose, balloon::announce, balloon::summon, balloon::press, balloon::settle, draw::enter)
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
        type_id[0] |= 1; // The low four bits are flags of the item.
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
    assert_eq!(refusal(&|fair, _| *fair.app.world_mut().resource_mut::<Doors>() = Doors::default()), 0x190b);
    assert_eq!(refusal(&|fair, owner| {
        fair.app.world_mut().entity_mut(owner).remove::<Claims>();
    }), 0x190b);
    assert_eq!(refusal(&|fair, owner| {
        let mut claims = fair.app.world_mut().get_mut::<Claims>(owner).unwrap();
        let settings = EventsConfig::default().balloon;
        for _ in 0..settings.daily_limit {
            claims.record(balloon::finished_today(&settings));
        }
    }), 0x190b);
    assert_eq!(refusal(&|fair, owner| {
        fair.app.world_mut().entity_mut(owner).insert(Balloon::new(RAINBOW));
    }), 0x190b);
    assert_eq!(refusal(&|fair, owner| *fair.app.world_mut().get_mut::<Health>(owner).unwrap() = Health::new(0)), 0x181e);
}

#[test]
fn everyone_hears_the_start_and_the_end() {
    let mut fair = Fair::new(Host::CarnivalManager, certain());
    let (_, peer) = fair.join(5, &[]);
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
    assert_eq!(page[0].choices.as_ref().unwrap().text_keys.len(), 2);

    // A second balloon in the same opening is refused.
    let opening = fair.app.world().resource::<Doors>().balloon.unwrap();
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
