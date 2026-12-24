use super::*;
use crate::config::GameConfig;
use crate::game::consignment::catalog;
use silkroad_protocol::stall_network::*;

/// The category of the test potion in `catalog::load_for_test`.
const POTIONS: u32 = 42;

fn look(kind: u8, page: u8, category: u32, degree: u8) -> Command {
    Command::Search(StallNetworkSearch { kind, page, category, degree })
}

fn potions(test: &mut Fixture) {
    let mut reference = definition("ITEM_ETC_TEST", true).clone();
    // The only category of the test catalog.
    reference.common.type_id = TypeId(3, 3, 1, 1);
    catalog::load_for_test();
    assert_eq!(catalog::category(&reference), Some(POTIONS));
    test.app.update();
}

fn found(peer: &DetachedPeer) -> StallNetworkPage {
    match received::<StallNetworkSearchResponse>(peer).pop() {
        Some(StallNetworkSearchResponse::Success { page }) => page,
        other => panic!("{other:?}"),
    }
}

fn refused(peer: &DetachedPeer) -> Option<u16> {
    code_of(peer, |reply| match reply {
        StallNetworkSearchResponse::Failure { code } => Some(*code),
        _ => None,
    })
}

fn not_sold(peer: &DetachedPeer) -> Option<u16> {
    code_of(peer, |reply| match reply {
        StallNetworkBuyResponse::Failure { code } => Some(*code),
        _ => None,
    })
}

fn request(row: &StallNetworkRow) -> StallNetworkBuy {
    StallNetworkBuy {
        owner: row.owner,
        slot: row.slot,
        price: row.price,
        amount: row.amount,
        level: row.level,
        offer: row.offer,
    }
}

/// An open stall and a buyer far away who has found its only good.
fn searched() -> (Fixture, [(Entity, DetachedPeer); 2], StallNetworkRow) {
    let mut test = Fixture::new();
    potions(&mut test);
    let seller = test.join(1, &[(17, 18)], 10);
    test.open(seller.0);
    let buyer = test.join(2, &[], 100);
    test.app.world_mut().entity_mut(buyer.0).insert(town(1500.));
    test.send(buyer.0, look(1, 0, POTIONS, 0));
    let mut page = found(&buyer.1);
    assert_eq!((page.pages, page.rows.len()), (1, 1));
    let row = page.rows.remove(0);
    opcodes(&seller.1);
    test.wait();
    (test, [seller, buyer], row)
}

#[test]
fn a_search_lists_open_stalls_only() {
    let (mut test, [(owner, _), (buyer, peer)], row) = searched();
    assert_eq!((row.owner, row.seller.as_str(), row.slot, row.amount, row.price), (1, "P1", 0, 5, 70));
    let again = |test: &mut Fixture, category, degree| {
        test.app.world_mut().resource_mut::<Stalls>().searches.clear();
        test.send(buyer, look(2, 0, category, degree));
        let page = found(&peer);
        (page.pages, page.rows.len())
    };
    assert_eq!(again(&mut test, POTIONS + 1, 0), (0, 0));
    assert_eq!(again(&mut test, POTIONS, 1), (0, 0));
    test.send(owner, Command::Update(StallUpdate::Open { open: 0 }));
    assert_eq!(again(&mut test, POTIONS, 0), (0, 0));
}

#[test]
fn searches_are_limited_and_need_a_town() {
    let (mut test, [_, (buyer, peer)], _) = searched();
    test.send(buyer, look(2, 0, POTIONS, 0));
    assert_eq!(refused(&peer), Some(error::BUSY));
    test.send(buyer, look(3, 0, POTIONS, 0));
    assert_eq!(found(&peer).rows.len(), 1);
    // After a refusal the client turns no page until the next search, so a
    // quick second request waits instead.
    test.send(buyer, look(3, 9, POTIONS, 0));
    assert!(opcodes(&peer).is_empty());
    test.wait();
    test.app.update();
    let page = found(&peer);
    assert_eq!((page.pages, page.rows.len()), (1, 0), "a page behind the last one is empty");

    let outside = Position::new(
        LocalPosition(Region::from(24000), cgmath::Vector3::new(1., 0., 1.)).to_global(),
        Heading(0.),
    );
    test.app.world_mut().entity_mut(buyer).insert(outside);
    test.send(buyer, look(1, 0, POTIONS, 0));
    assert_eq!(refused(&peer), Some(NOT_IN_TOWN));
}

#[test]
fn an_old_or_forged_row_never_buys_anything() {
    let (mut test, [(owner, _), (buyer, peer)], row) = searched();
    let real = request(&row);
    for (forged, code) in [
        (StallNetworkBuy { price: 1, ..real }, error::NOTHING_TO_SELL),
        (StallNetworkBuy { amount: 18, ..real }, error::NOTHING_TO_SELL),
        (StallNetworkBuy { offer: real.offer + 1, ..real }, error::NOTHING_TO_SELL),
        (StallNetworkBuy { slot: 200, ..real }, error::NOTHING_TO_SELL),
        (StallNetworkBuy { owner: 2, ..real }, error::MARKET_CLOSED),
    ] {
        test.send(buyer, Command::BuyRemote(forged));
        assert_eq!(not_sold(&peer), Some(code), "{forged:?}");
    }
    // The owner cannot buy from their own stall.
    test.send(owner, Command::BuyRemote(real));
    assert!(!test.busy(buyer));

    // Changing the good to the same price still makes the old row worthless.
    test.send(owner, Command::Update(StallUpdate::Open { open: 0 }));
    test.send(buyer, Command::BuyRemote(real));
    assert_eq!(not_sold(&peer), Some(error::INVALID_HOST_STATE));
    test.send(owner, Command::Update(StallUpdate::Change { slot: 0, amount: 5, price: 70 }));
    test.send(owner, Command::Update(StallUpdate::Open { open: 1 }));
    test.wait();
    test.send(buyer, Command::BuyRemote(real));
    assert_eq!(not_sold(&peer), Some(error::NOTHING_TO_SELL));

    test.send(owner, Command::Close);
    test.send(buyer, Command::BuyRemote(real));
    assert_eq!(not_sold(&peer), Some(error::MARKET_CLOSED));
    assert!(test.app.world().resource::<world::Pending>().is_empty());
    assert_eq!((test.gold(owner), test.gold(buyer)), (10, 100));
}

