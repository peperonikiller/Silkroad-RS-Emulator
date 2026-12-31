use super::commands::{extended, plan_operation, Change, Effect, Pending, Ticket};
use super::manage::valid_name;
use super::pet::{may_be_carried, transfer, Pet, PetBag};
use super::world::Companions;
use super::*;
use crate::comp::drop::Drop;
use crate::comp::exp::Leveled;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::visibility::Visibility;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::event::ClientDisconnectedEvent;
use crate::ext::{DbPool, EntityIdPool};
use crate::game::drop::SpawnDrop;
use crate::game::exchange::Exchanges;
use crate::game::party::Parties;
use crate::persistence::{ProgressionWrites, VitalWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::EntityLookup;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_data::common::{RefCommon, RefOrigin};
use silkroad_definitions::rarity::EntityRarityType;
use silkroad_data::itemdata::{RefBiologicalType, RefItemRarity};
use silkroad_game_base::{GlobalPosition, Heading, ItemTypeData, SpawningState};
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationError as Error, InventoryOperationRequest as Operation,
    InventoryOperationResponseData as Reply, InventoryOperationResult, ItemUseResponse,
};
use silkroad_protocol::mounts::{CompanionResponse, COMPANION_PICKUP};
use silkroad_protocol::spawn::{EntityDespawn, EntitySpawn, EntityTypeSpawnData};
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::oneshot::Sender;

pub(super) const PET: u64 = 77;

pub(super) fn common(ref_id: u32, type_id: TypeId) -> RefCommon {
    RefCommon {
        service: true,
        ref_id,
        id: format!("TEST_{ref_id}"),
        type_id,
        country: RefOrigin::General,
        despawn_time: Duration::ZERO,
    }
}

pub(in crate::game) fn item(ref_id: u32, type_id: TypeId, amount: u16) -> Item {
    let reference = RefItemData {
        common: common(ref_id, type_id),
        price: 100,
        npc_sell_price: Some(5),
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: RefItemRarity::General,
        can_drop: true,
        public_drop: true,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: true,
        max_stack_size: 50,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [1440, 0, 0, 0],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    };
    Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference: Box::leak(Box::new(reference)),
        type_data: ItemTypeData::Consumable { amount },
        variance: None,
    }
}

fn potions(amount: u16) -> Item {
    item(12, TypeId(3, 3, 1, 1), amount)
}

fn herbs(amount: u16) -> Item {
    item(13, TypeId(3, 3, 1, 2), amount)
}

fn scroll() -> Item {
    Item { variance: Some(PET), ..item(14, TypeId(3, 2, 1, 2), 1) }
}

pub(super) fn model() -> &'static RefCharacterData {
    Box::leak(Box::new(RefCharacterData {
        common: common(900, TypeId(1, 2, 3, 4)),
        rarity: EntityRarityType::Normal.into(),
        level: 1,
        hp: 100,
        phy_def: 0.0,
        mag_def: 0.0,
        hit_rate: 0.0,
        parry_rate: 0.0,
        exp: 0,
        walk_speed: 20,
        run_speed: 100,
        berserk_speed: 100,
        base_range: 0,
        pickup_range: std::num::NonZeroU16::new(5),
        aggressive: false,
        skills: vec![],
    }))
}

fn pet() -> Pet {
    Pet::new(PET, 14, Kind::Pickup, model(), unix_now() + 3600)
}

pub(in crate::game) fn place(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 1000.0)), Heading::from(0u16))
}

pub(super) fn bag_slot(bag: &Inventory, raw: u8) -> MainInventorySlot {
    bag.slot_from_raw(raw).unwrap()
}

pub(in crate::game) fn main_bag(items: &[(u8, Item)]) -> PlayerInventory {
    let mut bag = PlayerInventory::for_test(60);
    for &(raw, item) in items {
        let slot = bag_slot(&bag, raw);
        bag.put_item_at(slot, item).unwrap();
    }
    bag.take_final_slots();
    bag
}

fn plan(bag: &PlayerInventory, pet: Pet, operation: Operation) -> Result<(PlayerInventory, Pet), Error> {
    let (changes, pet, _) = plan_operation(bag, place(1000.0), pet, operation)?;
    let mut after = bag.merchant_preview();
    for change in changes {
        match change {
            silkroad_game_base::InventoryChange::AddItem { slot, item } => {
                after.put_item_at(slot, item).unwrap();
            },
            silkroad_game_base::InventoryChange::RemoveItem { slot } => {
                after.remove_from_slot(slot);
            },
            _ => panic!("only final slots are stored"),
        }
    }
    Ok((after, pet))
}

#[test]
fn a_drag_fills_exchanges_or_splits_like_the_client() {
    let count = |(left, placed): (Option<Item>, Item)| (left.map(|item| item.stack_size()), placed.stack_size());
    assert_eq!(count(transfer(potions(30), None, 30).unwrap()), (None, 30));
    assert_eq!(count(transfer(potions(30), None, 10).unwrap()), (Some(20), 10));
    assert_eq!(count(transfer(potions(30), Some(potions(10)), 30).unwrap()), (None, 40));
    assert_eq!(count(transfer(potions(30), Some(potions(40)), 30).unwrap()), (Some(20), 50));
    assert_eq!(count(transfer(potions(30), Some(potions(50)), 30).unwrap()), (Some(50), 30));
    let (left, placed) = transfer(potions(30), Some(herbs(4)), 30).unwrap();
    assert_eq!((left.unwrap().reference.common.ref_id, placed.reference.common.ref_id), (13, 12));
    for (amount, target) in [(0, None), (31, None), (10, Some(herbs(4))), (5, Some(potions(10)))] {
        assert!(transfer(potions(30), target, amount).is_err());
    }
}

#[test]
fn items_move_between_the_bags_without_changing_their_number() {
    let bag = main_bag(&[(17, potions(30)), (18, herbs(4))]);
    let deposit = |inventory_slot, pet_slot| Operation::DepositPetItem { pet: 1, inventory_slot, pet_slot };
    let withdraw = |pet_slot, inventory_slot| Operation::WithdrawPetItem { pet: 1, pet_slot, inventory_slot };
    let (bag, pet) = plan(&bag, pet(), deposit(17, 0)).unwrap();
    assert!(bag.get_item_at(bag_slot(&bag, 17)).is_none());
    assert_eq!(pet.bag.get(0).unwrap().stack_size(), 30);
    // Exchange with another kind, then bring it back.
    let (bag, pet) = plan(&bag, pet, deposit(18, 0)).unwrap();
    assert_eq!(bag.get_item_at(bag_slot(&bag, 18)).unwrap().stack_size(), 30);
    let (bag, pet) = plan(&bag, pet, withdraw(0, 20)).unwrap();
    assert_eq!(bag.get_item_at(bag_slot(&bag, 20)).unwrap().reference.common.ref_id, 13);
    assert_eq!(pet.bag.items().count(), 0);

    for operation in [deposit(17, 0), deposit(18, 5), deposit(0, 0), deposit(200, 0), withdraw(0, 17), withdraw(9, 17)] {
        assert!(plan(&bag, pet.clone(), operation).is_err(), "{operation:?}");
    }
}

#[test]
fn a_pet_carries_no_scrolls_and_an_expired_pet_takes_nothing() {
    assert!(may_be_carried(&potions(1)).is_ok());
    assert!(may_be_carried(&scroll()).is_err());
    // The traps of the quests for the berserk level, which do not have the type of a quest item.
    for id in [23334, 23339, 23454] {
        assert!(may_be_carried(&item(id, TypeId(3, 3, 13, 1), 1)).is_err(), "{id}");
    }
    let bag = main_bag(&[(17, scroll()), (18, potions(1))]);
    let mut pet = pet();
    pet.bag.set(0, Some(herbs(1)));
    let deposit = |inventory_slot| Operation::DepositPetItem { pet: 1, inventory_slot, pet_slot: 1 };
    let withdraw = |inventory_slot| Operation::WithdrawPetItem { pet: 1, pet_slot: 0, inventory_slot };
    assert!(plan(&bag, pet.clone(), deposit(17)).is_err());
    assert!(plan(&bag, pet.clone(), withdraw(17)).is_err(), "an exchange would put the scroll in");
    pet.expires_at = unix_now() - 1;
    assert!(plan(&bag, pet.clone(), deposit(18)).is_err());
    assert!(plan(&bag, pet.clone(), withdraw(18)).is_err());
    assert!(plan(&bag, pet, withdraw(19)).is_ok());
}

