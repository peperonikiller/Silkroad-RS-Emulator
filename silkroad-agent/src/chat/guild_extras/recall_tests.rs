use super::super::super::fixture::received;
use super::super::sheet::Sheet;
use super::super::tests::{app, ask, master};
use super::*;
use silkroad_data::common::{RefCommon, RefOrigin};
use silkroad_data::itemdata::{RefBiologicalType, RefItemData, RefItemRarity};
use silkroad_game_base::{Heading, ItemTypeData, LocalPosition};
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

const SLOT: u8 = 20;

fn scroll(amount: u16) -> Item {
    let reference = Box::leak(Box::new(RefItemData {
        common: RefCommon {
            service: true,
            ref_id: 9267,
            id: "ITEM_ETC_GUILD_RECALL".into(),
            type_id: SCROLL,
            country: RefOrigin::General,
            despawn_time: Duration::ZERO,
        },
        price: 0,
        npc_sell_price: None,
        repair_cost: 0,
        broken_repair_cost: 0,
        rarity: RefItemRarity::General,
        can_drop: true,
        public_drop: false,
        can_trade: true,
        can_store: true,
        storage_unit_price: 0,
        standard_exchange_flags: false,
        max_stack_size: 50,
        durability_range: [0; 2],
        range: None,
        required_level: None,
        equip_requirements: Default::default(),
        biological_type: RefBiologicalType::Both,
        params: [3_600_000, 30_000, 5, 0],
        linked_skill: None,
        extra_params: [0; 4],
        stone_option: None,
        socket_skills: None,
        processing: None,
        combat: Default::default(),
    }));
    Item {
        magic: [0; 11],
        advanced: 0,
        sockets: [-1; 3],
        reference,
        variance: None,
        type_data: ItemTypeData::Consumable { amount },
    }
}

/// `region` 25255 is a town and 25100 is not.
fn stand(region: u16) -> Position {
    let local = LocalPosition(region.into(), cgmath::Vector3::new(900.0, 0.0, 900.0));
    Position::new(local.to_global(), Heading(0.0))
}

fn member(app: &mut App, id: u32, level: u8) -> (Entity, DetachedPeer) {
    let (entity, peer) = master(app, id, 9, 0.0);
    app.world_mut().entity_mut(entity).insert((
        stand(25255),
        ActiveStatusEffects::default(),
        GoalTracker::default(),
        AgentStateQueue::default(),
    ));
    let sheet = Sheet { guild: 9, level, ..default() };
    app.world_mut().resource_mut::<Queue>().remember_sheet(entity, sheet);
    let mut bag = app.world_mut().get_mut::<PlayerInventory>(entity).unwrap();
    let slot = bag.slot_from_raw(SLOT).unwrap();
    bag.set_item(slot, scroll(2)).unwrap();
    (entity, peer)
}

/// With the flags that the client leaves in the low four bits.
fn request() -> ItemUseRequest {
    let mut type_id = SCROLL.to_packed_le_bytes();
    type_id[0] |= 0x0c;
    ItemUseRequest { slot: SLOT, type_id, extra: vec![] }
}

fn left(app: &App, player: Entity) -> u16 {
    let bag = app.world().get::<PlayerInventory>(player).unwrap();
    scroll_at(bag, SLOT).map_or(0, |(_, item)| item.stack_size())
}