#[test]
fn a_sale_at_the_stall_blocks_the_network_and_the_other_way_round() {
    for remote_first in [false, true] {
        let (mut test, [(owner, _), (far, far_peer)], row) = searched();
        let (near, near_peer) = test.join(3, &[], 100);
        test.send(near, Command::Enter(StallEnter { owner: 1 }));
        opcodes(&near_peer);
        let requests = [(near, Command::Buy(StallBuy { slot: 0 })), (far, Command::BuyRemote(request(&row)))];
        let [first, second] = if remote_first { [1, 0] } else { [0, 1] };
        for index in [first, second] {
            let (player, command) = requests[index].clone();
            test.app.world_mut().write_message(PlayerInputEvent::new(player, command));
        }
        test.app.update();
        let losers_code = if remote_first { buy_error(&near_peer) } else { not_sold(&far_peer) };
        assert_eq!(losers_code, Some(error::BUSY));
        assert!(test.busy(owner) && test.busy(requests[first].0) && !test.busy(requests[second].0));
        // No database answers here, so the winner gets a failure as well and
        // everything stays as it was.
        test.settle();
        let code = if remote_first { not_sold(&far_peer) } else { buy_error(&near_peer) };
        assert_eq!(code, Some(error::BUSY));
        assert_eq!((test.gold(owner), test.gold(near), test.gold(far)), (10, 100, 100));
        assert!(!test.busy(near) && !test.busy(far));
    }
}

#[test]
fn a_stored_purchase_reaches_both_sides() {
    let (mut test, [(owner, owner_peer), (buyer, peer)], row) = searched();
    world::stage_sale(test.app.world_mut(), owner, buyer, true, false);
    test.settle();
    assert_eq!(opcodes(&peer), [StallNetworkBuyResponse::ID]);
    assert!(matches!(&received::<StallEvent>(&owner_peer)[..],
        [StallEvent::Sold { slot: 0, buyer, goods }] if buyer == "P2" && goods.0.is_empty()));
    assert_eq!((test.gold(owner), test.gold(buyer)), (80, 30));
    assert_eq!((test.amount(owner, 17), test.amount(buyer, 17)), (Some(13), Some(5)));
    test.send(buyer, Command::BuyRemote(request(&row)));
    assert_eq!(not_sold(&peer), Some(error::NOTHING_TO_SELL), "never sold twice");
}

#[test]
fn the_switch_silences_the_network_only() {
    let (mut test, [_, (buyer, peer)], row) = searched();
    test.app.world_mut().resource_mut::<GameConfig>().systems.stall_network = false;
    test.app.world_mut().resource_mut::<Stalls>().searches.clear();
    for command in [look(1, 0, POTIONS, 0), Command::EndSearch, Command::BuyRemote(request(&row))] {
        test.send(buyer, command);
    }
    assert!(opcodes(&peer).is_empty() && !test.busy(buyer));
}

/// B461 clears the selected row, and B463 needs it to find the item.
#[test]
fn a_page_waits_until_the_purchase_is_answered() {
    let (mut test, [_, (buyer, peer)], row) = searched();
    for command in [Command::BuyRemote(request(&row)), look(3, 0, POTIONS, 0)] {
        test.app.world_mut().write_message(PlayerInputEvent::new(buyer, command));
    }
    test.app.update();
    assert!(test.busy(buyer));
    assert!(opcodes(&peer).is_empty(), "no page before the purchase is over");
    test.settle();
    assert_eq!(opcodes(&peer), [StallNetworkBuyResponse::ID, StallNetworkSearchResponse::ID]);
}

/// The client may have sent the purchase before the new page reached it.
#[test]
fn a_purchase_that_crosses_a_new_page_is_refused() {
    let (mut test, [_, (buyer, peer)], row) = searched();
    test.send(buyer, look(3, 0, POTIONS, 0));
    opcodes(&peer);
    test.send(buyer, Command::BuyRemote(request(&row)));
    assert_eq!(not_sold(&peer), Some(error::BUSY));
    assert!(!test.busy(buyer));
    test.wait();
    test.send(buyer, Command::BuyRemote(request(&row)));
    assert!(test.busy(buyer));
}

#[test]
fn a_closed_window_gets_no_late_page() {
    let (mut test, [_, (buyer, peer)], row) = searched();
    for command in [Command::BuyRemote(request(&row)), look(3, 0, POTIONS, 0), Command::EndSearch] {
        test.app.world_mut().write_message(PlayerInputEvent::new(buyer, command));
    }
    test.app.update();
    test.settle();
    assert_eq!(opcodes(&peer), [StallNetworkCloseResponse::ID, StallNetworkBuyResponse::ID]);
}