#[test]
fn expired_pickup_pet_can_only_reduce_its_stack_on_withdrawal() {
    let bag = main_bag(&[(17, potions(50)), (18, potions(48))]);
    let mut monkey = pet();
    monkey.bag.set(0, Some(potions(3)));
    let withdraw = |inventory_slot| Operation::WithdrawPetItem { pet: 1, pet_slot: 0, inventory_slot };

    // While active, a full matching stack swaps with the pet's stack.
    let (swapped, active) = plan(&bag, monkey.clone(), withdraw(17)).unwrap();
    assert_eq!(swapped.get_item_at(bag_slot(&swapped, 17)).unwrap().stack_size(), 3);
    assert_eq!(active.bag.get(0).unwrap().stack_size(), 50);

    monkey.expires_at = unix_now() - 1;
    assert!(matches!(plan(&bag, monkey.clone(), withdraw(17)), Err(Error::Unusable)));
    let (merged, remaining) = plan(&bag, monkey, withdraw(18)).unwrap();
    assert_eq!(merged.get_item_at(bag_slot(&merged, 18)).unwrap().stack_size(), 50);
    assert_eq!(remaining.bag.get(0).unwrap().stack_size(), 1);
    let (emptied, done) = plan(&merged, remaining, withdraw(19)).unwrap();
    assert_eq!(emptied.get_item_at(bag_slot(&emptied, 19)).unwrap().stack_size(), 1);
    assert!(done.bag.get(0).is_none());
}

#[test]
fn picked_up_stacks_fit_completely_or_not_at_all() {
    let mut bag = PetBag::new(2);
    bag.set(1, Some(potions(40)));
    let slots = |stacks: Vec<(u8, Item)>| stacks.iter().map(|(slot, item)| (*slot, item.stack_size())).collect::<Vec<_>>();
    assert_eq!(slots(bag.add(potions(30)).unwrap()), [(1, 50), (0, 20)]);
    assert!(bag.add(potions(31)).is_none());
    assert_eq!(bag.get(0).unwrap().stack_size(), 20, "a refused stack changes nothing");
    assert_eq!(slots(bag.add(potions(30)).unwrap()), [(0, 50)]);
    assert!(bag.add(herbs(1)).is_none());
    assert_eq!(bag.take_changes().len(), 2);
    assert!(bag.take_changes().is_empty());
}

#[test]
fn time_is_added_to_what_is_left() {
    assert_eq!(extended(0, 1000, 10), Some(1600));
    assert_eq!(extended(5000, 1000, 10), Some(5600));
    for minutes in [0, -5, i64::MAX, 60 * 24 * 366] {
        assert_eq!(extended(0, 1000, minutes), None);
    }
}

#[test]
fn names_are_short_and_plain() {
    assert!(valid_name("Rex7"));
    for name in ["", "with space", "a_b", "ThirteenChars", "é"] {
        assert!(!valid_name(name), "{name}");
    }
}

#[test]
fn a_used_scroll_cannot_be_dropped() {
    let unused = Item { variance: None, ..scroll() };
    assert!(crate::game::inventory::check_public_drop(&unused).is_ok());
    assert!(crate::game::inventory::check_public_drop(&scroll()).is_err());
    assert!(is_used_scroll(&scroll()) && !is_used_scroll(&unused));
    // Variance means something else on every other item.
    assert!(!is_used_scroll(&Item { variance: Some(9), ..potions(1) }));
}

#[test]
fn dismissed_pet_storage_keeps_bags_but_rejects_busy_or_duplicate_pets() {
    use super::storage::Transfer;
    let owner = Entity::PLACEHOLDER;
    let mut keeper = PetKeeper::new([pet()]);
    keeper.get_mut(PET).unwrap().bag.set(4, Some(potions(1)));
    let mut active = Companions::default();
    let deposit = Transfer::plan(Some(&scroll()), None).unwrap().unwrap();
    assert!(deposit.allowed(owner, &keeper, &active));
    let mut restricted = potions(1);
    let mut reference = restricted.reference.clone();
    reference.can_store = false;
    restricted.reference = Box::leak(Box::new(reference));
    keeper.get_mut(PET).unwrap().bag.set(4, Some(restricted));
    assert!(!deposit.allowed(owner, &keeper, &active));
    keeper.get_mut(PET).unwrap().bag.set(4, None);
    assert!(deposit.allowed(owner, &keeper, &active));
    assert!(Transfer::plan(Some(&scroll()), Some(&scroll())).is_err());
    assert!(!Transfer::plan(None, Some(&scroll())).unwrap().unwrap().allowed(owner, &keeper, &active));
    keeper.locked = true;
    assert!(!deposit.allowed(owner, &keeper, &active));
    keeper.locked = false;
    keeper.resume.push(PET);
    assert!(!deposit.allowed(owner, &keeper, &active));
    keeper.resume.clear();
    assert!(active.summon(owner, GameEntity { unique_id: 1, ref_id: 2 },
        place(0.0), &pet(), &mut EntityIdPool::default()));
    assert!(!deposit.allowed(owner, &keeper, &active));
}

#[test]
fn only_a_dismissed_empty_pet_can_be_retired() {
    let owner = Entity::PLACEHOLDER;
    let mut keeper = PetKeeper::new([pet()]);
    let mut active = Companions::default();
    let eligible = |keeper: &PetKeeper, active: &Companions, item: Item| {
        PetSale::plan(&item, Some((owner, keeper, active))).is_ok_and(|sale| sale.is_some())
    };
    assert!(eligible(&keeper, &active, scroll()));
    assert!(!eligible(&keeper, &active, Item { variance: None, ..scroll() }));
    assert!(!eligible(&keeper, &active, Item { variance: Some(99), ..scroll() }));
    keeper.locked = true;
    assert!(!eligible(&keeper, &active, scroll()));
    keeper.locked = false;
    keeper.resume.push(PET);
    assert!(!eligible(&keeper, &active, scroll()));
    keeper.resume.clear();
    keeper.get_mut(PET).unwrap().bag.set(4, Some(potions(1)));
    assert!(!eligible(&keeper, &active, scroll()));
    keeper.get_mut(PET).unwrap().bag.set(4, None);
    assert!(active.summon(owner, GameEntity { unique_id: 1, ref_id: 2 },
        place(0.0), &pet(), &mut EntityIdPool::default()));
    assert!(!eligible(&keeper, &active, scroll()));
}

pub(in crate::game) fn shop_pet() -> (PlayerInventory, PetKeeper) {
    (main_bag(&[(17, scroll())]), PetKeeper::new([pet()]))
}

pub(in crate::game) fn shop_wolf(reference: &'static RefItemData) -> (PlayerInventory, PetKeeper) {
    use super::combat_tests::{wolf, wolf_scroll, WOLF};
    let pet = Pet::new(WOLF, reference.common.ref_id, Kind::Attack, wolf(1), i64::MAX);
    let scroll = Item { reference, ..wolf_scroll() };
    (main_bag(&[(17, scroll)]), PetKeeper::new([pet]))
}

/// The scrolls of the real game data name their pet, its bag and its time.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn pickup_scrolls_of_the_client_data_make_a_pet() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        "169841",
    )
    .unwrap();
    crate::world::WorldData::load_data_from(&media).unwrap();
    let mut made = 0;
    for reference in crate::world::WorldData::items().iter().filter(|item| is_pickup_pet_scroll(item)) {
        let mut game = Game::new();
        let item = Item { reference, variance: None, ..scroll() };
        let (owner, peer) = game.join(1, &[(17, item)]);
        *game.app.world_mut().get_mut::<Leveled>(owner).unwrap() = Leveled::new(140, 140);
        game.use_scroll(owner);
        let pending = &game.app.world().resource::<Pending>().0;
        let Some(change) = pending.first() else {
            println!("refused: {} {}", reference.common.ref_id, reference.common.id);
            assert!(matches!(sent(&peer)[..], [Sent::Used(false)]));
            continue;
        };
        made += 1;
        assert!((1..=140).contains(&change.pet.bag.size()));
        assert!(change.pet.expires_at > unix_now() && change.pet.id > 0);
        assert!(matches!(change.effect, Effect::Summon { .. }) && change.bag.len() == 1);
    }
    println!("{made} scrolls make a pet");
    assert!(made > 0);
}

