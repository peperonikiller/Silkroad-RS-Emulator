use super::*;
use crate::agent::component::Agent;
use crate::agent::goal::GoalTracker;
use crate::agent::state::AgentStateQueue;
use crate::comp::damage::DamageReceiver;
use crate::comp::inventory::PlayerInventory;
use crate::comp::player::{Buffed, PendingReturnScroll, Player, ReturnKind};
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{exp::SP, EntityReference, GameEntity, Health, Mana};
use crate::config::GameConfig;
use crate::event::EntityDeath;
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::companions::tests::{item, main_bag, place, Game};
use crate::game::inventory::{checkout, handle_item_use_input};
use crate::game::status::tick_status_and_buffs;
use crate::input::PlayerInputEvent;
use crate::sync::{SynchronizationCollector, SynchronizationStage};
use bevy::prelude::*;
use silkroad_game_base::Item;
use silkroad_protocol::inventory::{ItemUseRequest, ItemUseResponse};
use silkroad_protocol::world::{EntityBarUpdates, EntityBarsUpdate};
use skrillax_server::DetachedPeer;
use std::time::Duration;
use BadStatusType::*;

/// The series that a Purification Pill treats, from its record.
const SERIES: isize = 25_145_280;
const SLOT: u8 = 17;
const INVALID: u16 = 0x1803;
const ALL: [BadStatusType; 25] = [
    Freezing, Frostbite, ElectricShock, Burn, Poison, Zombie, Sleep, Bind, Dull, Fear, ShortSight, Bleed, Petrify,
    Darkness, Stun, Disease, Confusion, Decay, Weaken, Impotent, Division, Panic, Combustion, Hidden, KnockDown,
];

fn record(kind: u8, params: [isize; 4], extra_params: [isize; 4]) -> Item {
    let plain = item(55, TypeId(3, 3, 2, kind), 5);
    let reference = RefItemData { params, extra_params, ..plain.reference.clone() };
    Item { reference: Box::leak(Box::new(reference)), ..plain }
}

fn universal(points: isize) -> Item {
    record(6, [points; 4], [points, points, -1, -1])
}

fn purification(level: isize) -> Item {
    record(1, [SERIES, level, 100, -1], [-1; 4])
}

fn both(points: isize, level: isize) -> Item {
    record(9, [63, points, SERIES, level], [100, 1, 2000, 2000])
}

fn states(list: &[(BadStatusType, u8)]) -> BadStatusState {
    let mut states = BadStatusState::default();
    for &(kind, level) in list {
        states.apply(kind, 60_000, 0, level, 99);
    }
    states
}

fn mask(kinds: &[BadStatusType]) -> u32 {
    kinds.iter().fold(0, |mask, kind| mask | kind.bit())
}

/// The number that is left, or the reason of the refusal.
fn used(peer: &DetachedPeer) -> (Vec<Result<u16, u16>>, Vec<(u32, u32)>) {
    let (mut answers, mut shown) = (Vec::new(), Vec::new());
    while let Some(packet) = peer.sent() {
        if let Some(reply) = packet.as_packet::<ItemUseResponse>() {
            answers.push(match *reply {
                ItemUseResponse::Success { slot, remaining_amount, .. } => {
                    assert!(slot >= SLOT);
                    Ok(remaining_amount)
                },
                ItemUseResponse::Failure { error_code } => Err(error_code),
            });
        } else if let Some(EntityBarsUpdate { unique_id, updates: EntityBarUpdates::Status { effects, .. }, .. }) =
            packet.as_packet::<EntityBarsUpdate>()
        {
            shown.push((*unique_id, *effects));
        }
    }
    (answers, shown)
}

struct Ward {
    game: Game,
    player: Entity,
    own: DetachedPeer,
}

impl Ward {
    fn new(items: &[(u8, Item)]) -> Self {
        let mut game = Game::bare();
        game.app
            .insert_resource(GameConfig { max_level: 100, ..GameConfig::default() })
            .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
            .init_resource::<ActionIdCounter>()
            .init_resource::<SynchronizationCollector>()
            .init_resource::<checkout::Pending>()
            .init_resource::<Time<Real>>()
            .add_message::<EntityDeath>()
            .configure_sets(PostUpdate, SynchronizationStage::Distribution)
            .add_systems(Update, (handle_item_use_input, tick_status_and_buffs).chain())
            .add_systems(PostUpdate, crate::sync::synchronize_updates);
        let (player, own) = Self::join(&mut game, 1, items);
        Ward { game, player, own }
    }

