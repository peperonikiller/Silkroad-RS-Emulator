use super::cargo::{plan, Deal};
use super::commands::{plan_operation, Change, Effect, Pending, Ticket};
use super::pet::{Kind, Pet};
use super::store::Payment;
use super::tests::*;
use super::world::Companions;
use super::*;
use crate::comp::gold::GoldPouch;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::event::ClientDisconnectedEvent;
use crate::game::jobs::Career;
use crate::persistence::{ProgressionWrites, VitalWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::ShopOffer;
use silkroad_data::characterdata::RefCharacterData;
use silkroad_game_base::{ItemTypeData, SpawningState};
use silkroad_protocol::inventory::{
    InventoryOperationError as Error, InventoryOperationRequest as Operation, InventoryOperationResponseData as Reply,
};

pub(super) const CART: u64 = 88;

pub(super) fn goods(ref_id: u32, amount: u16) -> Item {
    let mut item = item(ref_id, TypeId(3, 3, 8, 1), amount);
    let mut reference = item.reference.clone();
    reference.max_stack_size = 40;
    reference.npc_sell_price = Some(5000);
    item.reference = Box::leak(Box::new(reference));
    item
}

pub(super) fn cart(slots: u16) -> Pet {
    let model = RefCharacterData {
        common: common(901, TypeId(1, 2, 3, 2)),
        pickup_range: std::num::NonZeroU16::new(slots),
        ..model().clone()
    };
    Pet::new(CART, 15, Kind::Transport, Box::leak(Box::new(model)), i64::MAX)
}

pub(super) fn cart_scroll() -> Item {
    Item { variance: Some(CART), ..item(15, TypeId(3, 2, 1, 4), 1) }
}

pub(super) fn outfit(kind: u8) -> Item {
    let mut outfit = item(16, TypeId(3, 1, 7, kind), 1);
    outfit.type_data = ItemTypeData::Equipment { upgrade_level: 0, durability: None };
    outfit
}

/// One merchant with two kinds of goods for 10000 and one potion.
fn shop() -> impl Fn(u8, u8) -> Option<(&'static ShopOffer, &'static RefItemData)> {
    let offer = |item: Item, gold| {
        let offer = ShopOffer { item_id: item.reference.common.ref_id, gold, tokens: vec![], units: 1, upgrade: 0, guild_points: 0, honor_points: 0 };
        (&*Box::leak(Box::new(offer)), item.reference)
    };
    let list = [offer(goods(30, 1), 10_000), offer(goods(31, 1), 10_000), offer(item(12, TypeId(3, 3, 1, 1), 1), 5)];
    move |tab, slot| (tab == 0).then(|| list.get(usize::from(slot)).copied()).flatten()
}

fn buy(slot: u8, amount: u16) -> Operation {
    Operation::BuyCargo { pet: 1, tab: 0, slot, amount, npc_unique_id: 9 }
}

fn sell(slot: u8, amount: u16) -> Operation {
    Operation::SellCargo { pet: 1, slot, amount, npc_unique_id: 9 }
}

pub(super) fn stacks(pet: &Pet) -> Vec<(u8, u32, u16)> {
    pet.bag.items().map(|(slot, item)| (slot, item.reference.common.ref_id, item.stack_size())).collect()
}

#[test]
fn goods_fill_a_stack_and_cost_what_the_shop_says() {
    let shop = shop();
    let Deal { pet, gold, reply } = plan(1, cart(2), 1_000_000, buy(0, 25), 0, &shop).ok().unwrap();
    assert_eq!((gold, stacks(&pet)), (750_000, vec![(0, 30, 25)]));
    assert!(matches!(reply, Reply::BuyCargo { amount: 25, ref destinations, .. } if destinations[..] == [0]));
    assert_eq!(pet.bag.get(0).unwrap().variance, Some(1));
    let other = plan(2, pet.clone(), gold, buy(0, 1), 0, &shop).ok().unwrap();
    assert_eq!(stacks(&other.pet), [(0, 30, 25), (1, 30, 1)]);
    // The answer names the final count. The price is only for the new ones.
    let Deal { pet, gold, reply } = plan(1, pet, gold, buy(0, 15), 0, &shop).ok().unwrap();
    assert_eq!((gold, stacks(&pet)), (600_000, vec![(0, 30, 40)]));
    assert!(matches!(reply, Reply::BuyCargo { amount: 40, ref destinations, .. } if destinations[..] == [0]));
    let Deal { pet, gold, .. } = plan(1, pet, gold, buy(1, 1), 0, &shop).ok().unwrap();
    assert_eq!(stacks(&pet), [(0, 30, 40), (1, 31, 1)]);
    assert!(matches!(plan(1, pet.clone(), gold, buy(0, 1), 0, &shop), Err(Error::CompanionBagFull)));

    let Deal { pet, gold, reply } = plan(1, pet, 0, sell(0, 10), 0, &shop).ok().map(|deal| { assert!(gold > 0); deal }).unwrap();
    assert_eq!((gold, stacks(&pet)), (50_000, vec![(0, 30, 30), (1, 31, 1)]));
    assert!(matches!(reply, Reply::SellCargo { slot: 0, amount: 10, npc_unique_id: 9, .. }));
    let Deal { pet, .. } = plan(1, pet, 0, sell(0, 30), 0, &shop).ok().unwrap();
    assert_eq!(stacks(&pet), [(1, 31, 1)]);
}

#[test]
fn donwhang_settles_only_delivered_jangan_units_at_the_displayed_price() {
    let mut loaded = cart(2);
    loaded.bag.set(0, Some(goods(43102, 30)));
    let shop = shop();
    let sell_here = |pet, gold, n| plan(1, pet, gold, sell(0, n), 42909, &shop);
    let first = sell_here(loaded.clone(), 600_000, 10).ok().unwrap();
    assert_eq!(first.gold, 788_000);
    assert_eq!(stacks(&first.pet), [(0, 43102, 20)]);
    let last = sell_here(first.pet, first.gold, 20).ok().unwrap();
    assert_eq!(last.gold, 1_164_000);
    assert!(stacks(&last.pet).is_empty());
    assert!(sell_here(last.pet, last.gold, 20).is_err());
    assert!(sell_here(loaded.clone(), i64::MAX as u64 - 18_799, 1).is_err());
    assert!(sell_here(loaded.clone(), 0, 31).is_err());
    let fence = super::cargo::sell(loaded.clone(), 0, sell(0, 30), 42914).ok().unwrap();
    assert_eq!(fence.gold, 150_000);
    assert_eq!(stacks(&loaded), [(0, 43102, 30)]);
}

#[test]
fn bad_trades_change_nothing() {
    let shop = shop();
    let mut loaded = cart(3);
    loaded.bag.set(1, Some(goods(30, 5)));
    for (gold, operation) in [
        (9_999, buy(0, 1)),
        (u64::MAX, buy(0, 0)),
        (u64::MAX, buy(0, 41)),
        (u64::MAX, buy(2, 1)),
        (u64::MAX, buy(9, 1)),
        (0, sell(1, 0)),
        (0, sell(1, 6)),
        (0, sell(0, 1)),
        (0, sell(200, 1)),
        (i64::MAX as u64, sell(1, 1)),
    ] {
        assert!(plan(1, loaded.clone(), gold, operation, 0, &shop).is_err(), "{operation:?}");
    }
    assert!(matches!(plan(1, loaded.clone(), 0, sell(1, 1), 0, |_, _| None), Err(Error::NoTradeGoodsDealer)));
    let pickup = Pet::new(1, 14, Kind::Pickup, model(), i64::MAX);
    assert!(matches!(plan(1, pickup, u64::MAX, buy(0, 1), 0, &shop), Err(Error::NoTransport)));
}

#[test]
fn goods_never_leave_a_transport_by_hand() {
    let bag = main_bag(&[(17, goods(30, 5)), (18, item(12, TypeId(3, 3, 1, 1), 1))]);
    let mut loaded = cart(3);
    loaded.bag.set(0, Some(goods(30, 5)));
    let try_on = |pet: &Pet, operation| plan_operation(&bag, place(0.0), pet.clone(), operation);
    let withdraw = Operation::WithdrawPetItem { pet: 1, pet_slot: 0, inventory_slot: 20 };
    let deposit = |inventory_slot| Operation::DepositPetItem { pet: 1, inventory_slot, pet_slot: 1 };
    for operation in [withdraw, deposit(17), deposit(18), Operation::DropPetItem { pet: 1, slot: 0 }] {
        assert!(try_on(&loaded, operation).is_err(), "{operation:?}");
    }
    let split = Operation::MovePetItem { pet: 1, source: 0, target: 2, amount: 2 };
    let (_, pet, _) = try_on(&loaded, split).ok().unwrap();
    assert_eq!(stacks(&pet), [(0, 30, 3), (2, 30, 2)]);
    // A pickup pet does not carry goods either.
    let pickup = Pet::new(1, 14, Kind::Pickup, model(), i64::MAX);
    assert!(try_on(&pickup, deposit(17)).is_err());
    assert!(crate::game::inventory::check_public_drop(&goods(30, 1)).is_err());
}

impl Game {
    pub(super) fn lead(&mut self, player: Entity) {
        let type_id = TypeId(3, 2, 1, 4).to_packed_le_bytes();
        self.send(player, ItemUseRequest { slot: 17, type_id, extra: vec![] });
    }

    pub(super) fn cart(&self, player: Entity) -> Option<u32> {
        self.app.world().resource::<Companions>().shown_pet(player, CART)
    }

    pub(super) fn carter(&mut self, outfit_kind: u8) -> (Entity, skrillax_server::DetachedPeer) {
        let (owner, peer) = self.join(1, &[(8, outfit(outfit_kind)), (17, cart_scroll())]);
        self.app.world_mut().entity_mut(owner).insert((PetKeeper::new([cart(3)]), Career::default()));
        (owner, peer)
    }
}

#[test]
fn transport_sale_requires_one_matching_scroll_and_an_empty_unmounted_cart() {
    use super::transport_sale::check_cart;
    let mut keeper = PetKeeper::new([cart(3)]);
    let bag = main_bag(&[(17, cart_scroll())]);
    let sold = super::transport_sale::Sold { id: CART, scroll: 15, slot: 17 };
    assert_eq!(check_cart(&keeper, CART, false, &bag), Ok(sold));
    assert_eq!(check_cart(&keeper, CART, true, &bag), Err(0x4409));
    assert_eq!(check_cart(&keeper, CART + 1, false, &bag), Err(0x4407));
    assert_eq!(check_cart(&keeper, CART, false, &main_bag(&[])), Err(0x4407));
    let duplicate = main_bag(&[(17, cart_scroll()), (18, cart_scroll())]);
    assert_eq!(check_cart(&keeper, CART, false, &duplicate), Err(0x4407));
    keeper.target_trade = true;
    assert_eq!(check_cart(&keeper, CART, false, &bag), Err(0x440b));
    keeper.target_trade = false;
    keeper.get_mut(CART).unwrap().bag.set(0, Some(goods(30, 1)));
    assert_eq!(check_cart(&keeper, CART, false, &bag), Err(0x440b));
}

#[test]
fn sale_retries_with_no_open_shop_leave_the_transport_scroll_and_wallet_alone() {
    let mut game = Game::new();
    game.app.add_message::<PlayerInputEvent<SellTransport>>()
        .add_systems(Update, super::transport_sale::requests);
    let (owner, peer) = game.carter(3);
    let gold = game.app.world().get::<GoldPouch>(owner).unwrap().amount();
    game.lead(owner);
    let uid = game.cart(owner).unwrap();
    game.finish_summon_save(owner, Kind::Transport);
    sent(&peer);
    for (mode, reason) in [(0, 0x440a), (3, 0x4407), (3, 0x4407)] {
        game.send(owner, SellTransport { npc: 99, mode });
        let replies: Vec<_> = std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| packet.into_packet::<SellTransportReply>().ok()).collect();
        assert!(matches!(replies[..], [SellTransportReply::Refused(code)] if code == reason));
        assert_eq!(game.cart(owner), Some(uid));
        assert_eq!(game.app.world().get::<GoldPouch>(owner).unwrap().amount(), gold);
        let bag = game.app.world().get::<crate::comp::inventory::PlayerInventory>(owner).unwrap();
        assert!(super::transport_sale::check_cart(game.keeper(owner), CART, false, bag).is_ok());
        assert!(game.app.world().resource::<Pending>().0.is_empty());
    }
}

