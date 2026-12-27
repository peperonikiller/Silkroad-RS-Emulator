use super::combat_tests::{wolf, wolf_scroll, WOLF};
use super::commands::{Pending, Ticket};
use super::pet::{Kind, Pet};
use super::tests::*;
use super::world::{Active, Companions};
use super::*;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::Player;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::{ProgressionWrites, WriteOutcome};
use crate::tasks::TaskCreator;
use crate::world::WorldData;
use std::time::Duration;
use silkroad_game_base::{BadStatusType, SpawningState};
use silkroad_protocol::inventory::{ItemUseResponse, PetScrollState};
use silkroad_protocol::world::{AliveState, EntityBarUpdates, EntityBarsUpdate, EntityUpdateState, UpdatedState};
use skrillax_server::DetachedPeer;
use tokio::sync::oneshot::Sender;

const KIT: TypeId = TypeId(3, 3, 1, 4);
const GRASS: TypeId = TypeId(3, 3, 1, 6);
const PILL: TypeId = TypeId(3, 3, 2, 7);

/// Params and extra params as the item data has them.
pub(super) fn remedy(ref_id: u32, type_id: TypeId, params: [isize; 4], extra: [isize; 4]) -> Item {
    let mut item = item(ref_id, type_id, 5);
    let reference = RefItemData { params, extra_params: extra, ..item.reference.clone() };
    item.reference = Box::leak(Box::new(reference));
    item
}

/// A tamer with a wolf of 100 HP, kits in 20, revival in 21 and pills in 22.
fn healer(hp: u32) -> (Game, Entity, DetachedPeer, u32) {
    let mut game = Game::arena();
    let (owner, peer, uid) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, wolf(1), i64::MAX), place(1000.0));
    let items = [
        (20, remedy(31, KIT, [30, 10, -1, -1], [-1; 4])),
        (21, remedy(32, GRASS, [-1; 4], [-1; 4])),
        (22, remedy(33, PILL, [36; 4], [36, 36, 0, 0])),
        (23, remedy(34, KIT, [30, 10, -1, -1], [1, -1, -1, -1])),
    ];
    let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(owner).unwrap();
    for (raw, item) in items {
        let slot = bag_slot(&bag, raw);
        bag.put_item_at(slot, item).unwrap();
    }
    bag.take_final_slots();
    set_hp(&mut game, owner, hp);
    game.wait(10);
    seen(&peer);
    (game, owner, peer, uid)
}

fn set_hp(game: &mut Game, owner: Entity, hp: u32) {
    game.app.world_mut().get_mut::<PetKeeper>(owner).unwrap().get_mut(WOLF).unwrap().hp = hp;
}

fn hp(game: &Game, owner: Entity) -> u32 {
    game.keeper(owner).get(WOLF).unwrap().hp
}

/// Whether anything of this account waits for the database. The pool of the
/// tests reaches none, so a queued pet stays in front of everything later.
fn queued(game: &mut Game, owner: Entity) -> bool {
    let account = game.app.world().get::<Player>(owner).unwrap().user.id;
    let last = game.app.world_mut().resource_scope(|world, mut writes: Mut<ProgressionWrites>| {
        writes.enqueue(world.resource::<TaskCreator>(), account, async {})
    });
    game.runtime.block_on(async { tokio::time::timeout(Duration::from_millis(150), last).await.is_err() })
}

fn active(game: &mut Game, owner: Entity) -> &mut Active {
    game.app.world_mut().resource_mut::<Companions>().into_inner().get_mut(owner, Kind::Attack).unwrap()
}

/// With the flags that the client leaves in the low four bits.
fn uses(slot: u8, type_id: TypeId, extra: &[u8]) -> ItemUseRequest {
    let mut type_id = type_id.to_packed_le_bytes();
    type_id[0] |= 0x0c;
    ItemUseRequest { slot, type_id, extra: extra.to_vec() }
}

fn kit(uid: u32) -> ItemUseRequest {
    uses(20, KIT, &uid.to_le_bytes())
}

/// There is no database here, so the test answers for it.
fn hold(game: &mut Game) -> Sender<WriteOutcome> {
    let (answer, result) = tokio::sync::oneshot::channel();
    let mut pending = game.app.world_mut().resource_mut::<Pending>();
    assert_eq!(pending.0.len(), 1);
    pending.0[0].result = Ticket::Bag(result);
    answer
}

