use super::cargo_tests::{cart, goods, CART};
use super::commands::{Owner, Pending, Store};
use super::store::{self, Payment};
use super::tests::*;
use super::transport_sale::{payout, sell, Sold};
use super::*;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::GameEntity;
use crate::event::ClientDisconnectedEvent;
use crate::ext::DbPool;
use crate::persistence::WriteOutcome;
use crate::world::WorldData;
use bevy::ecs::system::RunSystemOnce;
use silkroad_protocol::inventory::{InventoryOperationResponseData as Reply, InventoryOperationResult};

const SOLD: Sold = Sold { id: CART, scroll: 15, slot: 17 };

/// One character with 100 gold, a summoned empty transport and its scroll.
async fn stored_cart() -> sqlx::PgPool {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await.unwrap();
    sqlx::raw_sql(
        "CREATE TEMP TABLE character_items (LIKE public.character_items INCLUDING ALL);
         CREATE TEMP TABLE character_pets (LIKE public.character_pets INCLUDING ALL);
         CREATE TEMP TABLE character_pet_items (LIKE public.character_pet_items INCLUDING ALL);
         CREATE TEMP TABLE characters (id integer PRIMARY KEY, gold bigint NOT NULL);
         INSERT INTO characters VALUES (1, 100), (2, 100);
         SET search_path = pg_temp, pg_catalog;",
    ).execute(&pool).await.unwrap();
    let slot = bag_slot(&PlayerInventory::for_test(60), 17);
    let bag = [silkroad_game_base::InventoryChange::AddItem { slot, item: super::cargo_tests::cart_scroll() }];
    let write = store::PetWrite::of(1, &mut cart(3));
    assert!(store::commit(&pool, &write, &bag, None, None).await == WriteOutcome::Stored);
    store::set_summoned(&pool, 1, CART, true).await.unwrap();
    pool
}

/// Gold of the seller, transports and scrolls.
async fn saved(pool: &sqlx::PgPool) -> (i64, i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT gold FROM characters WHERE id = 1), (SELECT count(*) FROM character_pets), (SELECT count(*) FROM character_items)",
    ).fetch_one(pool).await.unwrap()
}

#[test]
fn a_transport_brings_half_of_its_price() {
    assert_eq!(payout(800, 50), Some(Payment { before: 50, after: 450 }));
    assert_eq!(payout(5_401, 0), Some(Payment { before: 0, after: 2_700 }));
    assert_eq!((payout(0, 50), payout(1, 50)), (None, None));
    let full = i64::MAX as u64;
    assert_eq!(payout(800, full - 399), None);
    assert!(payout(800, full - 400).is_some());
}

#[tokio::test]
#[ignore = "requires migrated PostgreSQL, temporary tables only"]
async fn gold_scroll_and_transport_change_together_or_not_at_all() {
    let pool = stored_cart().await;
    let pay = |before, after| Payment { before, after };
    let refused = [
        (1, SOLD, pay(99, 499)),
        (2, SOLD, pay(100, 500)),
        (1, Sold { scroll: 16, ..SOLD }, pay(100, 500)),
        (1, Sold { id: CART + 1, ..SOLD }, pay(100, 500)),
    ];
    for (character, cart, payment) in refused {
        assert!(store::commit_transport(&pool, character, cart, payment).await == WriteOutcome::Uncertain);
        assert_eq!(saved(&pool).await, (100, 1, 1), "{character} {cart:?} {payment:?}");
    }
    // Goods that only the database knows about.
    let mut loaded = cart(3);
    loaded.bag.set(1, Some(goods(30, 2)));
    assert!(store::commit(&pool, &store::PetWrite::of(1, &mut loaded), &[], None, None).await == WriteOutcome::Stored);
    assert!(store::commit_transport(&pool, 1, SOLD, pay(100, 500)).await == WriteOutcome::Uncertain);
    assert_eq!(saved(&pool).await, (100, 1, 1));
    sqlx::query("DELETE FROM character_pet_items").execute(&pool).await.unwrap();

    assert!(store::commit_transport(&pool, 1, SOLD, pay(100, 500)).await == WriteOutcome::Stored);
    assert_eq!(saved(&pool).await, (500, 0, 0));
    assert!(store::commit_transport(&pool, 1, SOLD, pay(500, 900)).await == WriteOutcome::Uncertain);
    assert_eq!(saved(&pool).await, (500, 0, 0));
}