/// Runs in temporary tables on one connection, so no stored data changes.
#[tokio::test]
#[ignore = "needs DATABASE_URL with a migrated development database"]
async fn a_pet_and_its_bag_are_stored_together() {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("DATABASE_URL").unwrap())
        .await
        .unwrap();
    let migration = include_str!("../../../../migrations/20261227000003_companions.sql");
    let tables = format!(
        "CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING ALL);
         CREATE TEMP TABLE characters (id integer PRIMARY KEY, gold bigint NOT NULL DEFAULT 100);
         INSERT INTO characters (id) VALUES (1), (2);
         {}
         {}
         {}
         {}",
        migration.replace("CREATE TABLE", "CREATE TEMP TABLE"),
        // Temporary tables come before stored ones of the same name.
        include_str!("../../../../migrations/20261227000006_pet_growth.sql"),
        include_str!("../../../../migrations/20261227000019_pet_health.sql"),
        include_str!("../../../../migrations/20261229000030_pet_resume.sql"),
    );
    sqlx::raw_sql(&tables).execute(&pool).await.unwrap();
    let mut pet = pet();
    pet.name = "Rex".into();
    pet.bag.set(3, Some(potions(7)));
    let slot = bag_slot(&PlayerInventory::for_test(60), 17);
    let bag = [silkroad_game_base::InventoryChange::AddItem { slot, item: scroll() }];
    let count = "SELECT count(*) FROM character_items WHERE character_id = $1 AND slot = 17";
    let write = store::PetWrite::of(1, &mut pet);
    assert!(store::commit(&pool, &write, &bag, None, None).await == WriteOutcome::Stored);
    let rows = load(&pool, 1).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].stacks(), [(3, 12, 7)]);
    assert!(!rows[0].summoned);
    assert!(store::set_summoned(&pool, 2, PET, true).await.is_err());
    store::set_summoned(&pool, 1, PET, true).await.unwrap();
    // Another character cannot take the pet over, and gets no item either.
    let write = store::PetWrite::of(2, &mut pet);
    assert!(store::commit(&pool, &write, &bag, None, None).await == WriteOutcome::Rejected);
    assert_eq!(sqlx::query_scalar::<_, i64>(count).bind(2).fetch_one(&pool).await.unwrap(), 0);
    assert_eq!(sqlx::query_scalar::<_, i64>(count).bind(1).fetch_one(&pool).await.unwrap(), 1);
    pet.bag.set(3, None);
    let write = store::PetWrite::of(1, &mut pet);
    assert!(store::commit(&pool, &write, &[], None, None).await == WriteOutcome::Stored);
    let rows = load(&pool, 1).await.unwrap();
    assert!(rows[0].stacks().is_empty());
    assert!(rows[0].summoned);
    store::set_summoned(&pool, 1, PET, false).await.unwrap();
    assert!(!load(&pool, 1).await.unwrap()[0].summoned);

    // Growth and a payment. A wallet that differs stops everything.
    let gold = "SELECT gold FROM characters WHERE id = 1";
    pet.hp = 0;
    (pet.experience, pet.hunger) = (77, 5000);
    let write = store::PetWrite::of(1, &mut pet);
    let pay = |before, after| Some(store::Payment { before, after });
    assert!(store::commit(&pool, &write, &[], pay(99, 1), None).await == WriteOutcome::Uncertain);
    assert_eq!(load(&pool, 1).await.unwrap()[0].growth(), (0, 10_000));
    assert!(store::commit(&pool, &write, &[], pay(100, 40), None).await == WriteOutcome::Stored);
    assert_eq!(load(&pool, 1).await.unwrap()[0].growth(), (77, 5000));
    assert_eq!(load(&pool, 1).await.unwrap()[0].hp(), Some(0));
    // A pet from before the column has none, and that is full health.
    sqlx::query("UPDATE character_pets SET hp = NULL").execute(&pool).await.unwrap();
    assert_eq!(load(&pool, 1).await.unwrap()[0].hp(), None);
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).fetch_one(&pool).await.unwrap(), 40);

    // Job experience of a sale. If it differs, the wallet stays as well.
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_jobs (LIKE public.character_jobs INCLUDING ALL);
         INSERT INTO character_jobs (character_id, server_id, alias) VALUES (1, 1, 'Al')",
    )
    .execute(&pool)
    .await
    .unwrap();
    let gain = |before, after| Some(crate::game::jobs::Gain { before, after });
    assert!(store::commit(&pool, &write, &[], pay(40, 60), gain((2, 0), (3, 1))).await == WriteOutcome::Uncertain);
    assert_eq!(sqlx::query_scalar::<_, i64>(gold).fetch_one(&pool).await.unwrap(), 40);
    assert!(store::commit(&pool, &write, &[], pay(40, 60), gain((1, 0), (3, 1))).await == WriteOutcome::Stored);
    let job: (i16, i64) = sqlx::query_as("SELECT level, exp FROM character_jobs").fetch_one(&pool).await.unwrap();
    // A stale escort must roll back the entire payment, including seller XP.
    sqlx::query("INSERT INTO character_jobs(character_id,server_id,alias) VALUES (2,1,'Guard')").execute(&pool).await.unwrap();
    let read_jobs="SELECT level,exp FROM character_jobs ORDER BY character_id";
    let guards = [(2, gain((1,0),(2,101)).unwrap())];
    let trade = gain((3,1),(3,161));
    let stale = [(2,gain((1,9),(2,110)).unwrap())];
    assert!(store::commit_sale(&pool,&write,&[],pay(60,80),trade,&stale).await == WriteOutcome::Uncertain);
    assert_eq!(sqlx::query_as::<_,(i16,i64)>(read_jobs).fetch_all(&pool).await.unwrap(),[(3,1),(1,0)]);
    assert!(store::commit_sale(&pool,&write,&[],pay(60,60),trade,&guards).await == WriteOutcome::Stored);
    assert_eq!(sqlx::query_as::<_,(i16,i64)>(read_jobs).fetch_all(&pool).await.unwrap(),[(3,161),(2,101)]);
    assert_eq!((job, sqlx::query_scalar::<_, i64>(gold).fetch_one(&pool).await.unwrap()), ((3, 1), 60));
}

pub(in crate::game) struct Game {
    pub(in crate::game) app: App,
    pub(super) runtime: Arc<Runtime>,
}

impl Game {
    /// The systems in their order, without the switch.
    pub(super) fn new() -> Self {
        let mut game = Self::bare();
        game.app
            .add_systems(
                Update,
                (
                    commands::settle,
                    commands::resume_pets,
                    commands::use_items,
                    commands::bag_operations,
                    manage::pet_requests,
                    world::advance,
                )
                    .chain(),
            )
            .add_systems(PostUpdate, show::replicate);
        game
    }

    /// No systems. Real commits fail: the pool points at a closed port.
    pub(in crate::game) fn bare() -> Self {
        let runtime = Arc::new(Runtime::new().unwrap());
        let _guard = runtime.enter();
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_millis(100))
            .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
        let mut app = App::new();
        #[cfg(feature = "riding-horses")]
        app.init_resource::<crate::game::mounts::Rides>();
        app.insert_resource(TaskCreator::from(runtime.clone()))
            .insert_resource::<DbPool>(pool.into())
            .init_resource::<Time>()
            .init_resource::<GameConfig>()
            .init_resource::<Companions>()
            .init_resource::<Pending>()
            .init_resource::<ProgressionWrites>()
            .init_resource::<VitalWrites>()
            .init_resource::<EntityIdPool>()
            .init_resource::<EntityLookup>()
            .init_resource::<Parties>()
            .init_resource::<Exchanges>()
            .add_message::<ClientDisconnectedEvent>()
            .add_message::<SpawnDrop>()
            .add_message::<PlayerInputEvent<ItemUseRequest>>()
            .add_message::<PlayerInputEvent<InventoryOperation>>()
            .add_message::<PlayerInputEvent<CompanionRequest>>()
            .add_message::<PlayerInputEvent<DismissPet>>()
            .add_message::<PlayerInputEvent<PetReleaseRequest>>()
            .add_message::<PlayerInputEvent<PetRenameRequest>>()
            .add_message::<PlayerInputEvent<PetSettingsRequest>>();
        Self { app, runtime }
    }

    pub(in crate::game) fn join(&mut self, id: u32, items: &[(u8, Item)]) -> (Entity, DetachedPeer) {
        let (connection, peer) = Connection::detached();
        let mut player = Player::for_test(&format!("Player{id}"));
        player.user.id = id as i32;
        player.character.id = id;
        player.character.state = SpawningState::Finished;
        let object = GameEntity { ref_id: 1907, unique_id: 5000 + id };
        let entity = self
            .app
            .world_mut()
            .spawn((
                Client(connection),
                player,
                object,
                Leveled::new(20, 20),
                Health::new(100),
                place(1000.0),
                main_bag(items),
                GoldPouch::new(0),
                Visibility::with_radius(500.0),
                PetKeeper::new([pet()]),
            ))
            .id();
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(5000 + id, entity);
        (entity, peer)
    }

    pub(in crate::game) fn send<T: Send + Sync + 'static>(&mut self, player: Entity, input: T) {
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    /// This fixture uses a closed database port. Model the completed summon
    /// save before testing a subsequent write in isolation.
    pub(super) fn finish_summon_save(&mut self, owner: Entity, kind: Kind) {
        let mut pets = self.app.world_mut().resource_mut::<Companions>();
        assert!(pets.get_mut(owner, kind).unwrap().remembered);
        self.app.insert_resource(ProgressionWrites::default());
    }

    /// The last blow of this player falls now.
    pub(in crate::game) fn last_blow(&mut self, player: Entity) {
        use crate::game::logout::Combats;
        let now = self.app.world().resource::<Time>().elapsed();
        self.app.init_resource::<Combats>();
        self.app.world_mut().resource_mut::<Combats>().strike_for_test(player, now);
    }

    fn use_scroll(&mut self, player: Entity) {
        let mut type_id = TypeId(3, 2, 1, 2).to_packed_le_bytes();
        // Flags of the item, as the client sends them.
        type_id[0] |= 0x0c;
        self.send(player, ItemUseRequest { slot: 17, type_id, extra: vec![] });
    }

    fn shown(&self, player: Entity) -> Option<u32> {
        self.app.world().resource::<Companions>().shown_pet(player, PET)
    }

    pub(super) fn keeper(&self, player: Entity) -> &PetKeeper {
        self.app.world().get(player).unwrap()
    }

    pub(super) fn drop_item(&mut self, uid: u32, x: f32, item: Item, owner: Option<EntityReference>) -> Entity {
        let drop = Drop { owner, owner_character: None, shared_party: None, item, quest_id: None, trader: None, claimed: false };
        let entity = self.app.world_mut().spawn((drop, place(x))).id();
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, entity);
        entity
    }

    fn shared_drop(&mut self, uid: u32, item: Item, party: u32) -> Entity {
        let ground = self.drop_item(uid, 1000., item, None);
        self.app.world_mut().get_mut::<Drop>(ground).unwrap().shared_party = Some(party);
        ground
    }

    /// Enough time for a pet to reach what it walks to.
    fn walk(&mut self) {
        for _ in 0..20 {
            self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(200));
            self.app.update();
        }
    }

    /// Put a deposit of slot 18 on its way with an answer that the test gives.
    fn deposit(&mut self, player: Entity, pet_uid: u32) -> Sender<WriteOutcome> {
        self.deposit_to(player, pet_uid, pet(), 3)
    }

    fn deposit_to(&mut self, player: Entity, pet_uid: u32, monkey: Pet, pet_slot: u8) -> Sender<WriteOutcome> {
        let operation = Operation::DepositPetItem { pet: pet_uid, inventory_slot: 18, pet_slot };
        let world = self.app.world_mut();
        let bag = world.get::<PlayerInventory>(player).unwrap();
        let (bag, pet, _) = plan_operation(bag, place(1000.0), monkey, operation).unwrap();
        let (answer, result) = tokio::sync::oneshot::channel();
        let character = world.get::<Player>(player).unwrap().character.id;
        let effect = Effect::Move(operation);
        let change = Change { player, character, result: Ticket::Bag(result), outcome: None, bag: bag.into(), pet, effect };
        world.resource_mut::<Pending>().0.push(change);
        world.get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
        world.get_mut::<PetKeeper>(player).unwrap().locked = true;
        answer
    }
}