    fn join(game: &mut Game, id: u32, items: &[(u8, Item)]) -> (Entity, DetachedPeer) {
        let (entity, peer) = game.join(id, items);
        game.app.world_mut().entity_mut(entity).insert((
            (Mana::with_max(100), ActiveStatusEffects::default(), Agent::default(), SP::new(0)),
            (Buffed::default(), GoalTracker::default(), AgentStateQueue::default(), DamageReceiver::default()),
        ));
        (entity, peer)
    }

    fn put(&mut self, component: impl Bundle) {
        self.game.app.world_mut().entity_mut(self.player).insert(component);
    }

    /// The clients know these states already.
    fn suffer(&mut self, list: &[(BadStatusType, u8)]) {
        let bad_status = states(list);
        let last_sent_bad_status_mask = bad_status.bitmask_u32();
        self.put(ActiveStatusEffects { bad_status, last_sent_bad_status_mask, ..Default::default() });
    }

    fn ask(&mut self, slot: u8) {
        let bag = self.game.app.world().get::<PlayerInventory>(self.player).unwrap();
        let kind = bag.get_item_at(bag.slot_from_raw(slot & 0x7f).unwrap()).unwrap().reference.common.type_id;
        let input = ItemUseRequest { slot, type_id: kind.to_packed_le_bytes(), extra: vec![] };
        self.game.app.world_mut().write_message(PlayerInputEvent::new(self.player, input));
    }

    fn wait(&mut self, ms: u64) {
        self.game.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(ms));
        self.game.app.update();
    }

    fn take(&mut self, slot: u8) -> Vec<Result<u16, u16>> {
        self.ask(slot);
        self.wait(1);
        used(&self.own).0
    }

    fn left(&self) -> u32 {
        self.game.app.world().get::<ActiveStatusEffects>(self.player).unwrap().bad_status.bitmask_u32()
    }

    fn amount(&self, slot: u8) -> u16 {
        let bag = self.game.app.world().get::<PlayerInventory>(self.player).unwrap();
        bag.get_item_at(bag.slot_from_raw(slot).unwrap()).map_or(0, Item::stack_size)
    }

    fn changed_slots(&mut self) -> usize {
        self.game.app.world_mut().get_mut::<PlayerInventory>(self.player).unwrap().take_final_slots().len()
    }
}

#[test]
fn a_universal_pill_ends_every_state_up_to_its_points() {
    let mut ward = Ward::new(&[(SLOT, universal(68))]);
    ward.suffer(&[(Freezing, 67), (Burn, 68), (Poison, 69), (Bleed, 1), (Stun, 1), (Zombie, 1)]);
    assert_eq!(ward.take(SLOT), [Ok(4)]);
    assert_eq!(ward.left(), mask(&[Poison, Bleed, Stun]));
    assert_eq!(ward.changed_slots(), 1);
}

#[test]
fn a_purification_pill_ends_one_random_state_up_to_its_level() {
    let cure = Cure::of(purification(3).reference).unwrap();
    let ill = states(&[(Bleed, 2), (Panic, 3), (Division, 4), (Burn, 1), (Stun, 1), (Petrify, 1), (Hidden, 1)]);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let ending = cure.ending(&ill);
        assert_eq!(ending.len(), 1);
        seen.insert(ending[0]);
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [Bleed, Panic]);

    let mut ward = Ward::new(&[(SLOT, purification(3))]);
    ward.suffer(&[(Bleed, 2), (Panic, 3), (Division, 4)]);
    assert_eq!(ward.take(SLOT), [Ok(4)]);
    let left = ward.left();
    assert!(left == mask(&[Bleed, Division]) || left == mask(&[Panic, Division]));
}

#[test]
fn an_abnormal_state_potion_has_both_effects() {
    let mut ward = Ward::new(&[(SLOT, both(68, 3))]);
    ward.suffer(&[(Burn, 68), (Freezing, 20), (Poison, 69), (Dull, 3), (Fear, 4)]);
    assert_eq!(ward.take(SLOT), [Ok(4)]);
    assert_eq!(ward.left(), mask(&[Poison, Fear]));
}

#[test]
fn nothing_is_lost_without_an_effect_and_no_timer_starts() {
    for (pill, ill) in [
        (universal(36), vec![]),
        (universal(36), vec![(Burn, 37), (Bleed, 1)]),
        (purification(3), vec![(Burn, 1), (Bleed, 4), (Stun, 1), (Petrify, 1)]),
        (both(68, 3), vec![(Burn, 69), (Bleed, 4), (Stun, 1)]),
    ] {
        let mut ward = Ward::new(&[(SLOT, pill)]);
        ward.suffer(&ill);
        // Text only without any state, because the automatic cure repeats its request.
        assert_eq!(ward.take(SLOT), [Err(if ill.is_empty() { 0x187a } else { INVALID })]);
        assert_eq!((ward.left(), ward.amount(SLOT), ward.changed_slots()), (states(&ill).bitmask_u32(), 5, 0));
        ward.suffer(&[(Burn, 1), (Bleed, 1)]);
        assert_eq!(ward.take(SLOT), [Ok(4)]);
    }
}