#[test]
fn only_a_hunter_or_thief_leads_a_transport_and_only_one() {
    let mut game = Game::new();
    // Without `jobs` nobody has a career, and an outfit of a trader has no side.
    let (owner, peer) = game.carter(1);
    game.lead(owner);
    assert!(game.cart(owner).is_none() && matches!(sent(&peer)[..], [Sent::Used(false)]));
    let mut bag = main_bag(&[(8, outfit(3)), (17, cart_scroll())]);
    std::mem::swap(&mut *game.app.world_mut().get_mut::<crate::comp::inventory::PlayerInventory>(owner).unwrap(), &mut bag);
    let career = game.app.world_mut().entity_mut(owner).take::<Career>().unwrap();
    game.lead(owner);
    assert!(game.cart(owner).is_none() && matches!(sent(&peer)[..], [Sent::Used(false)]));
    game.app.world_mut().entity_mut(owner).insert(career);

    assert!(!game.keeper(owner).has_cargo());
    game.last_blow(owner);
    game.lead(owner);
    assert!(game.cart(owner).is_none() && matches!(sent(&peer)[..], [Sent::Used(false)]), "right after a fight");
    game.wait(20_000);
    game.lead(owner);
    let uid = game.cart(owner).unwrap();
    assert!(game.keeper(owner).leads_transport() && game.keeper(owner).has_cargo());
    let messages = sent(&peer);
    assert!(messages.iter().any(|m| matches!(m, Sent::Window(info)
        if info.vehicle == uid && info.pet.is_none() && info.source.is_none() && info.inventory_slots == 3)));
    game.lead(owner);
    assert!(sent(&peer).iter().all(|m| matches!(m, Sent::Used(false))));

    // Taking the outfit away by any means sends the transport away.
    let slot = bag_slot(game.app.world().get::<crate::comp::inventory::PlayerInventory>(owner).unwrap(), 8);
    game.app.world_mut().get_mut::<crate::comp::inventory::PlayerInventory>(owner).unwrap().remove_from_slot(slot);
    game.app.update();
    assert!(game.cart(owner).is_none() && !game.keeper(owner).leads_transport());
}