#[derive(Debug, PartialEq)]
enum Seen {
    /// Items left, or the error.
    Used(Result<u16, u16>),
    Hp(u32),
    States(u32),
    Died(u32),
    Scroll(u8),
    Closed,
}

fn seen(peer: &DetachedPeer) -> Vec<Seen> {
    let mut all = Vec::new();
    while let Some(packet) = peer.sent() {
        if let Some(reply) = packet.as_packet::<ItemUseResponse>() {
            all.push(Seen::Used(match reply {
                ItemUseResponse::Success { remaining_amount, .. } => Ok(*remaining_amount),
                ItemUseResponse::Failure { error_code } => Err(*error_code),
            }));
        } else if let Some(bars) = packet.as_packet::<EntityBarsUpdate>() {
            match &bars.updates {
                EntityBarUpdates::HP { amount } => all.push(Seen::Hp(*amount)),
                EntityBarUpdates::Status { effects, .. } => all.push(Seen::States(*effects)),
                _ => {},
            }
        } else if let Some(state) = packet.as_packet::<EntityUpdateState>() {
            if matches!(state.update, UpdatedState::Life(AliveState::Dead)) {
                all.push(Seen::Died(state.unique_id));
            }
        } else if let Some(scroll) = packet.as_packet::<BagItemUpdate>() {
            all.extend(scroll.scroll_state.map(Seen::Scroll));
        } else if let Some(update) = packet.as_packet::<CompanionUpdate>() {
            if matches!(update.change, CompanionChange::Removed) {
                all.push(Seen::Closed);
            }
        }
    }
    all
}

#[test]
fn nothing_hurts_a_pet_while_its_kit_is_on_its_way() {
    let (mut game, owner, peer, uid) = healer(40);
    active(&mut game, owner).body.status().apply(BadStatusType::Burn, 60_000, 5, 1, 1);
    game.send(owner, kit(uid));
    let answer = hold(&mut game);
    let pending = &game.app.world().resource::<Pending>().0[0];
    assert_eq!((pending.pet.hp, pending.bag.len()), (80, 1), "30 points and 10 percent");
    // The second click of the same moment meets the lock.
    game.send(owner, kit(uid));
    game.wait(5_000);
    assert_eq!(seen(&peer), [Seen::Used(Err(BUSY))], "nothing changes before the commit");
    assert_eq!(hp(&game, owner), 40);
    answer.send(WriteOutcome::Stored).unwrap();
    game.wait(0);
    assert_eq!(seen(&peer)[..2], [Seen::Used(Ok(4)), Seen::Hp(80)]);
    game.wait(5_000);
    assert!(hp(&game, owner) < 80, "then the fire goes on");
}

/// Every wound is on its way to the database in the frame that dealt it, so a
/// logout or a crash of the owner's session has nothing left to store.
#[test]
fn wounds_and_death_are_queued_before_the_owner_can_leave() {
    let (mut game, owner, _peer, _) = healer(40);
    assert!(queued(&mut game, owner), "summoning queues the reconnect flag");
    game.finish_summon_save(owner, Kind::Attack);
    assert!(!queued(&mut game, owner), "no wound yet");
    for left in [40, 1] {
        let (mut game, owner, _peer, _) = healer(left);
        game.finish_summon_save(owner, Kind::Attack);
        active(&mut game, owner).body.status().apply(BadStatusType::Burn, 60_000, 5, 1, 1);
        // The owner leaves in the last moment of the same frame.
        let leave = move |mut events: MessageWriter<ClientDisconnectedEvent>| {
            events.write(ClientDisconnectedEvent(owner));
        };
        game.app.add_systems(PostUpdate, leave);
        game.wait(5_000);
        assert!(hp(&game, owner) < left);
        assert_eq!(hp(&game, owner) == 0, left == 1);
        assert!(queued(&mut game, owner));
    }
}