#[test]
fn twenty_seconds_after_a_fight_only_the_fighter_calls_no_pet() {
    let mut game = Game::new();
    let [(fighter, peer), (other, _peer)] = [1, 2].map(|id| game.join(id, &[(17, scroll())]));
    game.last_blow(fighter);
    for _ in 0..2 {
        game.use_scroll(fighter);
        let codes: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok()).collect();
        assert!(matches!(codes[..], [ItemUseResponse::Failure { error_code: 0x1878 }]), "{codes:?}");
        assert!(game.shown(fighter).is_none());
        let bag = game.app.world().get::<PlayerInventory>(fighter).unwrap();
        assert!(!bag.busy() && bag.get_item_at(bag_slot(bag, 17)).is_some());
        game.wait(9_999);
    }
    game.use_scroll(other);
    assert!(game.shown(other).is_some());
    game.wait(2);
    game.use_scroll(fighter);
    assert!(game.shown(fighter).is_some());
}

#[test]
fn twenty_seconds_after_a_fight_only_the_fighter_keeps_the_pet_out() {
    let mut game = Game::new();
    let [(fighter, peer), (other, _peer)] = [1, 2].map(|id| game.join(id, &[(17, scroll())]));
    let [uid, second] = [fighter, other].map(|player| {
        game.use_scroll(player);
        game.shown(player).unwrap()
    });
    sent(&peer);
    game.last_blow(fighter);
    for _ in 0..2 {
        game.send(fighter, DismissPet { unique_id: uid });
        let codes: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok()).collect();
        assert!(matches!(codes[..], [DismissPetResult::Failure { reason: 0x440d }]), "{codes:?}");
        assert_eq!(game.shown(fighter), Some(uid));
        game.wait(9_999);
    }
    game.send(other, DismissPet { unique_id: second });
    assert_eq!(game.shown(other), None);
    game.wait(2);
    game.send(fighter, DismissPet { unique_id: uid });
    assert_eq!(game.shown(fighter), None);
}

#[test]
fn a_dead_owner_cannot_send_the_pet_away() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    sent(&peer);
    game.app.world_mut().get_mut::<Health>(owner).unwrap().current_health = 0;
    game.send(owner, DismissPet { unique_id: uid });
    let codes: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok()).collect();
    assert!(matches!(codes[..], [DismissPetResult::Failure { reason: 0x4411 }]), "{codes:?}");
    assert_eq!(game.shown(owner), Some(uid));
}

/// Only the button is refused. A pet still leaves with its owner.
#[test]
fn a_pet_leaves_with_an_owner_who_just_fought() {
    let mut game = Game::new();
    let (owner, _peer) = game.join(1, &[(17, scroll())]);
    game.use_scroll(owner);
    assert!(game.shown(owner).is_some());
    game.last_blow(owner);
    game.app.world_mut().entity_mut(owner).despawn();
    game.app.update();
    assert_eq!(game.app.world().resource::<Companions>().active(owner, Kind::Pickup), None);
}

/// Nobody summons after a journey. The pet comes along.
#[test]
fn a_pet_still_follows_its_owner_out_of_a_fight() {
    let mut game = Game::new();
    let (owner, _peer) = game.join(1, &[(17, scroll())]);
    game.last_blow(owner);
    game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().resume.push(PET);
    game.app.update();
    assert!(game.shown(owner).is_some());
}

pub(super) enum Sent {
    Window(RidingInfo),
    Closed(u32),
    Spawn(u32),
    Transport(u32),
    Despawn(u32),
    Used(bool),
    Bag(Result<Reply, Error>),
    Picked(Option<u16>),
    Other,
}

pub(super) fn sent(peer: &DetachedPeer) -> Vec<Sent> {
    std::iter::from_fn(|| peer.sent())
        .map(|packet| {
            let packet = match packet.into_packet::<RidingInfo>() {
                Ok(info) => return Sent::Window(info),
                Err(packet) => packet,
            };
            let packet = match packet.into_packet::<CompanionUpdate>() {
                Ok(CompanionUpdate { companion, change: CompanionChange::Removed }) => return Sent::Closed(companion),
                Ok(_) => return Sent::Other,
                Err(packet) => packet,
            };
            let packet = match packet.into_packet::<EntitySpawn>() {
                Ok(EntitySpawn { data: EntityTypeSpawnData::Companion { unique_id, .. } }) => return Sent::Spawn(unique_id),
                Ok(EntitySpawn { data: EntityTypeSpawnData::Transport { unique_id, .. } }) => return Sent::Transport(unique_id),
                Ok(_) => return Sent::Other,
                Err(packet) => packet,
            };
            let packet = match packet.into_packet::<EntityDespawn>() {
                Ok(despawn) => return Sent::Despawn(despawn.entity_id),
                Err(packet) => packet,
            };
            let packet = match packet.into_packet::<ItemUseResponse>() {
                Ok(reply) => return Sent::Used(matches!(reply, ItemUseResponse::Success { .. })),
                Err(packet) => packet,
            };
            let packet = match packet.into_packet::<InventoryOperationResult>() {
                Ok(InventoryOperationResult::Success(reply)) => return Sent::Bag(Ok(reply)),
                Ok(InventoryOperationResult::Failure(error)) => return Sent::Bag(Err(error)),
                Err(packet) => packet,
            };
            match packet.into_packet::<CompanionResponse>() {
                Ok(CompanionResponse::Success { .. }) => Sent::Picked(None),
                Ok(CompanionResponse::Failure { reason, .. }) => Sent::Picked(Some(reason)),
                Err(_) => Sent::Other,
            }
        })
        .collect()
}

#[test]
fn login_restores_both_kinds_but_never_a_dead_wolf() {
    use super::combat_tests::{wolf, wolf_scroll, WOLF};
    for alive in [true, false] {
        let mut game = Game::new();
        let (owner, peer) = game.join(1, &[(17, scroll()), (18, wolf_scroll())]);
        let mut attack = Pet::new(WOLF, 20, Kind::Attack, wolf(2), i64::MAX);
        if !alive {
            attack.hp = 0;
        }
        let mut keeper = PetKeeper::new([pet(), attack]);
        keeper.resume.extend([PET, WOLF]);
        game.app.world_mut().entity_mut(owner).insert(keeper);
        game.app.update();
        assert!(game.shown(owner).is_some());
        assert_eq!(game.wolf(owner).is_some(), alive);
        let windows = sent(&peer).into_iter().filter(|m| matches!(m, Sent::Window(_))).count();
        assert_eq!(windows, if alive { 2 } else { 1 });
    }
}

