use super::commands::{take_items, Change, Pending, LEAVE_FEE};
use super::store::{Actor, Outcome, Write};
use super::*;
use crate::comp::gold::GoldPouch;
use crate::comp::net::Client;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::game::companions::{tests::{item, main_bag, place}, PetKeeper};
use crate::game::exchange::Exchanges;
use crate::login::job_distribution::JobDistribution;
use crate::persistence::{HeldForReload, ProgressionWrites, VitalWrites};
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use silkroad_definitions::type_id::TypeId;
use silkroad_game_base::{Item, SpawningState};
use silkroad_protocol::jobs::{JobError, JobResponse};
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use tokio::runtime::Runtime;

const LEVELS: &str = "1\t59\t0\n2\t235\t0\n3\t529\t1\n4\t940\t2\n6\t1\t4\n";
const PROMOTIONS: &str = "1\t1\t1000\txxx\n2\t1\t5000\txxx\n2\t2\tTEST_41\t10\n3\t7\tx\txxx\n";
const NPC_UID: u32 = 700;

pub(in crate::game) fn outfit(kind: u8) -> Item {
    item(60 + u32::from(kind), TypeId(3, 1, 7, kind), 1)
}

fn slot(raw: u8) -> MainInventorySlot {
    PlayerInventory::for_test(60).slot_from_raw(raw).unwrap()
}

const SCENE: Scene = Scene { town: true, party: false, riding: false, transport: false, fought: false, now: Duration::from_secs(5000) };

pub(super) fn career(alias: Option<&str>) -> Career {
    Career { alias: alias.map(Into::into), ..Career::default() }
}

#[test]
fn an_outfit_needs_its_job_an_alias_and_a_quiet_town() {
    let bag = main_bag(&[(17, outfit(3)), (18, outfit(2)), (19, outfit(7)), (20, outfit(1)), (21, outfit(5))]);
    let known = career(Some("Al"));
    let wear = |career: &Career, job, raw, scene| career.may_dress(job, &bag, slot(raw), slot(8), scene).err();
    for (job, raw, allowed) in [(1, 17, true), (1, 19, true), (2, 18, true), (1, 18, false), (2, 17, false), (0, 17, false), (1, 20, false)] {
        assert_eq!(wear(&known, job, raw, SCENE).is_none(), allowed, "job {job}, slot {raw}");
    }
    assert!(wear(&known, 0, 21, SCENE).is_none(), "a free PvP cape is no job outfit");
    assert!(known.may_dress(0, &bag, slot(17), slot(22), SCENE).is_ok(), "bag moves are free");
    assert!(matches!(wear(&career(None), 1, 17, SCENE), Some(Error::OutfitNeedsAlias)));
    assert!(matches!(wear(&known, 1, 17, Scene { town: false, ..SCENE }), Some(Error::OutfitOnlyInTown)));
    assert!(matches!(wear(&known, 1, 17, Scene { party: true, ..SCENE }), Some(Error::OutfitInParty)));
    assert!(matches!(wear(&known, 1, 17, Scene { riding: true, ..SCENE }), Some(Error::Busy)));
    let recent = Career { undressed: Some(Duration::from_secs(4401)), ..known.clone() };
    assert!(matches!(wear(&recent, 1, 17, SCENE), Some(Error::OutfitPause)));
    let rested = Career { undressed: Some(Duration::from_secs(4400)), ..known.clone() };
    assert!(wear(&rested, 1, 17, SCENE).is_none());

    let dressed = main_bag(&[(8, outfit(3)), (17, outfit(7))]);
    assert!(matches!(known.may_dress(1, &dressed, slot(17), slot(8), SCENE), Err(Error::OutfitWorn)));
    assert!(matches!(known.may_dress(1, &dressed, slot(8), slot(17), SCENE), Err(Error::OutfitWorn)));
    assert!(recent.may_dress(1, &dressed, slot(8), slot(30), SCENE).is_ok(), "taking it off needs no pause");
    let fought = Scene { fought: true, ..SCENE };
    assert!(matches!(known.may_dress(1, &dressed, slot(8), slot(30), fought), Err(Error::OutfitAfterFight)));
    let cape = main_bag(&[(8, outfit(3)), (17, outfit(5))]);
    assert!(matches!(known.may_dress(1, &cape, slot(17), slot(8), fought), Err(Error::OutfitAfterFight)), "a cape takes it off too");
    assert!(known.may_dress(1, &dressed, slot(17), slot(30), fought).is_ok(), "bag moves are free");
    // The text forbids only taking it off.
    assert!(wear(&known, 1, 17, fought).is_none());
    let field = Scene { town: false, ..SCENE };
    assert!(matches!(known.may_dress(1, &dressed, slot(8), slot(30), field), Err(Error::OutfitOnlyInTown)));
}

#[test]
fn a_rank_follows_the_tables_one_step_at_a_time() {
    let tables = Tables::parse(LEVELS, PROMOTIONS);
    assert_eq!(tables.ranks, [0, 0, 1, 2], "nothing after a gap is used");
    assert!(tables.next(2, 0).is_none() && tables.next(0, 0).is_none() && tables.next(200, 0).is_none());
    assert_eq!(tables.next(3, 0).unwrap(), (1, &Promotion { gold: 1000, items: vec![] }));
    assert!(tables.next(3, 1).is_none());
    assert_eq!(tables.next(4, 0).unwrap().0, 1);
    assert_eq!(tables.next(4, 1).unwrap(), (2, &Promotion { gold: 5000, items: vec![("TEST_41".into(), 10)] }));
    assert_eq!(tables.promotions[&3].gold, u64::MAX, "an unknown cost is never free");

    let material = |amount| item(41, TypeId(3, 3, 11, 12), amount);
    let cost = [("TEST_41".to_owned(), 10u16)];
    assert_eq!(take_items(&main_bag(&[(17, material(4)), (18, material(9))]), &cost).unwrap().len(), 2);
    assert!(take_items(&main_bag(&[(17, material(9))]), &cost).is_none());
}

#[test]
fn job_menu_options_are_specific_to_the_npc() {
    for (code, mask) in [
        ("NPC_CH_COMMERCE1", 1 << 20 | 0x7_1000_0000_0000),
        ("NPC_AR_COMMERCE2", 1 << 19 | 0x7_1000_0000_0000),
        ("NPC_SD_M_AREA_HUNTER", 1 << 20),
        ("NPC_SD_T_AREA_THIEF", 1 << 19),
        ("NPC_TD_THIEF_BUY", 1 << 19),
        ("NPC_EU_WAREHOUSE", (1 << 0x2d) | (1 << 0x2e)),
        ("NPC_CH_SMITH", 0),
    ] {
        assert_eq!(npc_options(code), mask, "{code}");
    }
}

