use super::combat_tests::{command, open_ground, wolf, wolf_scroll, WOLF};
use super::commands::{Pending, Ticket};
use super::health::{depart, is_care, last_health, CORPSE_TIME};
use super::pet::{Kind, Pet};
use super::tests::*;
use super::world::{Active, Companions};
use super::*;
use crate::agent::goal::{AgentGoal, GoalTracker};
use crate::agent::state::Idle;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::Player;
use crate::event::ClientDisconnectedEvent;
use crate::persistence::WriteOutcome;
use crate::world::WorldData;
use silkroad_data::DataEntry;
use silkroad_game_base::{BadStatusType, SpawningState};
use silkroad_protocol::combat::PerformActionUpdate;
use silkroad_protocol::inventory::{ItemUseResponse, PetScrollState};
use silkroad_protocol::world::{AliveState, EntityBarUpdates, EntityBarsUpdate, EntityUpdateState, UpdatedState};
use skrillax_server::DetachedPeer;
use tokio::sync::oneshot::Sender;

const KIT: TypeId = TypeId(3, 3, 1, 4);
const GRASS: TypeId = TypeId(3, 3, 1, 6);
const PILL: TypeId = TypeId(3, 3, 2, 7);

/// Params and extra params as the item data has them.
fn remedy(ref_id: u32, type_id: TypeId, params: [isize; 4], extra: [isize; 4]) -> Item {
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
    active(&mut game, owner).hp = hp;
    game.wait(10);
    seen(&peer);
    (game, owner, peer, uid)
}

fn active(game: &mut Game, owner: Entity) -> &mut Active {
    game.app.world_mut().resource_mut::<Companions>().into_inner().get_mut(owner, Kind::Attack).unwrap()
}

fn uses(slot: u8, type_id: TypeId, extra: &[u8]) -> ItemUseRequest {
    ItemUseRequest { slot, type_id: type_id.to_packed_le_bytes(), extra: extra.to_vec() }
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
    Struck,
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
        } else if let Some(scroll) = packet.as_packet::<PetScrollUpdate>() {
            all.push(Seen::Scroll(scroll.state));
        } else if let Some(update) = packet.as_packet::<CompanionUpdate>() {
            if matches!(update.change, CompanionChange::Removed) {
                all.push(Seen::Closed);
            }
        } else if packet.as_packet::<PerformActionUpdate>().is_some() {
            all.push(Seen::Struck);
        }
    }
    all
}

#[test]
fn a_kit_heals_from_the_health_at_the_commit() {
    let (mut game, owner, peer, uid) = healer(40);
    game.send(owner, kit(uid));
    let answer = hold(&mut game);
    let pending = &game.app.world().resource::<Pending>().0[0];
    assert_eq!((pending.pet.hp, pending.bag.len()), (80, 1), "30 points and 10 percent");
    assert!(seen(&peer).is_empty(), "nothing changes before the commit");
    // The second click of the same moment meets the lock.
    game.send(owner, kit(uid));
    assert_eq!(seen(&peer), [Seen::Used(Err(BUSY))]);
    active(&mut game, owner).hp = 25;
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::Hp(25)]);
    answer.send(WriteOutcome::Stored).unwrap();
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::Used(Ok(4)), Seen::Hp(65)]);
    game.wait(0);
    assert_eq!(game.keeper(owner).get(WOLF).unwrap().hp, 65);
    game.send(owner, kit(uid));
    assert_eq!(seen(&peer), [Seen::Used(Err(0x185b))], "it needs a pause");
}