#[test]
fn traveling_pets_refresh_before_a_distant_follow_correction() {
    use super::combat_tests::{wolf, wolf_scroll, WOLF};
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll()), (18, wolf_scroll())]);
    let mut keeper = PetKeeper::new([pet(), Pet::new(WOLF, 20, Kind::Attack, wolf(2), i64::MAX)]);
    keeper.resume.extend([PET, WOLF]);
    game.app.world_mut().entity_mut(owner).insert(keeper);
    game.app.update();
    sent(&peer);

    // Simulate a long trip with a short server-side leash throughout.
    // Crossing back over the same border must not churn either pet window.
    for (x, renew) in [(3200., false), (3900., true), (3800., false), (3900., false), (1000., true)] {
        game.app.world_mut().entity_mut(owner).insert(place(x));
        let mut pets = game.app.world_mut().resource_mut::<Companions>();
        let old = [Kind::Pickup, Kind::Attack].map(|kind| {
            let pet = pets.get_mut(owner, kind).unwrap();
            pet.position = place(x - 100.);
            pet.destination = None;
            (kind, pet.object.unique_id)
        });
        game.app.update();
        let messages = sent(&peer);
        for (kind, id) in old {
            let pet = &game.app.world().resource::<Companions>().0[&(owner, kind)];
            let current = pet.object.unique_id;
            assert_eq!(current != id, renew);
            if renew {
                assert!(pet.destination.is_none());
                assert_eq!(pet.spawn_region, place(x).location().region());
                assert!(messages.iter().any(|m| matches!(m, Sent::Despawn(old) if *old == id)));
                assert!(messages.iter().any(|m| matches!(m, Sent::Spawn(new) if *new == current)));
                assert!(messages.iter().any(|m| matches!(m, Sent::Window(info) if info.vehicle == current)));
            }
        }
    }
}

#[test]
fn blocked_follow_does_not_walk_through_a_wall_or_postpone_recall() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    game.use_scroll(owner);
    let old = game.shown(owner).unwrap();
    sent(&peer);
    game.app.insert_resource(crate::ext::Navmesh::walled_for_test(place(1000.).location().region(), Some(1150.)));
    for x in [1350., 1699.] {
        game.app.world_mut().entity_mut(owner).insert(place(x));
        game.app.update();
        let pet = &game.app.world().resource::<Companions>().0[&(owner, Kind::Pickup)];
        assert!(pet.destination.is_none());
        assert_eq!(pet.position.distance_to(&place(1000.)), 0.);
        assert_eq!(pet.object.unique_id, old);
    }
    game.app.world_mut().entity_mut(owner).insert(place(1700.));
    game.app.update();
    let pet = &game.app.world().resource::<Companions>().0[&(owner, Kind::Pickup)];
    assert_ne!(pet.object.unique_id, old);
    assert!((100.0..=225.0).contains(&pet.position.distance_to(&place(1700.))));
}

#[test]
fn spacing_separates_followers_on_summon_while_walking_and_when_the_owner_steps_on_one() {
    use super::combat_tests::{wolf, wolf_scroll, WOLF};
    let mut game = Game::new();
    game.app.insert_resource(crate::ext::Navmesh::flat_for_test(place(1000.).location().region()));
    let (owner, _peer) = game.join(1, &[(17, scroll()), (18, wolf_scroll())]);
    let mut keeper = PetKeeper::new([pet(), Pet::new(WOLF, 20, Kind::Attack, wolf(2), i64::MAX)]);
    keeper.resume.extend([PET, WOLF]);
    game.app.world_mut().entity_mut(owner).insert(keeper);
    game.app.update();
    let check = |game: &Game| {
        let pets = game.app.world().resource::<Companions>();
        let player = game.app.world().get::<Position>(owner).unwrap();
        let [a, b] = [Kind::Pickup, Kind::Attack].map(|kind| pets.0[&(owner, kind)].position);
        for gap in [a.distance_to(&b), a.distance_to(player), b.distance_to(player)] {
            assert!(gap >= 100., "gap was {} m", gap.sqrt() / 10.);
        }
        [a, b]
    };
    check(&game);
    game.app.world_mut().entity_mut(owner).insert(place(1200.));
    for _ in 0..60 {
        game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(100));
        game.app.update();
        check(&game);
    }
    let pets = check(&game);
    assert!(pets.iter().all(|p| p.distance_to(&place(1200.)) <= 50. * 50.));
    game.app.world_mut().entity_mut(owner).insert(pets[0]);
    game.app.update();
    let settled = check(&game);
    game.app.update();
    assert!(settled.iter().zip(check(&game)).all(|(p, q)| p.distance_to(&q) == 0.));
}

#[test]
fn pickup_and_attack_pets_reappear_at_the_owner_from_exactly_seventy_meters() {
    use super::combat_tests::{wolf, wolf_scroll, WOLF};
    let mut game = Game::new();
    game.app.insert_resource(crate::ext::Navmesh::flat_for_test(place(1000.).location().region()));
    let (owner, peer) = game.join(1, &[(17, scroll()), (18, wolf_scroll())]);
    let (viewer, observer) = game.join(2, &[]);
    let object = *game.app.world().get::<GameEntity>(owner).unwrap();
    game.app.world_mut().get_mut::<Visibility>(viewer).unwrap().entities_in_radius.insert(EntityReference(owner, object));
    let mut keeper = PetKeeper::new([pet(), Pet::new(WOLF, 20, Kind::Attack, wolf(2), i64::MAX)]);
    keeper.resume.extend([PET, WOLF]);
    game.app.world_mut().entity_mut(owner).insert(keeper);
    game.app.update();
    sent(&peer);
    sent(&observer);

    for distance in [699.0, 700.0, 1000.0, 1250.0] {
        let mut pets = game.app.world_mut().resource_mut::<Companions>();
        let old = [Kind::Pickup, Kind::Attack].map(|kind| {
            let pet = pets.get_mut(owner, kind).unwrap();
            pet.position = place(1000.0 + distance);
            pet.destination = Some(place(1000.0).position());
            (kind, pet.object.unique_id)
        });
        game.app.update();
        let messages = sent(&peer);
        let observed = sent(&observer);
        for (kind, id) in old {
            let pet = &game.app.world().resource::<Companions>().0[&(owner, kind)];
            let current = pet.object.unique_id;
            if distance < 700.0 {
                assert_eq!(current, id);
                assert!(pet.position.distance_to(&place(1000.0)) > 0.0);
                continue;
            }
            assert_ne!(current, id);
            assert!((100.0..=400.0).contains(&pet.position.distance_to(&place(1000.0))));
            assert!(pet.destination.is_none());
            assert!(messages.iter().any(|m| matches!(m, Sent::Window(info) if info.vehicle == current)));
            for packets in [&messages, &observed] {
                assert!(packets.iter().any(|m| matches!(m, Sent::Despawn(old) if *old == id)));
                assert!(packets.iter().any(|m| matches!(m, Sent::Spawn(new) if *new == current)));
            }
        }
    }
}

#[test]
fn login_skips_expired_or_missing_scrolls() {
    let mut game = Game::new();
    let (owner, _peer) = game.join(1, &[(17, scroll())]);
    let mut keeper = game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap();
    keeper.resume.extend([PET, PET + 1]);
    let pet = keeper.get_mut(PET).unwrap();
    pet.expires_at = unix_now() - 1;
    pet.bag.set(3, Some(potions(1)));
    game.app.update();
    assert!(game.shown(owner).is_none());
    assert!(game.keeper(owner).resume.is_empty());
    game.use_scroll(owner);
    assert!(game.shown(owner).is_some(), "manual recovery of bag contents");
}

/// What is left of a letter in the code page of the client, see `TypedText`.
#[test]
fn a_name_with_an_unreadable_letter_is_refused_and_the_pet_keeps_its_own() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    let before = game.keeper(owner).get(PET).unwrap().name.clone();
    sent(&peer);
    game.send(owner, PetRenameRequest { pet, name: "J\u{FFFD}rg".into() });
    let codes: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok()).collect();
    assert!(matches!(codes[..], [PetRenameResponse::Failure { reason: 0x440e }]), "{codes:?}");
    assert_eq!(game.keeper(owner).get(PET).unwrap().name, before);
}

#[test]
fn login_restores_once_without_an_item_use_reply() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().resume.push(PET);
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Loading;
    game.app.update();
    assert!(game.shown(owner).is_none());
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    let uid = game.shown(owner).unwrap();
    assert!(!sent(&peer).iter().any(|m| matches!(m, Sent::Used(_))));
    game.send(owner, DismissPet { unique_id: uid });
    game.app.update();
    assert!(game.shown(owner).is_none());
}