/// The names, numbers and items of the real game data.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn job_tables_of_the_client_data_are_complete() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    let tables = TABLES.get().unwrap();
    assert_eq!(tables.ranks.len(), 140);
    assert_eq!([39, 40, 70, 100, 120].map(|level| tables.ranks[level - 1]), [0, 1, 2, 3, 4]);
    for rank in 1..=4 {
        let promotion = &tables.promotions[&rank];
        assert!((1_000_000..=100_000_000).contains(&promotion.gold));
        for (code, _) in &promotion.items {
            assert!(crate::world::WorldData::items().find_code(code).is_some(), "{code}");
        }
    }
    for option in [HUNTER_OPTION, THIEF_OPTION] {
        let npcs = crate::world::WorldData::characters().iter().filter(|npc| npc_options(&npc.common.id) & option != 0);
        assert!(npcs.filter(|npc| npc.common.service).count() > 5);
    }
}

struct Game {
    app: App,
    runtime: Arc<Runtime>,
    npc: Entity,
}

impl Game {
    /// Real commits fail: the pool points at a closed port.
    fn new() -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let _guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(100))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .init_resource::<Pending>()
            .init_resource::<GameConfig>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<EntityLookup>()
            .init_resource::<Exchanges>()
            .init_resource::<JobDistribution>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<PlayerInputEvent<JobRequest>>()
            .add_message::<crate::game::titles::Achieved>()
            .add_systems(Update, (commands::settle, commands::requests).chain())
            .add_systems(PostUpdate, show_changed_dress);
        let npc = NPC { raw_heading: 0, menu: NpcMenu::Shop, option_mask: HUNTER_OPTION, travel: None };
        let npc = app.world_mut().spawn((npc, place(1000.0))).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(NPC_UID, npc);
        Self { app, runtime, npc }
    }

    fn join(&mut self, id: u32, items: &[(u8, Item)]) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("Player{id}"));
        player.user.id = id as i32;
        player.user.job = 1;
        player.character.id = id;
        player.character.state = SpawningState::Finished;
        let entity = self.app.world_mut().spawn((
            Client(connection),
            player,
            GameEntity { ref_id: 1907, unique_id: 5000 + id },
            Health::new(100),
            place(1000.0),
            main_bag(items),
            GoldPouch::new(LEAVE_FEE + 5),
            Visibility::with_radius(500.0),
            career(Some("Al")),
        ));
        (entity.id(), peer)
    }

    fn ask(&mut self, player: Entity, input: JobRequest) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    /// Put a change on its way as if the database had answered.
    fn answered(&mut self, player: Entity, request: JobRequest, write: Write, outcome: Outcome) {
        let world = self.app.world_mut();
        let character = world.get::<Player>(player).unwrap().character.id;
        world.get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
        let result = world.resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
            world.resource_scope(|world, mut vitals: Mut<VitalWrites>| {
                let tasks = world.resource::<TaskCreator>();
                writes.enqueue_wallet(&mut vitals, tasks, character as i32, character, async move { outcome }).unwrap()
            })
        });
        world.resource_mut::<Pending>().0.push(Change { player, character, request, write, result, outcome: None });
        for _ in 0..200 {
            self.app.update();
            if self.app.world().resource::<Pending>().0.iter().all(|change| change.outcome.is_some()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the answer never arrived");
    }

    fn get<T: Component>(&self, entity: Entity) -> &T {
        self.app.world().get(entity).unwrap()
    }
}

fn replies(peer: &DetachedPeer) -> Vec<JobResponse> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok()).collect()
}

fn alias(name: &str) -> JobRequest {
    JobRequest::SetAlias { npc: NPC_UID, alias: name.into() }
}

fn leave() -> JobRequest {
    JobRequest::Leave { npc: NPC_UID }
}

#[test]
fn consignment_clears_every_visible_stack_before_the_client_rescans() {
    use super::runs::Trade;
    use silkroad_protocol::inventory::{InventoryOperationResponseData as Reply, InventoryOperationResult as Packet};
    let mut game = Game::new();
    let (player, peer) = game.join(1, &[]);
    let request = JobRequest::Invest { npc: NPC_UID, slot: 0 };
    for (boxes, stacks) in [(1, 1), (5, 1), (7, 2), (120, 24)] {
        game.app.world_mut().get_mut::<Career>(player).unwrap().boxes = boxes;
        let write = Write::Trade(Trade::Invest(boxes));
        game.answered(player, request.clone(), write.clone(), Outcome::Refused(JobError::SettlementPending));
        assert_eq!(game.get::<Career>(player).boxes, boxes);
        assert_eq!(peer.sent().unwrap().into_packet::<JobResponse>().unwrap(),
            JobResponse::failure(&request, JobError::SettlementPending));
        assert!(peer.sent().is_none());
        game.answered(player, request.clone(), write, Outcome::Stored);
        assert_eq!(game.get::<Career>(player).boxes, 0);
        for expected in (0..stacks).rev() {
            let packet = peer.sent().unwrap().into_packet::<Packet>().unwrap();
            assert!(matches!(packet, Packet::Success(Reply::RemoveSpecialty { slot, reason: 0 }) if slot == expected));
        }
        assert_eq!(peer.sent().unwrap().into_packet::<JobResponse>().unwrap(), JobResponse::trade(&request));
        assert!(peer.sent().is_none());
    }
}

#[test]
fn only_a_finished_trade_counts_for_a_title() {
    use crate::game::{jobs::runs::Trade, titles::{catalog::Deed, Achieved}};
    let mut game = Game::new();
    let (player, _peer) = game.join(1, &[]);
    for (trade, outcome, deed) in [
        (Trade::Invest(3), Outcome::Stored, None),
        (Trade::Collect, Outcome::Refused(JobError::TradeUnfinished), None),
        (Trade::Collect, Outcome::Stored, Some(Deed::Consignment)),
        (Trade::Start(3), Outcome::Stored, None),
        (Trade::Deliver(3), Outcome::Stored, Some(Deed::TargetTrade)),
    ] {
        game.answered(player, JobRequest::SettleInvestment { npc: NPC_UID }, Write::Trade(trade), outcome);
        let mut messages = game.app.world_mut().resource_mut::<Messages<Achieved>>();
        assert_eq!(messages.drain().map(|achieved| achieved.deed).collect::<Vec<_>>(), Vec::from_iter(deed), "{trade:?}");
    }
}