#[test]
#[ignore = "requires migrated PostgreSQL, temporary tables only"]
fn a_sold_transport_leaves_the_world_and_is_paid_once() {
    for honest in [true, false] {
        let mut game = Game::new();
        let runtime = game.runtime.clone();
        let pool = runtime.block_on(stored_cart());
        game.app.insert_resource::<DbPool>(pool.clone().into());
        let (owner, peer) = game.carter(3);
        // A wallet that the database does not know stops everything.
        let gold = if honest { 100 } else { 90 };
        *game.app.world_mut().get_mut::<GoldPouch>(owner).unwrap() = GoldPouch::new(gold);
        game.lead(owner);
        assert!(game.cart(owner).is_some());
        while peer.sent().is_some() {}
        let seller = owner;
        for _ in 0..2 {
            game.app.world_mut().run_system_once(move |mut store: Store, mut owners: Query<Owner>| {
                let mut owner = owners.get_mut(seller).unwrap();
                // The second request of one moment meets the lock, as in `requests`.
                if owner.may_change(false) {
                    sell(&mut store, seller, &mut owner, SOLD, payout(800, gold).unwrap());
                }
            }).unwrap();
        }
        assert_eq!(game.app.world().resource::<Pending>().0.len(), 1);
        for _ in 0..400 {
            if game.app.world().resource::<Pending>().0.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            game.app.update();
        }
        game.app.update();
        let messages: Vec<_> = std::iter::from_fn(|| peer.sent()).collect();
        if !honest {
            assert_eq!(runtime.block_on(saved(&pool)), (100, 1, 1));
            assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
            continue;
        }
        assert_eq!(runtime.block_on(saved(&pool)), (500, 0, 0));
        assert_eq!(game.app.world().get::<GoldPouch>(owner).unwrap().amount(), 500);
        assert_eq!(game.app.world().get::<PlayerInventory>(owner).unwrap().items().filter(|(_, item)| pet_id(item) == Some(CART)).count(), 0);
        assert!(game.cart(owner).is_none());
        let keeper = game.keeper(owner);
        assert!(keeper.get(CART).is_none() && !keeper.leads_transport() && !keeper.locked);
        let mut answers = messages.into_iter().filter_map(|packet| match packet.into_packet::<SellTransportReply>() {
            Ok(reply) => Some(reply == SellTransportReply::Success(0)),
            Err(packet) => packet.into_packet::<InventoryOperationResult>().ok().map(|reply| {
                matches!(reply, InventoryOperationResult::Success(Reply::RemovedByServer { slot: 17, .. }))
            }),
        });
        assert_eq!((answers.next(), answers.next(), answers.next()), (Some(true), Some(true), None));
        // No later write concerns the sold animal, or the account would stop saving.
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(5));
            game.app.update();
        }
        assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 0);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_every_transport_scroll_of_the_shops_has_a_price() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let prices: Vec<_> = (43087..=43101).map(|scroll| WorldData::shop_price(scroll).unwrap_or_default()).collect();
    assert_eq!(
        prices,
        [800, 1200, 2100, 3000, 3600, 4300, 5000, 5400, 1200, 2100, 3000, 3600, 4300, 5000, 5400]
    );
    assert!(WorldData::shop_price(42854).is_none(), "the test transport is in no shop");

    // The client sells only to a shop with this bit. Machun keeps the stable of Jangan.
    let keeper = WorldData::characters().iter().find(|data| data.common.id == "NPC_CH_HORSE").unwrap().common.ref_id;
    let smith = WorldData::characters().iter().find(|data| data.common.id == "NPC_CH_SMITH").unwrap().common.ref_id;
    let mut app = App::new();
    app.add_systems(Update, super::transport_sale::advertise);
    let npc = |ref_id, option_mask| {
        let npc = NPC { raw_heading: 0, menu: NpcMenu::Shop, option_mask, travel: None };
        (GameEntity { ref_id, unique_id: 1 }, npc)
    };
    let shown = [npc(keeper, 7), npc(keeper, 5), npc(smith, 7)].map(|npc| app.world_mut().spawn(npc).id());
    app.update();
    let masks = shown.map(|entity| app.world().get::<NPC>(entity).unwrap().option_mask);
    assert_eq!(masks, [7 | 1 << 11, 5, 7]);
}