#[test]
fn no_transport_is_called_inside_a_fortress() {
    crate::game::fortress::catalog::set_regions_for_test();
    let mut game = Game::new();
    let (owner, peer) = game.carter(3);
    let outside = *game.app.world().get::<Position>(owner).unwrap();
    let place = silkroad_game_base::LocalPosition(17487.into(), cgmath::Vector3::new(500., 0., 500.));
    let inside = Position::new(place.to_global(), outside.rotation());
    game.app.world_mut().entity_mut(owner).insert(inside);
    game.lead(owner);
    assert!(game.cart(owner).is_none() && matches!(sent(&peer)[..], [Sent::Used(false)]));
    game.app.world_mut().entity_mut(owner).insert(outside);
    game.lead(owner);
    assert!(game.cart(owner).is_some());
}

/// The war can send somebody away without asking.
#[test]
fn a_loaded_transport_follows_wherever_its_owner_is_sent() {
    let mut game = Game::new();
    let (owner, _peer) = game.carter(3);
    game.lead(owner);
    let first = game.cart(owner).unwrap();
    let load = |keeper: &mut PetKeeper| keeper.get_mut(CART).unwrap().bag.set(0, Some(goods(30, 5)));
    load(&mut game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap());
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Loading;
    game.app.update();
    let far = place(90_000.);
    game.app.world_mut().entity_mut(owner).insert(far);
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Finished;
    game.app.update();
    game.app.update();
    let again = game.cart(owner).unwrap();
    assert_ne!(first, again);
    let there = game.app.world().resource::<Companions>().position(owner, again).unwrap();
    assert!(there.distance_to(&far) < 100. * 100.);
    assert_eq!(stacks(game.keeper(owner).get(CART).unwrap()), [(0, 30, 5)]);
}