#[test]
fn refused_requests_change_nothing_and_name_the_reason() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, &[]);
    let expect = |game: &mut Game, request: JobRequest, error| {
        game.ask(player, request.clone());
        assert_eq!(replies(&peer), [JobResponse::failure(&request, error)]);
        assert!(game.app.world().resource::<Pending>().0.is_empty());
        assert!(!game.get::<PlayerInventory>(player).busy());
    };
    expect(&mut game, alias("New"), JobError::InvalidOperation);
    game.app.world_mut().entity_mut(player).insert(career(None));
    for name in ["", "a b", "Al@", "TwelveLetters", "Имя", "Al\u{FFFD}"] {
        expect(&mut game, alias(name), JobError::AliasNotAllowed);
    }
    expect(&mut game, JobRequest::Leave { npc: 9 }, JobError::InvalidTarget);
    let trades = [
        (JobRequest::OpenInvestment { npc: NPC_UID }, JobError::InvestmentClosed),
        (JobRequest::Invest { npc: NPC_UID, slot: 17 }, JobError::InvestmentClosed),
        (JobRequest::SettleInvestment { npc: NPC_UID }, JobError::NothingToSettle),
        (JobRequest::StartTargetTrade { npc: NPC_UID }, JobError::NoSpecialBoxes),
        (JobRequest::FinishTargetTrade { npc: NPC_UID }, JobError::NoTargetTrade),
    ];
    for (request, _) in &trades {
        expect(&mut game, request.clone(), JobError::OutfitNeeded);
    }
    game.app.world_mut().entity_mut(player).insert(main_bag(&[(8, outfit(3))]));
    for (request, error) in &trades {
        expect(&mut game, request.clone(), *error);
    }
    game.app.world_mut().get_mut::<Career>(player).unwrap().boxes = 1;
    expect(&mut game, JobRequest::StartTargetTrade { npc: NPC_UID }, JobError::InvalidOperation);
    assert_eq!(game.get::<Career>(player).boxes, 1);
    // With the switch off nobody answers. The other requests stay.
    game.app.world_mut().resource_mut::<GameConfig>().systems.job_progress = false;
    for (request, _) in trades {
        game.ask(player, request);
        assert!(replies(&peer).is_empty());
    }
    expect(&mut game, leave(), JobError::LeaveWithOutfit);
    game.app.world_mut().entity_mut(player).insert(main_bag(&[]));
    for (goods, error) in [(false, JobError::TransportOut), (true, JobError::TradeUnfinished)] {
        let keeper = if goods { PetKeeper::loaded_for_test() } else { PetKeeper::leading_for_test() };
        game.app.world_mut().entity_mut(player).insert(keeper);
        expect(&mut game, leave(), error);
    }
    game.app.world_mut().entity_mut(player).remove::<PetKeeper>();
    *game.app.world_mut().get_mut::<GoldPouch>(player).unwrap() = GoldPouch::new(LEAVE_FEE - 1);
    expect(&mut game, leave(), JobError::NotEnoughGold);
    game.app.world_mut().entity_mut(player).insert(main_bag(&[(8, outfit(3))]));
    expect(&mut game, leave(), JobError::LeaveWithOutfit);
    expect(&mut game, alias("New"), JobError::OutfitWorn);
    game.app.world_mut().get_mut::<Player>(player).unwrap().user.job = 2;
    expect(&mut game, leave(), JobError::InvalidTarget);
    game.app.world_mut().get_mut::<Player>(player).unwrap().user.job = 0;
    expect(&mut game, leave(), JobError::NoJob);
    let npc = game.npc;
    game.app.world_mut().entity_mut(npc).insert(place(1600.0));
    expect(&mut game, leave(), JobError::TooFar);
}

#[test]
fn a_repeated_request_waits_for_the_first_and_a_failed_store_changes_nothing() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, &[]);
    game.app.world_mut().entity_mut(player).insert(career(None));
    game.ask(player, alias("New"));
    assert!(replies(&peer).is_empty(), "no answer before the store");
    assert!(game.get::<PlayerInventory>(player).busy());
    game.ask(player, leave());
    assert_eq!(replies(&peer), [JobResponse::failure(&leave(), JobError::InvalidOperation)]);
    game.app.world_mut().resource_mut::<Pending>().0.clear();
    // The first player's account queue is still trying to reach the database.
    let (player, peer) = game.join(2, &[]);
    game.answered(player, alias("New"), Write::Alias("New".into()), Outcome::Refused(JobError::AliasTaken));
    assert_eq!(replies(&peer), [JobResponse::failure(&alias("New"), JobError::AliasTaken)]);
    assert_eq!(game.get::<Career>(player).alias.as_deref(), Some("Al"));
    assert!(!game.get::<PlayerInventory>(player).busy());
}

#[test]
fn stored_changes_reach_the_player_after_loading() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, &[]);
    game.answered(player, alias("New"), Write::Alias("New".into()), Outcome::Stored);
    assert_eq!(replies(&peer), [JobResponse::alias("New".into())]);
    let write = Write::Leave { fee: LEAVE_FEE, outfits: Arc::new([]), goods: Arc::new([]) };
    game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Loading;
    game.answered(player, leave(), write, Outcome::Stored);
    assert!(replies(&peer).is_empty() && game.get::<PlayerInventory>(player).busy());
    assert_eq!(game.get::<GoldPouch>(player).amount(), LEAVE_FEE + 5);
    game.app.world_mut().get_mut::<Player>(player).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    game.app.update();
    assert_eq!(replies(&peer), [JobResponse::left()], "one answer");
    assert_eq!(game.get::<GoldPouch>(player).amount(), 5);
    assert_eq!(game.get::<Player>(player).user.job, 0);
    assert_eq!(game.get::<Career>(player).alias, None);
    assert!(!game.app.world().resource::<VitalWrites>().held(1));
}

#[test]
fn a_lost_answer_keeps_the_wallet_held_and_ends_the_session() {
    let mut game = Game::new();
    let (player, peer) = game.join(1, &[]);
    let write = Write::Leave { fee: LEAVE_FEE, outfits: Arc::new([]), goods: Arc::new([]) };
    game.answered(player, leave(), write, Outcome::Reload);
    assert!(replies(&peer).is_empty());
    assert!(game.app.world().get::<HeldForReload>(player).is_some());
    assert!(game.get::<PlayerInventory>(player).busy());
    assert!(game.app.world().resource::<VitalWrites>().held(1));
    assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
}