fn error(peer: &DetachedPeer) -> u16 {
    match &received::<ItemUseResponse>(peer)[..] {
        [ItemUseResponse::Failure { error_code }] => *error_code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_member_who_agrees_starts_the_way_to_the_master() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, one_peer) = member(&mut app, 1, 5);
    let (two, two_peer) = member(&mut app, 2, 5);
    let (three, three_peer) = member(&mut app, 3, 5);
    app.world_mut().entity_mut(two).insert(stand(25100));
    ask(&mut app, one, request());
    assert!(matches!(
        received::<ItemUseResponse>(&one_peer)[..],
        [ItemUseResponse::Success { slot: SLOT, remaining_amount: 1, type_id }] if type_id == request().type_id
    ));
    let offer = RecallOffer { job: 1, sender: 1, seconds: 30 };
    assert_eq!((received(&two_peer), received(&three_peer)), (vec![offer], vec![offer]));

    // A wrong number and the master's own answer do nothing.
    let answer = |sender, accept| RecallAnswer { job: 1, sender, accept };
    ask(&mut app, two, answer(2, 1));
    ask(&mut app, one, answer(1, 1));
    assert!(one_peer.sent().is_none() && two_peer.sent().is_none());
    ask(&mut app, three, answer(1, 0));
    ask(&mut app, three, answer(1, 1));
    assert!(three_peer.sent().is_none(), "one answer each");
    ask(&mut app, two, answer(1, 1));
    assert!(matches!(received::<RecallReply>(&two_peer)[..], [RecallReply { result: GuildAck::Success }]));
    let pending = app.world().get::<PendingReturnScroll>(two).unwrap();
    assert_eq!(pending.destination.position().region().id(), 25255);
    assert_eq!(pending.expires_at, Duration::from_secs(30));
    ask(&mut app, two, answer(1, 1));
    assert!(two_peer.sent().is_none());

    // The next use has to wait an hour.
    ask(&mut app, one, request());
    assert_eq!((error(&one_peer), left(&app, one)), (INVALID_ITEM, 1));
}

#[test]
fn the_scroll_stays_when_it_cannot_be_used() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, peer) = member(&mut app, 1, 4);
    let refused = |app: &mut App, code| {
        ask(app, one, request());
        assert_eq!((error(&peer), left(app, one)), (code, 2));
    };
    refused(&mut app, NOT_RECALLED);
    let level = |app: &mut App, grade| {
        let state = silkroad_protocol::local_guild::GuildState { guild: 9, grade, ..default() };
        let mut queue = app.world_mut().resource_mut::<Queue>();
        queue.remember_sheet(one, Sheet { guild: 9, level: 5, ..default() });
        queue.remember(one, state);
    };
    level(&mut app, 2);
    refused(&mut app, NOT_RECALLED);
    level(&mut app, 3);
    app.world_mut().entity_mut(one).insert(stand(25100));
    refused(&mut app, ONLY_IN_TOWN);
    app.world_mut().get_mut::<PlayerInventory>(one).unwrap().quest_pending = true;
    refused(&mut app, BUSY);
    app.world_mut().get_mut::<Health>(one).unwrap().current_health = 0;
    refused(&mut app, INVALID_ITEM);
    assert!(app.world().resource::<Calls>().open.is_empty());
}

#[test]
fn an_answer_is_checked_again_and_expires() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, _one_peer) = member(&mut app, 1, 5);
    let (two, two_peer) = member(&mut app, 2, 5);
    let (three, three_peer) = member(&mut app, 3, 5);
    ask(&mut app, one, request());
    let answer = RecallAnswer { job: 1, sender: 1, accept: 1 };
    while two_peer.sent().is_some() || three_peer.sent().is_some() {}
    app.world_mut().resource_mut::<Directory>().0.remove(&two);
    ask(&mut app, two, answer);
    assert!(matches!(
        received::<RecallReply>(&two_peer)[..],
        [RecallReply { result: GuildAck::Failure { error: NOT_RECALLED } }]
    ));
    app.world_mut().resource_mut::<Time>().advance_by(OFFER_TIME);
    ask(&mut app, three, answer);
    assert!(three_peer.sent().is_none());
    for player in [two, three] {
        assert!(app.world().get::<PendingReturnScroll>(player).is_none());
    }
}

#[test]
fn nobody_is_recalled_with_a_transport() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (one, _one_peer) = member(&mut app, 1, 5);
    let (two, two_peer) = member(&mut app, 2, 5);
    app.world_mut().entity_mut(two).insert(crate::game::companions::PetKeeper::leading_for_test());
    ask(&mut app, one, request());
    while two_peer.sent().is_some() {}
    ask(&mut app, two, RecallAnswer { job: 1, sender: 1, accept: 1 });
    assert!(matches!(
        received::<RecallReply>(&two_peer)[..],
        [RecallReply { result: GuildAck::Failure { error: NOT_RECALLED } }]
    ));
    assert!(app.world().get::<PendingReturnScroll>(two).is_none());
}