#[test]
fn stored_cargo_blocks_teleports_even_without_the_transport() {
    let mut loaded = cart(3);
    loaded.bag.set(0, Some(goods(30, 5)));
    let keeper = PetKeeper::new([loaded]);
    assert!(keeper.has_cargo() && !keeper.leads_transport());
    assert!(!PetKeeper::new([cart(3)]).has_cargo());
    let mut keeper = keeper;
    keeper.working = false;
    assert!(!keeper.has_cargo(), "nobody is held by goods that no job can sell");
}

/// Bag, wallet and answer follow the commit, and an unknown one keeps the hold.
#[test]
fn a_trade_is_applied_after_its_commit() {
    for outcome in [WriteOutcome::Stored, WriteOutcome::Rejected, WriteOutcome::Uncertain] {
        let mut game = Game::new();
        let (owner, peer) = game.carter(3);
        *game.app.world_mut().get_mut::<GoldPouch>(owner).unwrap() = GoldPouch::new(50_000);
        game.lead(owner);
        assert!(game.cart(owner).is_some());
        sent(&peer);
        game.finish_summon_save(owner, Kind::Transport);
        let Deal { pet, gold, reply } = plan(1, cart(3), 50_000, buy(0, 2), 0, shop()).ok().unwrap();
        let (answer, wait) = tokio::sync::oneshot::channel::<()>();
        let work = async move {
            let _ = wait.await;
            outcome
        };
        let world = game.app.world_mut();
        world.resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
            world.resource_scope(|world, mut vitals: Mut<VitalWrites>| {
                let write = writes.enqueue_wallet(&mut vitals, world.resource::<TaskCreator>(), 1, 1, work).unwrap();
                let effect = Effect::Trade { payment: Payment { before: 50_000, after: gold }, gain: None, escorts: vec![], reply };
                let result = Ticket::Wallet(write);
                let change =
                    Change { player: owner, character: 1, result, outcome: None, bag: vec![].into(), pet, effect };
                world.resource_mut::<Pending>().0.push(change);
            });
        });
        world.get_mut::<PetKeeper>(owner).unwrap().locked = true;
        game.app.update();
        assert_eq!(game.app.world().get::<GoldPouch>(owner).unwrap().amount(), 50_000);
        assert!(game.app.world().resource::<VitalWrites>().held(1));
        answer.send(()).unwrap();
        for _ in 0..400 {
            if game.app.world().resource::<Pending>().0.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
            game.app.update();
        }
        let stored = outcome == WriteOutcome::Stored;
        assert_eq!(game.app.world().get::<GoldPouch>(owner).unwrap().amount(), if stored { 30_000 } else { 50_000 });
        assert_eq!(stacks(game.keeper(owner).get(CART).unwrap()).len(), usize::from(stored));
        let lost = outcome == WriteOutcome::Uncertain;
        assert_eq!(game.app.world().resource::<VitalWrites>().held(1), lost);
        assert_eq!(game.keeper(owner).locked, lost);
        assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), usize::from(lost));
        let answers = sent(&peer);
        match outcome {
            WriteOutcome::Stored => assert!(matches!(answers[..], [Sent::Bag(Ok(Reply::BuyCargo { amount: 2, .. }))])),
            WriteOutcome::Rejected => assert!(matches!(answers[..], [Sent::Bag(Err(Error::Busy))])),
            WriteOutcome::Uncertain => assert!(answers.is_empty()),
        }
    }
}