#[test]
fn a_new_dress_replaces_the_character_for_everybody_who_sees_it() {
    let mut game = Game::new();
    let (actor, _peer) = game.join(1, &[]);
    let (near, _near) = game.join(2, &[]);
    let (new, _new) = game.join(3, &[]);
    let known = EntityReference(actor, *game.get::<GameEntity>(actor));
    for viewer in [near, new] {
        game.app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(known);
    }
    // This one learns about the actor in the same frame.
    game.app.world_mut().get_mut::<Visibility>(new).unwrap().added_entities.push(known);
    game.app.update();
    assert!(game.get::<Visibility>(near).removed_entities.is_empty());
    game.app.world_mut().entity_mut(actor).insert(main_bag(&[(8, outfit(2))]));
    game.app.update();
    let viewer = game.get::<Visibility>(near);
    assert!(viewer.entities_in_radius.is_empty());
    assert_eq!(viewer.removed_entities.len(), 1);
    let viewer = game.get::<Visibility>(new);
    assert!(viewer.entities_in_radius.is_empty() && viewer.added_entities.is_empty() && viewer.removed_entities.is_empty());
    game.app.update();
    assert_eq!(game.get::<Visibility>(near).removed_entities.len(), 1, "only once");
    let mut dresses = game.app.world_mut().query::<Dress>();
    let world = game.app.world();
    let dress = dresses.get(world, actor).unwrap();
    assert_eq!((dress.side(), dress.alias()), (Some(JobType::Thief), Some("Al")));
    assert_eq!(dress.public_name("Real"), "*Al");
    assert_eq!(dresses.get(world, near).unwrap().public_name("Real"), "Real");
    assert_eq!(public_name("Real", Some("*Al")), "*Al");
    assert_eq!(dresses.get(world, near).unwrap().alias(), None);
}

#[test]
fn regular_outfits_keep_named_merchants_and_legacy_shops_are_per_session() {
    use bevy::ecs::system::RunSystemOnce;
    let mut game = Game::new();
    let (hunter, _first) = game.join(1, &[(8, outfit(7))]);
    let (other, _second) = game.join(2, &[(8, outfit(7))]);
    game.app.update();
    let models = |game: &mut Game, entity| {
        game.app.world_mut().run_system_once(move |players: Query<Dress>| {
            let dress = players.get(entity).unwrap();
            assert_eq!(dress.side(), Some(JobType::Hunter));
            [35148, 35153, 2010, 35152, 35157, 2077].map(|id| merchants::catalog(id, dress.shop_side(id), true))
        }).unwrap()
    };
    let native = [35148, 35153, 2010, 35152, 35157, 2077];
    assert_eq!(models(&mut game, hunter), native);
    for on in [true, false] {
        game.app.world_mut().entity_mut(hunter).insert(ShopMode(on));
        game.app.update();
        assert_eq!(models(&mut game, hunter), if on { [42905, 35153, 2010, 42905, 35157, 2077] } else { native });
        assert_eq!(models(&mut game, other), native);
    }
}

#[test]
fn changing_outfit_refreshes_only_the_wearers_merchant_and_closes_the_old_shop() {
    use crate::game::target::OpenShop;

    let mut game = Game::new();
    let (hunter, _first) = game.join(1, &[]);
    let (other, _second) = game.join(2, &[]);
    game.app.world_mut().entity_mut(hunter).insert(ShopMode(true));
    let dealer = EntityReference(game.npc, GameEntity { ref_id: 35148, unique_id: NPC_UID });
    game.app.update();
    for player in [hunter, other] {
        let mut entity = game.app.world_mut().entity_mut(player);
        entity.insert(OpenShop(game.npc));
        entity.get_mut::<Visibility>().unwrap().entities_in_radius.insert(dealer);
    }

    for bag in [main_bag(&[(8, outfit(7))]), main_bag(&[])] {
        game.app.world_mut().entity_mut(hunter).insert(bag);
        game.app.update();
        assert!(game.app.world().get::<OpenShop>(hunter).is_none());
        let view = game.get::<Visibility>(hunter);
        assert!(!view.entities_in_radius.contains(&dealer));
        assert_eq!(view.removed_entities.len(), 1);
        assert_eq!(view.removed_entities[0].0, game.npc);
        assert_eq!(game.get::<OpenShop>(other).0, game.npc);
        let unaffected = game.get::<Visibility>(other);
        assert!(unaffected.entities_in_radius.contains(&dealer));
        assert!(unaffected.removed_entities.is_empty());

        // Simulate the next visibility pass and reopening the new catalog.
        let mut entity = game.app.world_mut().entity_mut(hunter);
        entity.insert(OpenShop(game.npc));
        let mut view = entity.get_mut::<Visibility>().unwrap();
        view.removed_entities.clear();
        view.entities_in_radius.insert(dealer);
        game.app.update();
        assert_eq!(game.get::<OpenShop>(hunter).0, game.npc);
        assert!(game.get::<Visibility>(hunter).removed_entities.is_empty());
    }
}

#[test]
fn own_spawn_data_is_empty_without_a_job() {
    let career = Career { level: 41, exp: 9, rank: 1, ..career(Some("Al")) };
    let shown = Career::information(Some(&career), 2);
    assert_eq!((shown.job_name.as_str(), shown.job_type, shown.job_level, shown.job_exp, shown.job_rank), ("Al", JobType::Thief, 41, 9, 1));
    for hidden in [Career::information(Some(&career), 0), Career::information(None, 1)] {
        assert_eq!((hidden.job_name.as_str(), hidden.job_type, hidden.job_level), ("", JobType::None, 0));
    }
}