#[test]
fn records_without_numbers_and_other_cures_are_refused() {
    // The companions answer for the cure of a pet, so this handler is silent.
    for (other, answer) in [
        (record(8, [-1; 4], [-1; 4]), vec![Err(INVALID)]),
        (record(6, [-1; 4], [-1; 4]), vec![Err(INVALID)]),
        (record(7, [36; 4], [36; 4]), vec![]),
    ] {
        assert_eq!(Cure::of(other.reference), None);
        let mut ward = Ward::new(&[(SLOT, other)]);
        ward.suffer(&[(Burn, 1), (Bleed, 1)]);
        assert_eq!(ward.take(SLOT), answer);
        assert_eq!((ward.amount(SLOT), ward.left()), (5, mask(&[Burn, Bleed])));
    }
}

#[test]
fn each_family_waits_for_its_own_timer() {
    for (pill, ms) in [(universal(68), 1000), (purification(3), 20_000), (both(68, 3), 2000)] {
        let mut ward = Ward::new(&[(SLOT, pill), (18, pill)]);
        let ill = [(Burn, 1), (Bleed, 1)];
        ward.suffer(&ill);
        // Both arrive in one frame. The second names another stack of the family.
        ward.ask(SLOT);
        ward.ask(18);
        ward.wait(0);
        assert_eq!(used(&ward.own).0, [Ok(4), Err(INVALID)]);
        ward.suffer(&ill);
        ward.wait(ms - 1);
        ward.ask(18);
        ward.wait(0);
        assert_eq!((used(&ward.own).0, ward.amount(18)), (vec![Err(INVALID)], 5));
        ward.wait(1);
        assert_eq!(ward.take(18), [Ok(4)]);
    }
    let mut ward = Ward::new(&[(SLOT, universal(68)), (18, purification(3)), (19, both(68, 3))]);
    for slot in [SLOT, 18, 19] {
        ward.suffer(&[(Burn, 1), (Bleed, 1)]);
        assert_eq!(ward.take(slot), [Ok(4)], "slot {slot}");
    }
}

#[test]
fn the_owner_and_an_observer_see_the_state_end_once() {
    // The high bit marks an automatic use. It takes the same way.
    for slot in [SLOT, SLOT | 0x80] {
        let mut ward = Ward::new(&[(SLOT, both(68, 3))]);
        let (observer, near) = Ward::join(&mut ward.game, 2, &[]);
        let object = *ward.game.app.world().get::<GameEntity>(ward.player).unwrap();
        let other = *ward.game.app.world().get::<GameEntity>(observer).unwrap();
        let mut view = ward.game.app.world_mut().get_mut::<Visibility>(ward.player).unwrap();
        view.entities_in_radius.insert(EntityReference(observer, other));
        ward.suffer(&[(Freezing, 30), (Poison, 80), (Bind, 3)]);
        ward.wait(1);
        assert_eq!((used(&ward.own).1, used(&near).1), (vec![], vec![]));
        ward.ask(slot);
        ward.wait(1);
        let told = vec![(object.unique_id, Poison.bit())];
        assert_eq!(used(&ward.own), (vec![Ok(4)], told.clone()));
        assert_eq!(used(&near), (vec![], told));
        let status = ward.game.app.world().get::<ActiveStatusEffects>(ward.player).unwrap();
        assert!(!status.is_action_blocked() && !status.is_movement_blocked());
        ward.wait(1);
        assert_eq!((used(&ward.own).1, used(&near).1), (vec![], vec![]));
    }
}

#[test]
fn the_dead_the_busy_and_those_who_return_to_town_keep_their_pills() {
    let town = || PendingReturnScroll { destination: place(0.), expires_at: Duration::MAX, kind: ReturnKind::Town };
    for case in ["dead", "stall", "exchange", "saving", "return"] {
        let mut ward = Ward::new(&[(SLOT, universal(68))]);
        ward.suffer(&[(Burn, 1)]);
        let mut entity = ward.game.app.world_mut().entity_mut(ward.player);
        match case {
            "dead" => entity.get_mut::<Health>().unwrap().reduce(100),
            "stall" => entity.get_mut::<PlayerInventory>().unwrap().market_held = true,
            "exchange" => entity.get_mut::<PlayerInventory>().unwrap().exchange_held = true,
            "saving" => entity.get_mut::<PlayerInventory>().unwrap().quest_pending = true,
            _ => drop(entity.insert(town())),
        }
        let code = if matches!(case, "dead" | "return") { INVALID } else { 0x181e };
        assert_eq!(ward.take(SLOT), [Err(code)], "{case}");
        assert_eq!((ward.amount(SLOT), ward.left()), (5, Burn.bit()), "{case}");
    }
}