#[test]
fn a_pet_is_shown_once_and_leaves_with_its_window() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    let messages = sent(&peer);
    assert!(matches!(messages[0], Sent::Used(true)));
    assert!(messages.iter().any(|m| matches!(m, Sent::Window(info) if info.vehicle == uid)));
    assert!(matches!(messages.last(), Some(Sent::Spawn(id)) if *id == uid));
    game.use_scroll(owner);
    assert!(sent(&peer).iter().all(|m| matches!(m, Sent::Used(false))), "one pet at a time");

    // Someone else's number is refused.
    game.send(owner, DismissPet { unique_id: uid + 1 });
    assert_eq!(game.shown(owner), Some(uid));
    sent(&peer);
    game.send(owner, DismissPet { unique_id: uid });
    let messages = sent(&peer);
    assert_eq!(game.shown(owner), None);
    assert_eq!(messages.iter().filter(|m| matches!(m, Sent::Closed(id) if *id == uid)).count(), 1);
    assert_eq!(messages.iter().filter(|m| matches!(m, Sent::Despawn(id) if *id == uid)).count(), 1);
    game.use_scroll(owner);
    assert!(game.shown(owner).is_some(), "the scroll can be used again");
}

#[test]
fn pet_charm_only_animates_the_callers_pet_for_known_viewers() {
    use silkroad_protocol::mounts::{COMPANION_CHARM, CompanionResponse};
    use silkroad_protocol::world::Emote;
    let mut game = Game::new();
    game.app.add_systems(Update, super::charm::requests);
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let (viewer, other) = game.join(2, &[]);
    let (_, distant) = game.join(3, &[]);
    let object = *game.app.world().get::<GameEntity>(owner).unwrap();
    game.app.world_mut().get_mut::<Visibility>(viewer).unwrap()
        .entities_in_radius.insert(EntityReference(owner, object));
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    for p in [&peer, &other, &distant] { sent(p); }
    let charm = |payload| CompanionRequest { vehicle: uid, operation: COMPANION_CHARM, payload };
    let animations = |p: &DetachedPeer| {
        std::iter::from_fn(|| p.sent()).filter_map(|p| p.into_packet::<Emote>().ok())
            .map(|e| (e.uid, e.action)).collect::<Vec<_>>()
    };
    game.send(owner, charm(vec![]));
    assert!(matches!(peer.sent().unwrap().into_packet::<CompanionResponse>(), Ok(CompanionResponse::Success { .. })));
    assert_eq!(animations(&peer), [(uid, 1)]);
    assert_eq!(animations(&other), [(uid, 1)]);
    assert!(animations(&distant).is_empty());
    for (player, client, payload) in [(viewer, &other, vec![]), (owner, &peer, vec![1])] {
        game.send(player, charm(payload));
        assert!(matches!(client.sent().unwrap().into_packet::<CompanionResponse>(), Ok(CompanionResponse::Failure { .. })));
        assert!(animations(&peer).is_empty() && animations(&other).is_empty());
    }
}

#[test]
fn others_see_the_pet_and_a_loading_owner_gets_it_back_with_a_new_number() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let (viewer, viewer_peer) = game.join(2, &[]);
    let object = *game.app.world().get::<GameEntity>(owner).unwrap();
    let mut view = game.app.world_mut().get_mut::<Visibility>(viewer).unwrap();
    view.entities_in_radius.insert(EntityReference(owner, object));
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    let messages = sent(&viewer_peer);
    assert!(messages.iter().any(|m| matches!(m, Sent::Spawn(id) if *id == uid)));
    assert!(!messages.iter().any(|m| matches!(m, Sent::Window(_))), "only the owner gets a window");
    sent(&peer);

    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Loading;
    game.app.update();
    assert!(sent(&peer).is_empty(), "the client is rebuilding its world");
    assert!(matches!(sent(&viewer_peer)[..], [Sent::Despawn(id)] if id == uid));
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    let fresh = game.shown(owner).unwrap();
    assert_ne!(fresh, uid);
    let messages = sent(&peer);
    assert!(matches!(messages[0], Sent::Closed(id) if id == uid));

    game.app.world_mut().entity_mut(owner).despawn();
    sent(&viewer_peer);
    game.app.update();
    assert!(matches!(sent(&viewer_peer)[..], []) || game.shown(owner).is_none());
    assert_eq!(game.app.world().resource::<Companions>().active(owner, Kind::Pickup), None);
}

#[test]
fn a_stored_move_changes_both_bags_and_a_rejected_one_changes_nothing() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll()), (18, potions(3))]);
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    sent(&peer);
    let held = |game: &Game| {
        let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
        let pet = game.keeper(owner).get(PET).unwrap();
        (bag.get_item_at(bag_slot(bag, 18)).is_some(), pet.bag.get(3).is_some(), bag.busy())
    };
    let answer = game.deposit(owner, uid);
    game.app.update();
    assert_eq!(held(&game), (true, false, true), "nothing changes before the commit");
    game.send(owner, DismissPet { unique_id: uid });
    assert_eq!(game.shown(owner), Some(uid), "the pet stays while its bag is locked");
    sent(&peer);
    answer.send(WriteOutcome::Rejected).ok();
    game.app.update();
    assert_eq!(held(&game), (true, false, false));
    assert!(matches!(sent(&peer)[..], [Sent::Bag(Err(_))]));

    let answer = game.deposit(owner, uid);
    // The owner teleports before the commit. The answer waits for the new pet.
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Loading;
    answer.send(WriteOutcome::Stored).ok();
    game.app.update();
    assert_eq!(held(&game), (true, false, true));
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    game.app.update();
    assert_eq!(held(&game), (false, true, false));
    let fresh = game.shown(owner).unwrap();
    let messages = sent(&peer);
    assert!(matches!(messages.last(), Some(Sent::Bag(Ok(Reply::DepositPetItem { pet, .. }))) if *pet == fresh));
}

#[test]
fn a_later_pet_deposit_restores_the_first_page_and_the_selected_cell() {
    for (slot, occupied) in [(28, false), (113, true)] {
        let mut game = Game::new();
        let (owner, peer) = game.join(1, &[(17, scroll()), (18, potions(3))]);
        game.use_scroll(owner);
        let uid = game.shown(owner).unwrap();
        sent(&peer);
        let mut monkey = pet();
        monkey.bag = PetBag::new(140);
        let first = slot % PET_BAG_PAGE;
        if occupied {
            monkey.bag.set(first, Some(herbs(50)));
            monkey.bag.set(slot, Some(potions(4)));
        }

        game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().put(monkey.clone());
        let answer = game.deposit_to(owner, uid, monkey.clone(), slot);
        answer.send(WriteOutcome::Rejected).ok();
        game.app.update();
        assert!(matches!(sent(&peer)[..], [Sent::Bag(Err(_))]));

        let answer = game.deposit_to(owner, uid, monkey, slot);
        answer.send(WriteOutcome::Stored).ok();
        game.app.update();
        let messages = sent(&peer);
        let [Sent::Bag(Ok(Reply::DepositPetItem { pet, pet_slot, .. })),
             Sent::Bag(Ok(Reply::DropPetItem { pet: cleared_pet, slot: cleared })), restore @ ..,
             Sent::Bag(Ok(Reply::PetPickup { pet: target_pet, slot: target, item }))] = &messages[..]
        else { panic!("expected a deposit receipt, first-page clear and item updates") };
        assert_eq!((*cleared_pet, *cleared), (uid, first));
        assert_eq!((*pet, *pet_slot, *target_pet, *target), (uid, slot, uid, slot));
        assert_eq!(item.content.res_id, 12);
        assert_eq!(item.content.expendable_data.as_ref().unwrap().stack_size, if occupied { 7 } else { 3 });
        match restore {
            [] if !occupied => {},
            [Sent::Bag(Ok(Reply::PetPickup { pet, slot: original, item })),
             Sent::Bag(Ok(Reply::DropPetItem { pet: dst, slot: cleared }))] if occupied => {
                assert_eq!((*dst, *cleared), (uid, slot));
                assert_eq!((*pet, *original, item.content.res_id), (uid, first, 13));
                assert_eq!(item.content.expendable_data.as_ref().unwrap().stack_size, 50);
            }
            _ => panic!("wrong first-page correction"),
        }
    }
}

#[test]
fn an_unknown_commit_keeps_everything_locked_and_disconnects() {
    let mut game = Game::new();
    let (owner, _peer) = game.join(1, &[(17, scroll()), (18, potions(3))]);
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    drop(game.deposit(owner, uid));
    game.app.update();
    assert!(game.keeper(owner).locked);
    assert!(game.app.world().get::<PlayerInventory>(owner).unwrap().busy());
    assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
}