#[test]
fn a_rejected_or_unknown_commit_heals_nothing() {
    for outcome in [WriteOutcome::Rejected, WriteOutcome::Uncertain] {
        let (mut game, owner, peer, uid) = healer(40);
        game.send(owner, kit(uid));
        hold(&mut game).send(outcome).unwrap();
        game.wait(10);
        let rejected = outcome == WriteOutcome::Rejected;
        assert_eq!(active(&mut game, owner).hp, 40);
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
        (kit(uid), 0x187a),
        (kit(uid + 1), INVALID_ITEM),
        (uses(20, KIT, &[]), INVALID_ITEM),
        (uses(20, KIT, &[1, 2, 3, 4, 5]), INVALID_ITEM),
        (uses(20, PILL, &uid.to_le_bytes()), INVALID_ITEM),
        (uses(22, PILL, &uid.to_le_bytes()), 0x187a),
        (uses(21, GRASS, &[17]), 0x187a),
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
    // A kit for fellow pets belongs to nobody, and without the switch none does.
    let bag = game.app.world().get::<PlayerInventory>(owner).unwrap();
    let fellow = uses(23, KIT, &uid.to_le_bytes());
    assert!(claims_item_use(bag, &kit(uid), true) && !claims_item_use(bag, &fellow, true));
    assert!(!claims_item_use(bag, &kit(uid), false));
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
    game.wait(2_000);
    seen(&peer);
    game.send(owner, pill());
    assert_eq!(seen(&peer), [Seen::Used(Err(0x187a))]);
    // As for players, a zombie takes harm from a kit.
    active(&mut game, owner).body.status().apply(BadStatusType::Zombie, 60_000, 0, 1, 1);
    game.send(owner, kit(uid));
    hold(&mut game).send(WriteOutcome::Stored).unwrap();
    game.wait(0);
    assert_eq!(active(&mut game, owner).hp, 10);
}

#[test]
fn a_dead_pet_stays_in_its_scroll_until_it_is_revived() {
    let (mut game, owner, peer, uid) = healer(60);
    let summon = || uses(17, TypeId(3, 2, 1, 1), &[]);
    game.prey(owner, 9001, 1, place(1050.0), 10);
    active(&mut game, owner).hp = 0;
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::Hp(0), Seen::Died(uid)]);
    game.wait(10);
    assert!(seen(&peer).is_empty(), "it dies once");
    game.send(owner, command(uid, COMPANION_ATTACK, Some(9001)));
    assert!(!game.fighting(owner));
    game.send(owner, kit(uid));
    assert_eq!(seen(&peer), [Seen::Used(Err(0x187a))]);
    game.send(owner, uses(21, GRASS, &[17]));
    assert_eq!(seen(&peer), [Seen::Used(Err(0x187a))], "the body is still there");

    game.wait(CORPSE_TIME.as_millis() as u64);
    assert_eq!(seen(&peer), [Seen::Closed, Seen::Scroll(4)]);
    assert_eq!(game.wolf(owner), None);
    let state = game.keeper(owner).resting_scroll(&wolf_scroll());
    assert!(matches!(state, Some(PetScrollState::Dead(_))), "also after the next login");
    game.send(owner, summon());
    assert_eq!(seen(&peer), [Seen::Used(Err(0x18a4))]);

    game.send(owner, uses(21, GRASS, &[17]));
    let answer = hold(&mut game);
    game.send(owner, uses(21, GRASS, &[17]));
    game.send(owner, summon());
    assert_eq!(seen(&peer), [Seen::Used(Err(BUSY)), Seen::Used(Err(BUSY))]);
    answer.send(WriteOutcome::Stored).unwrap();
    game.wait(2_000);
    assert_eq!(seen(&peer), [Seen::Used(Ok(4)), Seen::Scroll(3)]);
    game.send(owner, uses(21, GRASS, &[17]));
    assert_eq!(seen(&peer), [Seen::Used(Err(0x187a))], "it lives");
    game.send(owner, summon());
    assert!(game.wolf(owner).is_some());
    assert_eq!(active(&mut game, owner).hp, 100);
}

#[test]
fn death_during_a_commit_wins_over_the_kit() {
    let (mut game, owner, peer, uid) = healer(40);
    game.send(owner, kit(uid));
    let answer = hold(&mut game);
    active(&mut game, owner).hp = 0;
    game.wait(CORPSE_TIME.as_millis() as u64 * 2);
    game.wait(CORPSE_TIME.as_millis() as u64 * 2);
    assert!(game.wolf(owner).is_some(), "the body waits for the answer");
    seen(&peer);
    answer.send(WriteOutcome::Stored).unwrap();
    game.wait(10);
    game.wait(10);
    assert_eq!(seen(&peer), [Seen::Used(Ok(4)), Seen::Closed, Seen::Scroll(4)]);
    assert!(game.keeper(owner).get(WOLF).unwrap().is_dead());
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
    assert_eq!(active(&mut game, owner).hp, 80);
    // The owner leaves: the world forgets the pet.
    game.app.world_mut().entity_mut(owner).despawn();
    game.wait(10);
    assert_eq!(game.app.world().resource::<Companions>().active(owner, Kind::Attack), None);
}

/// The owner leaves in the last moment of a frame, as `tick_logout` does it.
fn log_out(game: &mut Game, owner: Entity) {
    let leave = move |mut events: MessageWriter<ClientDisconnectedEvent>| {
        events.write(ClientDisconnectedEvent(owner));
    };
    game.app.add_systems(PostUpdate, leave).add_systems(Last, (depart, crate::net::despawn_disconnected).chain());
    game.wait(10);
    assert!(game.app.world().get_entity(owner).is_err(), "the owner is gone in the same frame");
}

#[test]
fn a_crash_never_finds_a_wounded_pet_healthy() {
    let (mut game, owner, _peer, uid) = healer(99);
    // One frame after the first wound, without waiting for the pause.
    assert_eq!(active(&mut game, owner).body.stored(), 99);
    active(&mut game, owner).hp = 60;
    game.wait(10);
    assert_eq!(active(&mut game, owner).body.stored(), 99, "at most the last seconds are lost");
    game.wait(5_000);
    assert_eq!(active(&mut game, owner).body.stored(), 60);
    // A kit makes it healthy, and the next wound counts at once again.
    active(&mut game, owner).hp = 70;
    game.send(owner, kit(uid));
    hold(&mut game).send(WriteOutcome::Stored).unwrap();
    game.wait(10);
    assert_eq!((active(&mut game, owner).hp, active(&mut game, owner).body.stored()), (100, 100));
    active(&mut game, owner).hp = 90;
    game.wait(10);
    assert_eq!(active(&mut game, owner).body.stored(), 90);
    active(&mut game, owner).hp = 0;
    game.wait(10);
    assert_eq!(active(&mut game, owner).body.stored(), 0, "death waits for nothing");
}