/// The client copies the flags of the item into the low four bits.
#[test]
fn flagged_words_are_accepted_and_repeated() {
    let (mut game, owner, peer, uid) = healer(40);
    let states = active(&mut game, owner).body.status();
    states.apply(BadStatusType::Burn, 60_000, 0, 1, 1);
    for mut request in [kit(uid), uses(22, PILL, &uid.to_le_bytes())] {
        let mut other = request.clone();
        other.type_id[3] ^= 1;
        game.send(owner, other);
        request.type_id[0] |= 0x0d;
        let word = request.type_id;
        game.send(owner, request);
        hold(&mut game).send(WriteOutcome::Stored).unwrap();
        game.app.update();
        let mut answers = Vec::new();
        while let Some(packet) = peer.sent() {
            if let Some(reply) = packet.as_packet::<ItemUseResponse>() {
                answers.push(if let ItemUseResponse::Success { type_id, .. } = reply { Some(*type_id) } else { None });
            }
        }
        assert_eq!(answers, [None, Some(word)]);
    }
}

#[test]
fn a_rejected_or_unknown_commit_heals_nothing() {
    for outcome in [WriteOutcome::Rejected, WriteOutcome::Uncertain] {
        let (mut game, owner, peer, uid) = healer(40);
        game.send(owner, kit(uid));
        hold(&mut game).send(outcome).unwrap();
        game.wait(10);
        let rejected = outcome == WriteOutcome::Rejected;
        assert_eq!(hp(&game, owner), 40);
        assert_eq!(seen(&peer), if rejected { vec![Seen::Used(Err(BUSY))] } else { vec![] });
        assert_eq!(game.keeper(owner).locked, !rejected);
        let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
        assert_eq!(bag.get_item_at(bag_slot(bag, 20)).unwrap().stack_size(), 5);
        assert_eq!(bag.busy(), !rejected);
        let kicked = game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len();
        assert_eq!(kicked, usize::from(!rejected));
    }
}

#[test]
fn wrong_uses_of_a_kit_cost_nothing() {
    let (mut game, owner, peer, uid) = healer(100);
    let (stranger, other) = game.join(2, &[(20, remedy(31, KIT, [30, 10, -1, -1], [-1; 4]))]);
    let refused = [
        (kit(uid), INVALID_ITEM),
        (kit(uid + 1), INVALID_ITEM),
        (uses(20, KIT, &[]), INVALID_ITEM),
        (uses(20, KIT, &[1, 2, 3, 4, 5]), INVALID_ITEM),
        (uses(20, PILL, &uid.to_le_bytes()), INVALID_ITEM),
        (uses(22, PILL, &uid.to_le_bytes()), INVALID_ITEM),
        (uses(21, GRASS, &[17]), INVALID_ITEM),
        (uses(21, GRASS, &[20]), INVALID_ITEM),
        (uses(21, GRASS, &uid.to_le_bytes()), INVALID_ITEM),
    ];
    for (request, code) in refused {
        game.send(owner, request.clone());
        assert_eq!(seen(&peer), [Seen::Used(Err(code))], "{request:?}");
    }
    game.send(stranger, kit(uid));
    assert!(seen(&other).contains(&Seen::Used(Err(INVALID_ITEM))), "the pet of somebody else");
    assert!(game.app.world().resource::<Pending>().0.is_empty());
    // A kit for fellow pets is refused for any other pet. Only cures need the switch.
    let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
    let fellow = uses(23, KIT, &uid.to_le_bytes());
    assert!(claims_item_use(bag, &kit(uid), true) && claims_item_use(bag, &fellow, true));
    let pill = uses(22, PILL, &uid.to_le_bytes());
    assert!(claims_item_use(bag, &kit(uid), false) && claims_item_use(bag, &pill, true));
    assert!(!claims_item_use(bag, &pill, false));
    assert!(claims_item_use(bag, &uses(17, TypeId(3, 2, 1, 1), &[]), false));
}