/// Every transport scroll in the shops leads to a model with a bag, and every
/// kind of goods has a price.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn transports_and_goods_of_the_client_data_can_be_traded() {
    use crate::world::WorldData;
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let item = |id| WorldData::items().find_id(id).unwrap();
    let (mut scrolls, mut merchants) = (0, 0);
    let (mut sales, mut profitable) = (0, 0);
    for npc in 42_904..=42_913 {
        for (tab, slot) in (0..8).flat_map(|tab| (0..60).map(move |slot| (tab, slot))) {
            let Some(offer) = WorldData::get_npc_shop_item(npc, tab, slot) else { continue };
            let reference = item(offer.item_id);
            let request = Operation::BuyItem { tab, slot, amount: 1, npc_unique_id: 9 };
            if is_companion_scroll(reference) {
                scrolls += 1;
                assert_eq!(Kind::of_scroll(reference), Some(Kind::Transport));
                assert!(may_buy(true, npc, &request).is_ok() && may_buy(false, npc, &request).is_err());
                let model = WorldData::characters().find_code(reference.linked_skill.as_deref().unwrap()).unwrap();
                assert_eq!(Kind::of_model(model), Some(Kind::Transport));
                assert!(Pet::new(1, 1, Kind::Transport, model, i64::MAX).bag.size() >= 28);
            } else if is_trade_goods(reference) {
                assert!(may_buy(true, npc, &request).is_err() && may_buy(false, npc, &request).is_err());
                let shop = |tab, slot| WorldData::get_npc_shop_item(npc, tab, slot).map(|offer| (offer, item(offer.item_id)));
                let request = Operation::BuyCargo { pet: 1, tab, slot, amount: 40, npc_unique_id: 9 };
                let deal = plan(1, cart(3), 1_000_000, request, npc, shop).ok().unwrap();
                assert_eq!(deal.gold, 600_000);
                for destination in 42907..=42913 {
                    let buyer = |tab, slot| WorldData::get_npc_shop_item(destination, tab, slot)
                        .map(|offer| (offer, item(offer.item_id)));
                    let quotes = specialty_quotes(destination).unwrap().quotes;
                    let unit = quotes.iter().find(|q| q.item_id == offer.item_id).unwrap().unit_gold;
                    let sale = plan(1, deal.pet.clone(), deal.gold, sell(0, 40), destination, buyer).ok().unwrap();
                    assert_eq!(sale.gold, deal.gold + 40 * u64::from(unit));
                    assert!(stacks(&sale.pet).is_empty());
                    sales += usize::from(destination != npc);
                    if super::cargo::sold_here(destination, offer.item_id) {
                        assert_eq!(sale.gold, 800_000);
                    } else {
                        assert!(sale.gold > 1_000_000);
                        profitable += 1;
                    }
                }
                merchants += 1;
            }
        }
    }
    println!("{scrolls} transport scrolls, {merchants} goods");
    assert_eq!((scrolls, merchants, sales, profitable), (45, 28, 168, 160));
}