#[test]
fn a_logout_stores_wounds_and_death_of_the_last_frame() {
    for hp in [10, 0] {
        let (mut game, owner, _peer, _) = healer(40);
        let hurt = move |mut companions: ResMut<Companions>| {
            companions.get_mut(owner, Kind::Attack).unwrap().hp = hp;
        };
        // After every other system of the pets.
        game.app.add_systems(PostUpdate, hurt);
        log_out(&mut game, owner);
        assert_eq!(active(&mut game, owner).body.stored(), hp);
    }
}

#[test]
fn a_logout_keeps_the_wounds_while_another_pet_waits_for_its_answer() {
    // 0: the change is about another pet. 1: its answer was lost before.
    for case in 0..2 {
        let (mut game, owner, _peer, uid) = healer(40);
        game.send(owner, kit(uid));
        let _answer = hold(&mut game);
        let mut pending = game.app.world_mut().resource_mut::<Pending>();
        match case {
            0 => pending.0[0].pet.id += 1,
            _ => pending.0.clear(),
        }
        active(&mut game, owner).hp = 25;
        log_out(&mut game, owner);
        assert_eq!(active(&mut game, owner).body.stored(), [25, 40][case], "case {case}");
    }
}

#[test]
fn a_logout_with_a_kit_on_its_way_stores_what_the_kit_came_to() {
    // Health at the logout, and what is stored for each answer.
    let cases = [(25, Some(65), Some(25), None), (40, Some(80), Some(40), None), (0, Some(0), Some(0), Some(0))];
    for (hp, used, unused, unknown) in cases {
        for (outcome, expected) in
            [(WriteOutcome::Stored, used), (WriteOutcome::Rejected, unused), (WriteOutcome::Uncertain, unknown)]
        {
            let (mut game, owner, _peer, uid) = healer(40);
            game.send(owner, kit(uid));
            // The real write cannot reach a database. This one has no answer yet.
            let _answer = hold(&mut game);
            let landed = store::Landed::default();
            game.app.world_mut().resource_mut::<Pending>().0[0].landed = landed.clone();
            active(&mut game, owner).hp = hp;
            game.wait(10);
            let stored = active(&mut game, owner).body.stored();
            assert_eq!(stored, if hp == 0 { 0 } else { 40 }, "nothing overtakes the kit");
            let world = game.app.world_mut();
            let change = world.remove_resource::<Pending>().unwrap();
            let companions = world.resource_mut::<Companions>().into_inner();
            let active = companions.get_mut(owner, Kind::Attack).unwrap();
            let last = last_health(active, 100, change.0.first()).unwrap();
            assert_eq!(last.value(), None, "no answer yet");
            landed.set(outcome).unwrap();
            assert_eq!(last.value(), expected, "{hp} {outcome:?}");
        }
    }
}

/// The monster of the client data turns to the pet that hurts it, and kills it.
#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 and SILKROAD_DATA_PK2 to local 1.696 archives"]
fn a_monster_of_the_client_data_kills_a_weak_pet() {
    let media =
        pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let cares = WorldData::items().iter().filter(|item| is_care(item)).count();
    println!("{cares} items care for pets");
    assert!(cares >= 11);

    let (nav, home, field) = open_ground(10.0);
    let mut game = Game::arena();
    game.app.insert_resource(nav);
    let model = WorldData::characters().find_code("COS_P_WOLF_001").unwrap();
    let (owner, peer, uid) = game.tamer(Pet::new(WOLF, 20, Kind::Attack, model, i64::MAX), home);
    let monster = WorldData::characters().iter().find(|c| c.common.id == "MOB_CH_MANGNYANG").unwrap();
    // It has far more health than the pet can take.
    let prey = game.prey(owner, 9001, monster.ref_id(), field, 1_000_000);
    let mut goal = GoalTracker::default();
    goal.switch_goal(AgentGoal::attacking(owner));
    game.app.world_mut().entity_mut(prey.0).insert((goal, Idle));
    game.wait(100);
    assert!(game.app.world().get::<FacingPet>(prey.0).is_none(), "the pet did nothing yet");
    let full = active(&mut game, owner).hp;
    seen(&peer);
    game.send(owner, command(uid, COMPANION_ATTACK, Some(9001)));
    let (mut struck, mut faced) = (0, false);
    for _ in 0..6_000 {
        game.wait(100);
        faced |= game.app.world().get::<FacingPet>(prey.0).is_some();
        struck += seen(&peer).iter().filter(|message| **message == Seen::Struck).count();
        if active(&mut game, owner).hp == 0 {
            break;
        }
    }
    println!("{struck} attacks for {full} HP");
    assert!(faced && struck > 0 && active(&mut game, owner).hp == 0);
    game.wait(10);
    game.wait(10);
    assert!(game.app.world().get::<FacingPet>(prey.0).is_none(), "it goes on with its goal");
    assert!(game.app.world().get::<GoalTracker>(prey.0).unwrap().is_attacking());
}