/// Runs in temporary tables on one connection, so no stored data changes.
#[tokio::test]
#[ignore = "needs DATABASE_URL with a migrated development database"]
async fn alias_promotion_and_leaving_are_stored_as_one_step() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let migration = include_str!("../../../../migrations/20261227000004_jobs.sql");
    let tables = format!(
        "CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING ALL);
         CREATE TEMP TABLE characters (LIKE public.characters INCLUDING ALL);
         CREATE TEMP TABLE user_servers (LIKE public.user_servers INCLUDING ALL);
         INSERT INTO characters (id, user_id, server_id, charname, character_type, scale, gold)
         VALUES (1, 1, 1, 'One', 1907, 34, 20000000), (2, 1, 1, 'Two', 1907, 34, 0), (3, 2, 1, 'Three', 1907, 34, 0);
         INSERT INTO user_servers (user_id, server_id, job) VALUES (1, 1, 1), (2, 1, 2);
         CREATE TEMP TABLE character_pets (LIKE public.character_pets INCLUDING ALL);
         CREATE TEMP TABLE character_pet_items (LIKE public.character_pet_items INCLUDING ALL);
         {}",
        migration.replace("CREATE TABLE", "CREATE TEMP TABLE")
    );
    sqlx::raw_sql(&tables).execute(&pool).await.unwrap();
    sqlx::raw_sql("ALTER TABLE characters ADD COLUMN IF NOT EXISTS specialty_boxes smallint NOT NULL DEFAULT 0")
        .execute(&pool).await.unwrap();
    let one = Actor { account: 1, character: 1, job: 1, gold: 20_000_000 };
    let three = Actor { account: 2, character: 3, job: 2, gold: 0 };
    let named = |name: &str| Write::Alias(name.into());
    assert_eq!(store::commit(&pool, one, &named("Shadow")).await, Outcome::Stored);
    assert_eq!(store::commit(&pool, one, &named("Second")).await, Outcome::Reload, "there is one already");
    assert_eq!(store::commit(&pool, three, &named("SHADOW")).await, Outcome::Refused(JobError::AliasTaken));
    assert_eq!(store::commit(&pool, three, &named("two")).await, Outcome::Refused(JobError::AliasTaken));
    assert_eq!(store::commit(&pool, Actor { job: 1, ..three }, &named("Ok")).await, Outcome::Reload);
    assert_eq!(load(&pool, 1).await.unwrap(), career(Some("Shadow")));
    sqlx::query("UPDATE character_jobs SET level = 40 WHERE character_id = 1").execute(&pool).await.unwrap();
    let promote = Write::Promote { level: 40, from: 0, to: 1, fee: 1_000_000, bag: Arc::new([]) };
    assert_eq!(store::commit(&pool, one, &promote).await, Outcome::Stored);
    assert_eq!(store::commit(&pool, one, &promote).await, Outcome::Reload, "the wallet has moved on");
    let one = Actor { gold: 19_000_000, ..one };
    assert_eq!(store::commit(&pool, one, &promote).await, Outcome::Reload, "the rank has moved on");
    // The second character of the account wears an outfit in its storage slot.
    sqlx::raw_sql("INSERT INTO character_items (id, character_id, item_obj_id, upgrade_level, slot) VALUES (1, 2, 63, 0, 12)")
        .execute(&pool)
        .await
        .unwrap();
    let leave = Write::Leave { fee: LEAVE_FEE, outfits: Arc::new([63]), goods: Arc::new([43102]) };
    assert_eq!(store::commit(&pool, one, &leave).await, Outcome::Refused(JobError::LeaveWithOutfit));
    // Job equipment without the outfit holds the job as well.
    sqlx::query("UPDATE character_items SET slot = 250").execute(&pool).await.unwrap();
    assert_eq!(store::commit(&pool, one, &leave).await, Outcome::Refused(JobError::LeaveWithEquipment));
    sqlx::query("DELETE FROM character_items").execute(&pool).await.unwrap();
    // It also left goods in a transport.
    sqlx::raw_sql(
        "INSERT INTO character_pets (id, character_id, scroll_ref, model_ref, expires_at) VALUES (5, 2, 43087, 1, 0);
         INSERT INTO character_pet_items (pet_id, slot, item_obj_id) VALUES (5, 0, 43102)",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(store::commit(&pool, one, &leave).await, Outcome::Refused(JobError::TradeUnfinished));
    sqlx::query("DELETE FROM character_pet_items").execute(&pool).await.unwrap();
    assert_eq!(store::commit(&pool, one, &leave).await, Outcome::Stored);
    let state: (i64, i16) =
        sqlx::query_as("SELECT c.gold, s.job FROM characters c JOIN user_servers s ON s.user_id = c.user_id WHERE c.id = 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, (9_000_000, 0));
    assert_eq!(load(&pool, 1).await.unwrap(), Career::default());
}

#[test]
fn no_outfit_is_put_on_at_the_open_guild_storage() {
    use crate::game::chest::AccountChest;
    use crate::game::guild_storage::GuildStorage;
    use bevy::ecs::system::RunSystemOnce;
    let mut game = Game::new();
    let (player, _peer) = game.join(1, &[(17, outfit(3))]);
    game.app.init_resource::<crate::config::GameConfig>().init_resource::<crate::game::party::Parties>().init_resource::<Time<Real>>();
    #[cfg(feature = "riding-horses")]
    game.app.init_resource::<crate::game::mounts::Rides>();
    game.app.world_mut().get_mut::<Player>(player).unwrap().user.job = 1;
    let wear = |game: &mut Game| {
        let check = move |mut wardrobe: Wardrobe, players: Query<(&Player, &PlayerInventory)>| {
            let (owner, bag) = players.get(player).unwrap();
            wardrobe.check(player, owner, bag, true, slot(17), slot(8)).is_ok()
        };
        game.app.world_mut().run_system_once(check).unwrap()
    };
    assert!(wear(&mut game));
    game.app.world_mut().entity_mut(player).insert(GuildStorage::for_test(9, AccountChest::default()));
    assert!(!wear(&mut game));
}

#[test]
fn twenty_seconds_after_a_fight_only_the_fighter_keeps_the_outfit_on() {
    use crate::game::logout::Combats;
    use bevy::ecs::system::RunSystemOnce;
    let mut game = Game::new();
    let [(fighter, _a), (other, _b)] = [1, 2].map(|id| game.join(id, &[(8, outfit(3))]));
    game.app.init_resource::<crate::game::party::Parties>().init_resource::<Time<Real>>()
        .init_resource::<Time>().init_resource::<Combats>();
    #[cfg(feature = "riding-horses")]
    game.app.init_resource::<crate::game::mounts::Rides>();
    let undress = |game: &mut Game, player: Entity| {
        let check = move |mut wardrobe: Wardrobe, players: Query<(&Player, &PlayerInventory)>| {
            let (owner, bag) = players.get(player).unwrap();
            wardrobe.check(player, owner, bag, true, slot(8), slot(30)).err()
        };
        game.app.world_mut().run_system_once(check).unwrap()
    };
    let wait = |game: &mut Game, ms| game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
    wait(&mut game, 5_000);
    let now = game.app.world().resource::<Time>().elapsed();
    game.app.world_mut().resource_mut::<Combats>().strike_for_test(fighter, now);
    // The move is checked again after the countdown, so both answers are the same.
    for _ in 0..2 {
        assert!(matches!(undress(&mut game, fighter), Some(Error::OutfitAfterFight)));
        assert!(undress(&mut game, other).is_none());
        wait(&mut game, 9_999);
    }
    wait(&mut game, 2);
    assert!(undress(&mut game, fighter).is_none());
}

#[test]
fn party_compatibility_follows_the_worn_side_not_the_registered_job() {
    let mut world = World::new();
    let mut actor = |items: &[(u8, Item)]| world.spawn((career(Some("Alias")), main_bag(items))).id();
    let civilian = actor(&[]);
    let carried = actor(&[(17, outfit(7))]);
    let hunter = actor(&[(8, outfit(7))]);
    let other_hunter = actor(&[(8, outfit(3))]);
    let thief = actor(&[(8, outfit(2))]);
    let mut state = bevy::ecs::system::SystemState::<Sides>::new(&mut world);
    let sides = state.get(&world).unwrap();
    assert!(sides.same(civilian, carried));
    assert!(sides.same(hunter, other_hunter));
    assert!(!sides.same(thief, hunter));
    assert!(!sides.same(hunter, carried));
    assert!(!sides.same(civilian, thief));
    assert_eq!(OUTFIT, slot(8));
}

#[test]
#[ignore = "temporary PostgreSQL table and 1.696 Media.pk2"]
fn both_jobs_receive_fixed_xp_once_per_death_including_repeat_opponents() {
    use crate::comp::exp::Leveled;
    use crate::event::EntityDeath;
    use silkroad_protocol::jobs::JobProgress;
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841")
        .unwrap();
    load_tables(&media).unwrap();
    let mut game = Game::new();
    let pool = game.runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .after_connect(|c, _| {
                Box::pin(async move {
                    sqlx::query("SET search_path TO pg_temp").execute(c).await?;
                    Ok(())
                })
            })
            .connect(&std::env::var("DATABASE_URL").unwrap())
            .await
            .unwrap();
        sqlx::raw_sql(
            "CREATE TEMP TABLE character_jobs(character_id int PRIMARY KEY, level smallint, exp bigint);
            INSERT INTO character_jobs VALUES(1,1,0),(2,1,0)",
        )
        .execute(&pool)
        .await
        .unwrap();
        pool
    });
    game.app
        .insert_resource::<DbPool>(pool.clone().into())
        .init_resource::<kills::Rewards>()
        .add_message::<EntityDeath>()
        .add_systems(Update, robbery::take_sides)
        .add_systems(PostUpdate, (kills::credit, kills::flush).chain());
    let (hunter, h) = game.join(1, &[(8, outfit(7))]);
    let (thief, t) = game.join(2, &[(8, outfit(2))]);
    for (player, job) in [(hunter, 1), (thief, 2)] {
        game.app.world_mut().get_mut::<Player>(player).unwrap().user.job = job;
        game.app.world_mut().entity_mut(player).insert(Leveled::new(65, 65));
    }
    let reference = |game: &Game, e| EntityReference(e, *game.app.world().get::<GameEntity>(e).unwrap());
    let mut expected = [0u64; 2];
    for (who, other, peer, index) in [
        (hunter, thief, &h, 0usize),
        (thief, hunter, &t, 1),
        (hunter, thief, &h, 0),
    ] {
        for e in [who, other] {
            game.app.world_mut().get_mut::<Health>(e).unwrap().current_health = 100;
        }
        game.app.update();
        let died = reference(&game, other);
        let killer = Some(reference(&game, who));
        game.app.world_mut().get_mut::<Health>(other).unwrap().current_health = 0;
        for _ in 0..2 {
            game.app.world_mut().write_message(EntityDeath { died, killer });
        }
        expected[index] += 160;
        let (level, exp) = if expected[index] == 160 { (2, 101) } else { (3, 26) };
        let mut news = Vec::new();
        for _ in 0..200 {
            game.app.update();
            while let Some(packet) = peer.sent() {
                if let Ok(p) = packet.into_packet::<JobProgress>() {
                    news.push(p);
                }
            }
            if !news.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(news, vec![JobProgress::new(level, exp)]);
        let saved: (i16, i64) = game
            .runtime
            .block_on(
                sqlx::query_as("SELECT level,exp FROM character_jobs WHERE character_id=$1")
                    .bind(index as i32 + 1)
                    .fetch_one(&pool),
            )
            .unwrap();
        assert_eq!(saved, (level as i16, exp as i64));
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2 and run alone"]
fn job_skill_add_uses_career_level_and_keeps_normal_masteries() {
    use crate::comp::{exp::SP, mastery::MasteryKnowledge, player::CharacterRace, skill::SkillBook};
    use crate::persistence::ProgressHold;
    use silkroad_game_base::Race;
    use silkroad_protocol::skill::{LearnSkill, LearnSkillResponse, LevelUpMastery, LevelUpMasteryResponse};

    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    let mut game = Game::new();
    game.app.world_mut().resource_mut::<GameConfig>().systems.jobs = true;
    game.app.add_message::<PlayerInputEvent<LearnSkill>>()
        .add_message::<PlayerInputEvent<LevelUpMastery>>()
        .add_systems(Update, (crate::game::mastery::learn_skill, crate::game::mastery::handle_mastery_levelup).chain());
    let (who, peer) = game.join(1, &[]);
    game.app.world_mut().entity_mut(who).insert((
        SP::new(27), CharacterRace::from(Race::Chinese), MasteryKnowledge::new(&[(258, 65), (277, 45)]),
        SkillBook::new(&[]), crate::comp::exp::Leveled::new(65, 65),
    ));
    game.app.world_mut().get_mut::<Career>(who).unwrap().level = 3;
    let ask = |game: &mut Game, id: u32, success: bool| {
        game.app.world_mut().write_message(PlayerInputEvent::new(who, LearnSkill(id)));
        game.app.update();
        let packets: Vec<_> = std::iter::from_fn(|| peer.sent())
            .filter_map(|p| p.into_packet::<LearnSkillResponse>().ok()).collect();
        assert_eq!(packets.len(), 1, "skill {id}");
        match packets[0] {
            LearnSkillResponse::Success(got) => assert!(success && got == id, "unexpected success {got}"),
            LearnSkillResponse::Failure(_) => assert!(!success, "unexpected rejection {id}"),
        }
    };
    game.app.world_mut().entity_mut(who).insert(ProgressHold::new(&SP::new(27)));
    ask(&mut game, 33047, false);
    game.app.world_mut().entity_mut(who).remove::<ProgressHold>();
    game.app.world_mut().get_mut::<Player>(who).unwrap().user.job = 0;
    ask(&mut game, 33047, false);
    game.app.world_mut().get_mut::<Player>(who).unwrap().user.job = 1;
    for id in [33047, 33054, 33057] {
        ask(&mut game, id, true);
        ask(&mut game, id, false);
    }
    for id in [33048, 33049, 33061, 33079] {
        ask(&mut game, id, false);
    }
    assert_eq!(game.app.world().get::<SkillBook>(who).unwrap().entries().count(), 3);
    game.app.world_mut().get_mut::<Player>(who).unwrap().user.job = 2;
    game.app.world_mut().get_mut::<Career>(who).unwrap().level = 20;
    ask(&mut game, 33048, true);
    assert!(game.app.world().get::<SkillBook>(who).unwrap().knows_rank(983, 2));
    game.app.world_mut().write_message(PlayerInputEvent::new(who, LevelUpMastery { mastery: 1000, amount: 1 }));
    game.app.update();
    assert!(matches!(peer.sent().unwrap().into_packet::<LevelUpMasteryResponse>(), Ok(LevelUpMasteryResponse::Failure(_))));
    assert_eq!(game.app.world().get::<MasteryKnowledge>(who).unwrap().level_of(1000), None);
    assert_eq!(game.app.world().get::<SP>(who).unwrap().current(), 27);
    ask(&mut game, 124, true);
    assert_eq!(game.app.world().get::<SP>(who).unwrap().current(), 26);
}


#[test]
#[ignore = "run alone with SILKROAD_MEDIA_PK2 and DATABASE_URL. Uses temporary tables only"]
fn specialty_sack_matches_media_and_persists_pickups() {
    use crate::agent::state::{PickingUp, PickupParameter};
    use crate::comp::{drop::Drop, skill::SkillBook};
    use crate::game::quest::QuestPickup;
    use crate::world::WorldData;
    use silkroad_protocol::inventory::{InventoryOperationResult as Packet, InventoryOperationResponseData as Reply};

    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let reference = WorldData::items().find_id(sack::SPECIAL_BOX).unwrap();
    assert!(reference.common.type_id == TypeId(3, 3, 8, 3));
    assert_eq!(reference.max_stack_size, 5);
    for (rank, level, size) in [(1, 1, 8), (2, 41, 12), (3, 71, 20), (4, 101, 24)] {
        let mut job = Career { level, boxes: 7, ..Career::default() };
        let bag = |c: &Career, side| c.specialty_bag(side, [(985, rank)].into_iter());
        for side in [1, 2] {
            let view = bag(&job, side);
            assert_eq!(view.size, size);
            let contents: Vec<_> = view.items.unwrap().inner.into_iter()
                .map(|item| (item.slot, item.content_data.res_id, item.content_data.expendable_data.unwrap().stack_size))
                .collect();
            assert_eq!(contents, [(0, sack::SPECIAL_BOX, 5), (1, sack::SPECIAL_BOX, 2)]);
        }
        assert!(bag(&job, 0).items.is_none());
        job.level -= 1;
        assert!(bag(&job, 1).items.is_none());
    }
    let mut game = Game::new();
    let pool = game.runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1)
            .connect(&std::env::var("DATABASE_URL").unwrap()).await.unwrap();
        sqlx::raw_sql("CREATE TEMP TABLE characters(id int PRIMARY KEY, user_id int, server_id int, deletion_end timestamp);
            CREATE TEMP TABLE user_servers(user_id int, server_id int, job smallint);
            CREATE TEMP TABLE character_jobs(character_id int, alias text, level smallint, exp bigint, rank smallint);
            INSERT INTO characters VALUES (1,1,1,NULL);
            INSERT INTO user_servers VALUES (1,1,1);
            INSERT INTO character_jobs VALUES (1,'Al',3,0,0);").execute(&pool).await.unwrap();
        sqlx::raw_sql(include_str!("../../../../migrations/20261229000031_specialty_sack.sql"))
            .execute(&pool).await.unwrap();
        sqlx::raw_sql(include_str!("../../../../migrations/20261231000001_job_trade_runs.sql"))
            .execute(&pool).await.unwrap();
        pool
    });
    game.app.insert_resource::<DbPool>(pool.clone().into())
        .init_resource::<Time>().init_resource::<Parties>().init_resource::<sack::Pending>()
        .add_message::<QuestPickup>()
        .add_systems(Update, (crate::agent::system::pickup, sack::settle).chain());
    let (who, peer) = game.join(1, &[]);
    let mut goods = item(sack::SPECIAL_BOX, TypeId(3, 3, 8, 3), 4);
    goods.reference = reference;
    let drop = |app: &mut App, item| app.world_mut().spawn((Drop {
        owner: None, owner_character: None, shared_party: None, item,
        quest_id: None, trader: None, claimed: false,
    }, place(1000.0))).id();
    let take = |app: &mut App, target| {
        app.world_mut().entity_mut(who).insert(PickingUp::new(PickupParameter { target }));
        app.update();
    };
    let target = drop(&mut game.app, goods);
    take(&mut game.app, target);
    assert!(matches!(peer.sent().unwrap().into_packet::<Packet>(), Ok(Packet::Failure(Error::RequiresSpecialtyBag))));
    assert!(!game.app.world().get::<Drop>(target).unwrap().claimed);
    game.app.world_mut().entity_mut(who).insert(SkillBook::new(&[(985, 1)]));
    let first = sack::Pickup::new(who, target, game.app.world().get::<Player>(who).unwrap(),
        Some((game.app.world().get::<Career>(who).unwrap(), game.app.world().get::<SkillBook>(who).unwrap())), 4).unwrap();
    for (expected, count) in [(4, 1), (8, 2)] {
        let target = if expected == 4 { target } else { drop(&mut game.app, goods) };
        take(&mut game.app, target);
        for _ in 0..300 {
            if game.app.world().get::<Drop>(target).is_none() { break; }
            std::thread::sleep(Duration::from_millis(5));
            game.app.update();
        }
        assert!(game.app.world().get::<Drop>(target).is_none());
        let saved = game.runtime.block_on(load(&pool, 1)).unwrap();
        assert_eq!(saved.boxes, expected);
        assert_eq!(game.runtime.block_on(first.save(pool.clone())), crate::persistence::WriteOutcome::Rejected);
        assert_eq!(game.runtime.block_on(load(&pool, 1)).unwrap().boxes, expected);
        assert_eq!(game.app.world().get::<Career>(who).unwrap().boxes, expected);
        for index in 0..count {
            let Packet::Success(Reply::PickupSpecialty { slot, item }) = peer.sent().unwrap().into_packet::<Packet>().unwrap()
                else { panic!("missing sack slot") };
            assert_eq!(slot, index);
            assert_eq!(item.content.res_id, sack::SPECIAL_BOX);
            let amount = (expected - u16::from(index) * 5).min(5);
            assert_eq!(item.content.expendable_data.unwrap().stack_size, amount);
        }
        assert!(peer.sent().is_none());
    }
    // Lose the client immediately after the claim. The write must survive and
    // a reconnect must see 12 boxes across three slots.
    let last = drop(&mut game.app, goods);
    take(&mut game.app, last);
    game.app.world_mut().despawn(who);
    for _ in 0..300 {
        if game.app.world().get::<Drop>(last).is_none() { break; }
        std::thread::sleep(Duration::from_millis(5));
        game.app.update();
    }
    assert!(game.app.world().get::<Drop>(last).is_none());
    let reloaded = game.runtime.block_on(load(&pool, 1)).unwrap();
    assert_eq!(reloaded.boxes, 12);
    assert_eq!(reloaded.specialty_bag(1, [(985, 1)].into_iter()).items.unwrap().inner.len(), 3);

    // A second login sees the saved boxes. Only a real death may spill
    // them, and only once even if the victim disconnects in the same frame.
    use crate::event::EntityDeath;
    use crate::game::drop::SpawnDrop;
    game.app.add_message::<EntityDeath>().add_message::<SpawnDrop>()
        .add_systems(PostUpdate, sack::fall)
        .add_systems(Update, sack::release.after(sack::settle));
    let (victim, _peer) = game.join(1, &[]);
    game.app.world_mut().entity_mut(victim).insert((reloaded, SkillBook::new(&[(985, 1)])));
    let died = EntityReference(victim, *game.get::<GameEntity>(victim));
    let death = || EntityDeath { died, killer: None };
    game.app.world_mut().write_message(death());
    game.app.update();
    assert_eq!(game.get::<Career>(victim).boxes, 12);
    game.app.world_mut().get_mut::<Health>(victim).unwrap().current_health = 0;
    let mut stale = death();
    stale.died.1.unique_id += 1;
    game.app.world_mut().write_message(stale);
    game.app.update();
    assert_eq!(game.get::<Career>(victim).boxes, 12);
    let wait_for_drops = |app: &mut App, owner| {
        for _ in 0..300 {
            app.update();
            if !app.world().resource::<sack::Pending>().dropping(owner) {
                return app.world_mut().resource_mut::<Messages<SpawnDrop>>().drain().collect::<Vec<_>>();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("sack death did not settle");
    };
    for _ in 0..2 { game.app.world_mut().write_message(death()); }
    game.app.update();
    assert_eq!(game.get::<Career>(victim).boxes, 0);
    assert!(game.app.world().resource::<Messages<SpawnDrop>>().is_empty());
    game.app.world_mut().despawn(victim);
    let drops = wait_for_drops(&mut game.app, victim);
    assert_eq!(drops.iter().map(|d| d.item.stack_size()).collect::<Vec<_>>(), [5, 5, 2]);
    for d in &drops {
        assert_eq!(d.item.reference.common.ref_id, sack::SPECIAL_BOX);
        assert!(d.owner.is_none() && d.trader.is_none() && d.shared_party.is_none() && d.quest_id.is_none());
        assert!(d.origin.distance_to(&place(1000.0)) <= 40.1 * 40.1);
    }
    assert_eq!(game.runtime.block_on(load(&pool, 1)).unwrap().boxes, 0);

    // A different player collects one stack and dies before the pickup
    // reply. The death must include it without re-populating the revived sack.
    game.runtime.block_on(sqlx::raw_sql(
        "INSERT INTO characters(id,user_id,server_id) VALUES (2,2,1);
         INSERT INTO user_servers VALUES (2,1,1);"
    ).execute(&pool)).unwrap();
    let (other, receiver) = game.join(2, &[]);
    game.app.world_mut().entity_mut(other).insert(SkillBook::new(&[(985, 1)]));
    let target = drop(&mut game.app, drops[0].item);
    game.app.world_mut().entity_mut(other).insert(PickingUp::new(PickupParameter { target }));
    game.app.update();
    let died = EntityReference(other, *game.get::<GameEntity>(other));
    game.app.world_mut().get_mut::<Health>(other).unwrap().current_health = 0;
    game.app.world_mut().write_message(EntityDeath { died, killer: None });
    game.app.update();
    game.app.world_mut().get_mut::<Health>(other).unwrap().current_health = 100;
    game.app.world_mut().entity_mut(other).insert(place(5000.0));
    let again = wait_for_drops(&mut game.app, other);
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].item.stack_size(), 5);
    assert!(again[0].origin.distance_to(&place(1000.0)) <= 40.1 * 40.1);
    assert_eq!(game.runtime.block_on(load(&pool, 2)).unwrap().boxes, 0);
    assert_eq!(game.get::<Career>(other).boxes, 0);
    assert!(game.app.world().get::<Drop>(target).is_none());

    // A destroyed Bugle transport spills the sealed sack without killing
    // its owner. A repeated wreck cannot mint another drop.
    game.runtime.block_on(sqlx::query("UPDATE characters SET specialty_boxes=6, job_target_trade=true WHERE id=2")
        .execute(&pool)).unwrap();
    let mut career = game.app.world_mut().get_mut::<Career>(other).unwrap();
    career.boxes = 6;
    career.target_trade = true;
    game.app.world_mut().entity_mut(other).insert(sack::Wreck(place(2000.0)));
    game.app.update();
    let wreck = wait_for_drops(&mut game.app, other);
    assert_eq!(wreck.iter().map(|d| d.item.stack_size()).collect::<Vec<_>>(), [5,1]);
    assert!(wreck.iter().all(|d| d.origin.distance_to(&place(2000.0)) <= 40.1 * 40.1));
    assert!(!game.get::<Career>(other).target_trade);
    let failures = std::iter::from_fn(|| receiver.sent())
        .filter_map(|p| p.into_packet::<silkroad_protocol::jobs::JobProgress>().ok()).collect::<Vec<_>>();
    assert_eq!(failures, [silkroad_protocol::jobs::JobProgress::TargetFailed]);
    let saved = game.runtime.block_on(load(&pool, 2)).unwrap();
    assert!(!saved.target_trade && saved.boxes == 0);
    game.app.world_mut().entity_mut(other).insert(sack::Wreck(place(2000.0)));
    game.app.update();
    assert!(wait_for_drops(&mut game.app, other).is_empty());

    // Saved count changed under the victim. Do not overwrite it or mint items.
    game.app.world_mut().get_mut::<Career>(other).unwrap().boxes = 3;
    game.app.world_mut().get_mut::<Health>(other).unwrap().current_health = 0;
    game.app.world_mut().write_message(EntityDeath { died, killer: None });
    game.app.update();
    assert!(wait_for_drops(&mut game.app, other).is_empty());
    assert_eq!(game.runtime.block_on(load(&pool, 2)).unwrap().boxes, 0);
    assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
}