#[test]
fn a_transport_leaves_through_its_own_request_only() {
    let mut game = Game::new();
    let (owner, peer) = game.carter(3);
    game.lead(owner);
    let uid = game.cart(owner).unwrap();
    let answers = |peer: &skrillax_server::DetachedPeer| -> Vec<bool> {
        std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| packet.into_packet::<PetReleaseResponse>().ok())
            .map(|answer| matches!(answer, PetReleaseResponse::Success))
            .collect()
    };
    game.send(owner, DismissPet { unique_id: uid });
    game.send(owner, PetReleaseRequest { pet: uid + 1 });
    assert_eq!((answers(&peer), game.cart(owner)), (vec![false], Some(uid)));
    game.send(owner, PetReleaseRequest { pet: uid });
    assert_eq!((answers(&peer), game.cart(owner)), (vec![true], None));
}

#[test]
fn a_transport_stays_for_twenty_seconds_after_a_fight() {
    let mut game = Game::new();
    let (owner, peer) = game.carter(3);
    game.lead(owner);
    let uid = game.cart(owner).unwrap();
    while peer.sent().is_some() {}
    game.last_blow(owner);
    game.wait(19_998);
    game.send(owner, PetReleaseRequest { pet: uid });
    let codes: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet().ok()).collect();
    assert!(matches!(codes[..], [PetReleaseResponse::Failure { reason: 0x440d }]), "{codes:?}");
    assert_eq!(game.cart(owner), Some(uid));
    game.wait(2);
    game.send(owner, PetReleaseRequest { pet: uid });
    assert_eq!(game.cart(owner), None);
}