/// No cure, but the same way of use.
#[test]
fn a_battle_nostrum_heals_only_inside_a_battlefield() {
    use crate::comp::pos::{Copied, Position};
    use silkroad_definitions::Region;
    use silkroad_game_base::{Heading, LocalPosition};
    let reference = RefItemData { params: [0, 70, 0, 70], ..item(39746, TypeId(3, 3, 1, 13), 5).reference.clone() };
    let stack = Item { reference: Box::leak(Box::new(reference)), ..item(39746, TypeId(3, 3, 1, 13), 5) };
    let mut ward = Ward::new(&[(SLOT, stack)]);
    let arena = LocalPosition(Region::new(27091), cgmath::Vector3::new(800., 800., 950.)).to_global();
    let map = || Position::new(arena, Heading(0.));
    let copy = Copied::new(std::num::NonZeroU32::MIN, place(0.).position());
    let bars = |ward: &Ward| {
        let person = ward.game.app.world().entity(ward.player);
        (person.get::<Health>().unwrap().current_health, person.get::<Mana>().unwrap().current_mana)
    };
    let hurt = |ward: &mut Ward| {
        let mut person = ward.game.app.world_mut().entity_mut(ward.player);
        person.get_mut::<Health>().unwrap().reduce(90);
        person.get_mut::<Mana>().unwrap().spend(90);
    };
    hurt(&mut ward);
    for elsewhere in [place(0.), place(0.).inside(copy), map()] {
        ward.put(elsewhere);
        assert_eq!(ward.take(SLOT), [Err(0x1905)]);
        assert_eq!((bars(&ward), ward.amount(SLOT)), ((10, 10), 5));
    }
    ward.put(map().inside(copy));
    assert_eq!(ward.take(SLOT), [Ok(4)]);
    assert_eq!(bars(&ward), (80, 80));
    ward.wait(3998);
    assert_eq!(ward.take(SLOT), [Err(INVALID)]);
    assert_eq!(ward.take(SLOT), [Ok(3)]);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to the local 1.696 Media.pk2"]
fn every_cure_of_the_client_data_ends_states_up_to_its_strength() {
    let mut count = std::collections::BTreeMap::new();
    let mut ward = Ward::new(&[]);
    for reference in crate::world::packed_test_items().iter() {
        let TypeId(3, 3, 2, kind) = reference.common.type_id else { continue };
        *count.entry(kind).or_insert(0) += 1;
        let code = &reference.common.id;
        let (params, extra) = (reference.params, reference.extra_params);
        // The strength against the six elements and against the three series.
        let (points, level) = match kind {
            1 => (0, params[1]),
            6 => (params[0], 0),
            9 => (params[1], params[3]),
            _ => {
                assert_eq!(Cure::of(reference), None, "{code}");
                continue;
            },
        };
        match kind {
            1 => assert_eq!((params[0], params[2]), (SERIES, 100), "{code}"),
            6 => assert!(params.iter().chain(&extra[..2]).all(|&value| value == points), "{code}"),
            _ => assert_eq!((params[0], params[2], extra), (63, SERIES, [100, 1, 2000, 2000]), "{code}"),
        }
        assert_eq!(reference.required_level, None, "{code}");
        for state in ALL {
            let strength = if (state as u8) < 6 { points } else { level };
            let treated = strength > 0 && !matches!(state, Stun | Petrify | Hidden);
            for (offset, weak) in [(-1, true), (0, true), (1, false)] {
                // A state holds its level in one byte, and starts at 1.
                let Ok(at @ 1..) = u8::try_from(strength.max(1) + offset) else { continue };
                let stack = Item { reference, ..item(1, reference.common.type_id, 5) };
                ward.put((main_bag(&[(SLOT, stack)]), Player::for_test("Player")));
                ward.suffer(&[(state, at)]);
                let ends = treated && weak;
                assert_eq!(ward.take(SLOT), [if ends { Ok(4) } else { Err(INVALID) }], "{code} {state:?} {at}");
                assert_eq!(ward.left(), if ends { 0 } else { state.bit() }, "{code} {state:?} {at}");
                assert_eq!(ward.amount(SLOT), if ends { 4 } else { 5 }, "{code} {state:?} {at}");
            }
        }
    }
    println!("cures by type: {count:?}");
    assert!([1, 6, 9].iter().all(|kind| count[kind] >= 8), "{count:?}");
}