#[test]
fn a_dropped_item_appears_only_after_the_commit_even_without_its_owner() {
    for (outcome, drops) in [(WriteOutcome::Stored, 1), (WriteOutcome::Rejected, 0)] {
        let mut game = Game::new();
        let (owner, _peer) = game.join(1, &[]);
        let mut pet = pet();
        pet.bag.set(0, Some(potions(3)));
        let bag = PlayerInventory::for_test(60);
        let operation = Operation::DropPetItem { pet: 1, slot: 0 };
        let (bag, pet, effect) = plan_operation(&bag, place(1000.0), pet, operation).unwrap();
        assert!(pet.bag.get(0).is_none());
        let (answer, result) = tokio::sync::oneshot::channel();
        let result = Ticket::Bag(result);
        let change = Change { player: owner, character: 1, result, outcome: None, bag: bag.into(), pet, effect };
        game.app.world_mut().resource_mut::<Pending>().0.push(change);
        game.app.world_mut().entity_mut(owner).despawn();
        game.app.update();
        assert_eq!(game.app.world().resource::<Messages<SpawnDrop>>().len(), 0);
        answer.send(outcome).ok();
        game.app.update();
        assert_eq!(game.app.world().resource::<Messages<SpawnDrop>>().len(), drops);
        assert!(game.app.world().resource::<Pending>().0.is_empty());
    }
}

#[test]
fn requests_for_a_missing_pet_or_a_busy_bag_are_refused() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll()), (18, potions(3))]);
    let deposit = |pet| InventoryOperation { data: Operation::DepositPetItem { pet, inventory_slot: 18, pet_slot: 0 } };
    game.send(owner, deposit(1));
    assert!(matches!(sent(&peer)[..], [Sent::Bag(Err(Error::InvalidTarget))]));
    game.use_scroll(owner);
    let uid = game.shown(owner).unwrap();
    sent(&peer);
    game.finish_summon_save(owner, Kind::Pickup);
    game.send(owner, deposit(uid + 1));
    assert!(matches!(sent(&peer)[..], [Sent::Bag(Err(Error::InvalidTarget))]));
    game.app.world_mut().get_mut::<Health>(owner).unwrap().current_health = 0;
    game.send(owner, deposit(uid));
    assert!(matches!(sent(&peer)[..], [Sent::Bag(Err(Error::Busy))]));
    game.app.world_mut().get_mut::<Health>(owner).unwrap().current_health = 1;
    // Two requests in one tick: the second meets the lock of the first.
    game.app.world_mut().write_message(PlayerInputEvent::new(owner, deposit(uid)));
    game.send(owner, deposit(uid));
    assert!(matches!(sent(&peer)[..], [Sent::Bag(Err(Error::Busy))]));
    assert_eq!(game.app.world().resource::<Pending>().0.len(), 1);
    // The database is unreachable, so the change is rolled back.
    for _ in 0..2000 {
        if !game.keeper(owner).locked {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        game.app.update();
    }
    assert!(!game.keeper(owner).locked);
    assert!(game.keeper(owner).get(PET).unwrap().bag.get(0).is_none());
    let _ = &game.runtime;
}

fn collect(pet: u32, drop: u32) -> CompanionRequest {
    CompanionRequest { vehicle: pet, operation: COMPANION_PICKUP, payload: drop.to_le_bytes().to_vec() }
}

#[test]
fn a_pet_delivers_owned_event_items_and_defers_quest_credit() {
    use crate::game::quest::QuestPickup;

    let mut game = Game::new();
    game.app.add_message::<QuestPickup>();
    let mut rubber = item(36260, TypeId(3, 3, 9, 0), 1);
    let mut reference = rubber.reference.clone();
    reference.common.id = "ITEM_ETC_E101216_RUBBER".into();
    rubber.reference = Box::leak(Box::new(reference));
    let (owner, peer) = game.join(1, &[(17, scroll()), (18, rubber)]);
    let (stranger, _other) = game.join(2, &[]);
    let who = |player| Some(EntityReference(player, *game.app.world().get::<GameEntity>(player).unwrap()));
    let (mine, theirs) = (who(owner), who(stranger));
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    sent(&peer);
    let bolt = item(40198, TypeId(3, 3, 9, 0), 1);
    for (uid, obj, holder, reason) in [
        (9001, rubber, theirs, 0x1812),
        (9002, rubber, None, 0x1812),
        (9003, bolt, mine, 0x1839),
        (9004, item(42566, TypeId(3, 3, 9, 0), 1), mine, 0x1839),
    ] {
        let ground = game.drop_item(uid, 1000., obj, holder);
        game.send(owner, collect(pet, uid));
        game.walk();
        assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(Some(r)) if *r == reason)), "{uid}");
        assert!(!game.app.world().get::<Drop>(ground).unwrap().claimed);
    }
    let ground = game.drop_item(9005, 1000., rubber, mine);
    game.send(owner, collect(pet, 9005));
    game.walk();
    assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(None))));
    assert!(game.app.world().get_entity(ground).is_err());
    let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
    assert_eq!(bag.get_item_at(bag_slot(bag, 18)).unwrap().stack_size(), 2);
    assert!(game.keeper(owner).get(PET).unwrap().bag.get(0).is_none());

    let ground = game.drop_item(9006, 1000., bolt, mine);
    game.app.world_mut().get_mut::<Drop>(ground).unwrap().quest_id = Some(1248);
    game.send(owner, collect(pet, 9006));
    let mut orders = game.app.world_mut().resource_mut::<Messages<QuestPickup>>();
    let order = orders.drain().next().expect("journal pickup at the pet's feet");
    assert_eq!((order.player, order.drop, order.pet), (owner, ground, Some((pet, 9006))));
    assert!(!sent(&peer).iter().any(|m| matches!(m, Sent::Picked(_))));
    assert!(game.app.world().get_entity(ground).is_ok());
}

#[test]
fn a_pet_brings_drops_that_its_owner_may_take() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let (stranger, _other) = game.join(2, &[]);
    let object = *game.app.world().get::<GameEntity>(stranger).unwrap();
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    sent(&peer);
    let request = |uid| collect(pet, uid);
    let viewer = game.app.world().get::<GameEntity>(owner).unwrap();
    let account = game.app.world().get::<Player>(owner).unwrap();
    let parties = game.app.world().resource::<Parties>();
    let mut pile = Drop { owner: None, owner_character: None, shared_party: None, item: potions(3), quest_id: None, trader: None, claimed: false };
    let wire = |pile: &Drop| crate::game::visibility::drop_owner(pile, owner, viewer, account, parties);
    assert_eq!(wire(&pile), None);
    pile.owner = Some(EntityReference(stranger, object));
    assert_eq!(wire(&pile), Some(u32::MAX));
    pile.owner = Some(EntityReference(owner, *viewer));
    // The ID that 3013 gives to the client as its own.
    assert_eq!(wire(&pile), Some(viewer.unique_id));
    assert_ne!(wire(&pile), Some(account.user.id as u32));

    let free = game.drop_item(9001, 1200.0, potions(3), None);
    game.send(owner, request(9001));
    assert!(sent(&peer).iter().all(|m| matches!(m, Sent::Other)), "the pet has to walk first");
    game.send(owner, request(9001));
    assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(Some(0x1813)))), "one drop at a time");
    game.walk();
    let messages = sent(&peer);
    assert!(messages.iter().any(|m| matches!(m, Sent::Bag(Ok(Reply::PetPickup { slot: 0, .. })))));
    assert!(messages.iter().any(|m| matches!(m, Sent::Picked(None))));
    assert!(game.app.world().get_entity(free).is_err());
    assert_eq!(game.keeper(owner).get(PET).unwrap().bag.get(0).unwrap().stack_size(), 3);

    let theirs = game.drop_item(9002, 1000.0, potions(1), Some(EntityReference(stranger, object)));
    let far = game.drop_item(9003, 1600.0, potions(1), None);
    let pets_scroll = game.drop_item(9004, 1000.0, scroll(), None);
    let large = game.drop_item(9005, 1000.0, potions(60000), None);
    for (uid, reason) in [(9002, 0x1812), (9003, 3), (9004, 0x1839), (9005, 0x18b4), (4, 3), (5002, 3)] {
        game.send(owner, request(uid));
        game.walk();
        assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(Some(r)) if *r == reason)), "{uid}");
    }
    for drop in [theirs, far, pets_scroll, large] {
        assert!(!game.app.world().get::<Drop>(drop).unwrap().claimed);
    }
    game.send(owner, collect(pet + 1, 9003));
    assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(Some(1)))));
}

#[test]
fn a_pet_leaves_when_its_time_is_over_and_returns_only_to_hand_over_items() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    game.use_scroll(owner);
    let expire = |game: &mut Game| {
        let mut keeper = game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap();
        keeper.get_mut(PET).unwrap().expires_at = unix_now() - 1;
    };
    expire(&mut game);
    game.app.update();
    assert_eq!(game.shown(owner), None);
    sent(&peer);
    game.use_scroll(owner);
    assert!(matches!(sent(&peer)[..], [Sent::Used(false)]));
    let mut keeper = game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap();
    keeper.get_mut(PET).unwrap().bag.set(0, Some(potions(1)));
    game.use_scroll(owner);
    game.app.update();
    assert!(game.shown(owner).is_some());
}