#[test]
fn a_pill_ends_only_the_states_it_is_strong_enough_for() {
    let (mut game, owner, peer, uid) = healer(50);
    let pill = || uses(22, PILL, &uid.to_le_bytes());
    let states = active(&mut game, owner).body.status();
    states.apply(BadStatusType::Burn, 60_000, 0, 36, 1);
    states.apply(BadStatusType::Poison, 60_000, 0, 37, 1);
    states.apply(BadStatusType::Bleed, 60_000, 0, 1, 1);
    let left = BadStatusType::Poison.bit() | BadStatusType::Bleed.bit();
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::States(left | BadStatusType::Burn.bit())]);
    game.send(owner, pill());
    hold(&mut game).send(WriteOutcome::Stored).unwrap();
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::Used(Ok(4)), Seen::States(left)]);
    game.send(owner, pill());
    assert_eq!(seen(&peer), [Seen::Used(Err(INVALID_ITEM))]);
    // As for players, a zombie takes harm from a kit.
    active(&mut game, owner).body.status().apply(BadStatusType::Zombie, 60_000, 0, 1, 1);
    game.send(owner, kit(uid));
    hold(&mut game).send(WriteOutcome::Stored).unwrap();
    game.wait(0);
    assert_eq!(hp(&game, owner), 10);
    // The next one kills it, in the same way as a hit.
    game.wait(0);
    seen(&peer);
    game.send(owner, kit(uid));
    hold(&mut game).send(WriteOutcome::Stored).unwrap();
    game.wait(0);
    let all = seen(&peer);
    assert_eq!(all[..2], [Seen::Used(Ok(3)), Seen::Hp(0)]);
    assert!(all.contains(&Seen::Died(uid)) && all.ends_with(&[Seen::Closed, Seen::Scroll(4)]), "{all:?}");
}

#[test]
fn a_pet_that_burns_to_death_goes_to_its_scroll_and_can_be_revived() {
    let (mut game, owner, peer, uid) = healer(1);
    let summon = || uses(17, TypeId(3, 2, 1, 1), &[]);
    active(&mut game, owner).body.status().apply(BadStatusType::Burn, 60_000, 5, 1, 1);
    game.wait(5_000);
    let all = seen(&peer);
    assert_eq!(all.iter().filter(|message| **message == Seen::Died(uid)).count(), 1, "it dies once");
    assert!(all.ends_with(&[Seen::Hp(0), Seen::Died(uid), Seen::Closed, Seen::Scroll(4)]), "{all:?}");
    assert_eq!(game.wolf(owner), None);
    let state = game.keeper(owner).resting_scroll(&wolf_scroll());
    assert!(matches!(state, Some(PetScrollState::Dead(_))), "also after the next login");
    game.send(owner, summon());
    game.send(owner, kit(uid));
    assert_eq!(seen(&peer), [Seen::Used(Err(PET_IS_DEAD)), Seen::Used(Err(INVALID_ITEM))]);
    game.send(owner, uses(21, GRASS, &[17]));
    hold(&mut game).send(WriteOutcome::Stored).unwrap();
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::Used(Ok(4)), Seen::Scroll(3)]);
    game.send(owner, summon());
    assert_eq!((game.wolf(owner).is_some(), hp(&game, owner)), (true, 100));
}

#[test]
fn a_teleport_keeps_the_health_and_ends_the_states() {
    let (mut game, owner, peer, uid) = healer(40);
    active(&mut game, owner).body.status().apply(BadStatusType::Burn, 60_000, 0, 1, 1);
    game.send(owner, kit(uid));
    let answer = hold(&mut game);
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Loading;
    answer.send(WriteOutcome::Stored).unwrap();
    seen(&peer);
    game.wait(10);
    game.wait(10);
    assert!(seen(&peer).is_empty());
    game.app.world_mut().get_mut::<Player>(owner).unwrap().character.state = SpawningState::Finished;
    game.wait(10);
    game.wait(10);
    game.wait(10);
    assert_ne!(game.wolf(owner), Some(uid));
    let all = seen(&peer);
    // The new window opens with the healed value, so no change follows.
    assert_eq!(all, [Seen::Used(Ok(4)), Seen::Closed, Seen::Scroll(2)]);
    assert_eq!(hp(&game, owner), 80);
    // The owner leaves: the world forgets the pet.
    game.app.world_mut().entity_mut(owner).despawn();
    game.wait(10);
    assert_eq!(game.app.world().resource::<Companions>().active(owner, Kind::Attack), None);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 archive"]
fn items_of_the_client_data_care_for_pets() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let count = |care: fn(&RefItemData) -> bool| WorldData::items().iter().filter(|item| care(item)).count();
    let (supplies, cures) = (count(is_pet_supply), count(is_cure));
    println!("{supplies} supplies, {cures} cures");
    assert!(supplies >= 5 && cures >= 2);
}