#[test]
fn a_stray_number_is_no_pet_but_a_stored_or_unknown_one_stays_locked() {
    let keeper = PetKeeper::new([pet()]);
    assert_eq!(keeper.of_scroll(&scroll()).map(|pet| pet.map(|pet| pet.id)), Ok(Some(PET)));
    for stray in [
        Item { variance: None, ..scroll() },
        Item { variance: Some(PET + 1), ..scroll() },
        // The number of a pet that belongs to another scroll.
        Item { variance: Some(PET), ..item(15, TypeId(3, 2, 1, 2), 1) },
    ] {
        assert!(matches!(keeper.of_scroll(&stray), Ok(None)));
        assert!(keeper.resting_scroll(&stray).is_none());
    }

    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let mut keeper = PetKeeper::new([]);
    keeper.unreadable.insert(PET);
    assert!(keeper.of_scroll(&scroll()).is_err());
    game.app.world_mut().entity_mut(owner).insert(keeper);
    game.use_scroll(owner);
    assert!(matches!(sent(&peer)[..], [Sent::Used(false)]));
    game.app.world_mut().entity_mut(owner).remove::<PetKeeper>();
    game.use_scroll(owner);
    assert!(matches!(sent(&peer)[..], [Sent::Used(false)]));
    assert!(game.app.world().resource::<Pending>().0.is_empty());
}

#[test]
fn pickup_pet_delivers_winter_snowflakes_in_party_order() {
    use crate::game::events::seasonal::{simulate_final_wave, Seasonal};

    let mut game = Game::new();
    let flake = item(28244, TypeId(3, 3, 9, 0), 1);
    let (owner, peer) = game.join(1, &[(17, scroll()), (18, flake)]);
    let (mate, _other) = game.join(2, &[(18, flake)]);
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    sent(&peer);
    game.app.init_resource::<Seasonal>();
    let party = Parties::for_test(&[owner, mate], 2);
    let share = party.loot_party(owner).unwrap();
    game.app.insert_resource(party);

    let ground = game.shared_drop(9001, flake, share);
    game.send(owner, collect(pet, 9001));
    game.walk();
    assert!(!game.app.world().get::<Drop>(ground).unwrap().claimed, "winter is inactive");
    sent(&peer);

    simulate_final_wave(game.app.world_mut());
    let count = |game: &Game, entity| {
        let bag = game.app.world().get::<PlayerInventory>(entity).unwrap();
        bag.get_item_at(bag_slot(bag, 18)).unwrap().stack_size()
    };
    for (uid, expected) in [(9001, [2, 1]), (9002, [2, 2])] {
        let drop = if uid == 9001 { ground } else { game.shared_drop(uid, flake, share) };
        game.send(owner, collect(pet, uid));
        game.walk();
        assert_eq!([count(&game, owner), count(&game, mate)], expected);
        assert!(game.app.world().get_entity(drop).is_err());
        assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(None))));
        game.send(owner, collect(pet, uid));
        game.walk();
        assert_eq!([count(&game, owner), count(&game, mate)], expected);
    }
    assert!(game.keeper(owner).get(PET).unwrap().bag.get(0).is_none());
}

#[test]
fn shared_pet_pickup_respects_membership_and_player_bag_capacity() {
    let mut game = Game::new();
    let mut rubber = item(36260, TypeId(3, 3, 9, 0), 1);
    let mut reference = rubber.reference.clone();
    reference.common.id = "ITEM_ETC_E101216_RUBBER".into();
    rubber.reference = Box::leak(Box::new(reference));
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let (mate, _other) = game.join(2, &[]);
    let (outsider, _third) = game.join(3, &[]);
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    sent(&peer);
    let party = Parties::for_test(&[outsider, mate], 2);
    let share = party.loot_party(mate).unwrap();
    game.app.insert_resource(party);
    let ground = game.shared_drop(9001, rubber, share);
    let visible_owner = |game: &Game, viewer| {
        let world = game.app.world();
        crate::game::visibility::drop_owner(
            world.get::<Drop>(ground).unwrap(),
            viewer,
            world.get::<GameEntity>(viewer).unwrap(),
            world.get::<Player>(viewer).unwrap(),
            world.resource::<Parties>(),
        )
    };
    assert_eq!(visible_owner(&game, owner), Some(u32::MAX));
    assert_eq!(visible_owner(&game, mate), Some(game.app.world().get::<GameEntity>(mate).unwrap().unique_id));
    let attempt = |game: &mut Game| {
        game.send(owner, collect(pet, 9001));
        game.walk();
        sent(&peer)
    };
    assert!(attempt(&mut game).iter().any(|m| matches!(m, Sent::Picked(Some(0x1839)))));
    assert!(!game.app.world().get::<Drop>(ground).unwrap().claimed);

    let party = Parties::for_test(&[owner, mate], 2);
    game.app.world_mut().get_mut::<Drop>(ground).unwrap().shared_party = party.loot_party(owner);
    game.app.insert_resource(party);
    assert_eq!(visible_owner(&game, owner), Some(game.app.world().get::<GameEntity>(owner).unwrap().unique_id));
    for member in [owner, mate] {
        let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(member).unwrap();
        while let Some(slot) = bag.empty_slot() {
            bag.put_item_at(slot, potions(50)).unwrap();
        }
    }
    assert!(attempt(&mut game).iter().any(|m| matches!(m, Sent::Picked(Some(0x1807)))));
    assert!(!game.app.world().get::<Drop>(ground).unwrap().claimed);
    let slot = bag_slot(game.app.world().get::<PlayerInventory>(mate).unwrap(), 18);
    game.app.world_mut().get_mut::<PlayerInventory>(mate).unwrap().remove_from_slot(slot);
    assert!(attempt(&mut game).iter().any(|m| matches!(m, Sent::Picked(None))));
    assert!(game.app.world().get_entity(ground).is_err());
    let bag = game.app.world().get::<PlayerInventory>(mate).unwrap();
    assert_eq!(bag.get_item_at(slot).unwrap().reference.common.ref_id, 36260);
    assert!(game.keeper(owner).get(PET).unwrap().bag.get(0).is_none());
}

#[test]
fn shared_rewards_can_bypass_pet_storage_but_not_pickup_rules() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let (mate, _other) = game.join(2, &[]);
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    sent(&peer);
    let party = Parties::for_test(&[owner, mate], 2);
    let share = party.loot_party(owner).unwrap();
    game.app.insert_resource(party);
    for (uid, obj) in [
        (9001, item(40198, TypeId(3, 3, 9, 0), 1)),
        (9002, item(35024, TypeId(3, 3, 8, 3), 1)),
    ] {
        let ground = game.shared_drop(uid, obj, share);
        game.send(owner, collect(pet, uid));
        game.walk();
        assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(Some(0x1839)))));
        assert!(!game.app.world().get::<Drop>(ground).unwrap().claimed);
    }
    let mut reward = item(24423, TypeId(3, 3, 3, 3), 1);
    let mut reference = reward.reference.clone();
    reference.common.id = "ITEM_EVENT_REVERSE_RETURN_SCROLL".into();
    reward.reference = Box::leak(Box::new(reference));
    reward.variance = Some(crate::game::loot::BOUND_REWARD);
    let ground = game.shared_drop(9003, reward, share);
    game.send(owner, collect(pet, 9003));
    game.walk();
    assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(None))));
    let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
    assert!(bag.items().any(|(_, item)| crate::game::loot::is_bound_reward(item)));
    assert!(game.keeper(owner).get(PET).unwrap().bag.get(0).is_none());
}

#[test]
fn a_pet_brings_gold_to_the_whole_sharing_party() {
    let mut game = Game::new();
    let (owner, peer) = game.join(1, &[(17, scroll())]);
    let (mate, _other) = game.join(2, &[]);
    game.use_scroll(owner);
    let pet = game.shown(owner).unwrap();
    game.app.insert_resource(Parties::for_test(&[owner, mate], 2));
    let identity = EntityReference(owner, *game.app.world().get::<GameEntity>(owner).unwrap());
    let gold = |game: &Game, player| game.app.world().get::<GoldPouch>(player).unwrap().amount();
    let before = [gold(&game, owner), gold(&game, mate)];
    let pile = Item { type_data: ItemTypeData::Gold { amount: 101 }, ..potions(1) };
    game.drop_item(9001, 1000.0, pile, Some(identity));
    sent(&peer);
    game.send(owner, collect(pet, 9001));
    game.walk();
    assert_eq!([gold(&game, owner) - before[0], gold(&game, mate) - before[1]], [51, 50]);
    assert!(sent(&peer).iter().any(|m| matches!(m, Sent::Picked(None))));
}
