//! Robbery with the systems in their real order. The test plays the database:
//! `answer` decides how the oldest open write ended.
use super::cargo_tests::*;
use super::commands::{Effect, Pending, Ticket};
use super::pet::Pet;
use super::raid::{Cart, GoodsWanted};
use super::tests::*;
use super::world::Companions;
use super::*;
use crate::comp::damage::DamageReceiver;
use crate::comp::drop::Drop;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::npc::{NpcMenu, NPC};
use crate::comp::player::Player;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::{EntityReference, GameEntity, Health};
use crate::agent::state::AgentStateQueue;
use crate::event::{ClientDisconnectedEvent, DamageHitInstance, DamageOrigin, DamageReceiveEvent, EntityDeath, SkillDefinition};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::contest::{ContestKind, Contests, Side};
use crate::game::free_pvp::{Fighters, FreePvp};
use crate::game::jobs::{dress_for_test, robbery, Career, Gain};
use crate::game::target::{OpenShop, Target};
use crate::persistence::WriteOutcome;
use crate::sync::SynchronizationCollector;
use crate::world::EntityLookup;
use bevy::ecs::system::RunSystemOnce;
use silkroad_protocol::inventory::{
    InventoryOperation, InventoryOperationError as Error, InventoryOperationRequest as Operation,
    InventoryOperationResponseData as Reply,
};
use silkroad_game_base::SpawningState;
use silkroad_protocol::jobs::JobProgress;
use silkroad_protocol::world::{EntityBarUpdates, EntityBarsUpdate};
use skrillax_server::DetachedPeer;
use std::time::Duration;

const HUNTER: u8 = 3;
const THIEF: u8 = 2;
const SHOP: u32 = 9;

fn road(robbery_on: bool) -> Game {
    let mut game = Game::bare();
    let mut config = GameConfig::default();
    config.systems.job_robbery = robbery_on;
    config.systems.job_progress = false;
    game.app
        .insert_resource(config)
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .init_resource::<ActionIdCounter>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<crate::game::pulses::Pulses>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<EntityDeath>();
    install(&mut game.app);
    game.app
        .add_systems(Update, robbery::take_sides.run_if(robbery_enabled))
        .add_systems(Update, crate::game::damage::handle_damage)
        .add_systems(PostUpdate, crate::game::drop::create_drops);
    game
}

impl Game {
    /// Somebody in an outfit with a transport that carries these goods.
    fn leader(&mut self, id: u32, kind: u8, cargo: &[(u8, Item)]) -> (Entity, DetachedPeer) {
        let (player, peer) = self.join(id, &[(17, cart_scroll())]);
        let mut pet = cart(3);
        for &(slot, item) in cargo {
            pet.bag.set(slot, Some(item));
        }
        pet.bag.take_changes();
        self.app.world_mut().entity_mut(player).insert((
            PetKeeper::new([pet]),
            ActiveStatusEffects::default(),
            AgentStateQueue::default(),
            DamageReceiver::default(),
        ));
        dress_for_test(self.app.world_mut(), player, kind);
        self.lead(player);
        assert!(self.cart(player).is_some());
        self.app.update();
        sent(&peer);
        (player, peer)
    }

    fn body(&mut self, owner: Entity) -> Option<EntityReference> {
        let mut bodies = self.app.world_mut().query::<(Entity, &GameEntity, &Cart)>();
        let bodies: Vec<_> = bodies.iter(self.app.world()).filter(|(.., cart)| cart.owner == owner).collect();
        assert!(bodies.len() <= 1);
        bodies.first().map(|(entity, object, _)| EntityReference(*entity, **object))
    }

    fn may_attack(&mut self, source: Entity, target: Entity) -> bool {
        self.app.world_mut().run_system_once(move |fighters: Fighters| fighters.allowed(source, target)).unwrap()
    }

    fn strike(&mut self, source: Entity, owner: Entity, amount: u32) {
        let target = self.body(owner).unwrap();
        let source = EntityReference(source, *self.app.world().get::<GameEntity>(source).unwrap());
        let skill = crate::game::status::tests::dummy_skill(silkroad_data::skilldata::SkillType::Action, vec![]);
        let hit = DamageHitInstance { amount, is_crit: false, is_blocked: false, is_knockdown: false, is_knockback: false };
        self.app.world_mut().write_message(DamageReceiveEvent {
            primary: target,
            source,
            target,
            attack: SkillDefinition { origin: DamageOrigin::Direct, skill: Box::leak(Box::new(skill)), instance: 1, prepared: false },
            hits: vec![hit],
            threat_pct: 100,
        });
        self.app.update();
    }

    fn pending(&self) -> usize {
        self.app.world().resource::<Pending>().0.len()
    }

    pub(super) fn answer(&mut self, outcome: WriteOutcome) {
        let (answer, result) = tokio::sync::oneshot::channel();
        self.app.world_mut().resource_mut::<Pending>().0[0].result = Ticket::Bag(result);
        assert!(answer.send(outcome).is_ok());
        self.app.update();
    }

    /// The goods on the ground, and whether somebody is about to take them.
    fn ground(&mut self) -> Vec<(u32, u16, bool)> {
        let mut drops = self.app.world_mut().query::<&Drop>();
        let mut found: Vec<_> = drops
            .iter(self.app.world())
            .map(|drop| (drop.item.reference.common.ref_id, drop.item.stack_size(), drop.claimed))
            .collect();
        found.sort_unstable();
        found
    }

    fn cargo(&self, player: Entity) -> Vec<(u8, u32, u16)> {
        stacks(self.keeper(player).get(CART).unwrap())
    }

    fn pick_up(&mut self, player: Entity, drop: Entity) {
        self.app.world_mut().entity_mut(player).insert(GoodsWanted(drop));
        self.app.update();
    }

    fn pause(&mut self, seconds: u64) {
        self.app.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs(seconds));
        self.app.update();
    }
}

fn load() -> [(u8, Item); 2] {
    [(0, goods(30, 40)), (2, goods(31, 7))]
}

#[test]
fn transport_stays_on_the_road_and_owner_can_return() {
    let mut game = road(true);
    let (owner, _peer) = game.leader(1, HUNTER, &load());
    let uid = game.cart(owner).unwrap();
    let goods = game.cargo(owner);
    let pets = game.app.world().resource::<Companions>();
    let origin = pets.position(owner, uid).unwrap();
    let x = origin.location().0.x;
    let edge = place(x + 1000.0);
    let beyond = place(x + 1010.0);
    assert!(pets.tether_limit(owner, &origin, edge.location()).is_none());
    assert_eq!(pets.tether_limit(owner, &edge, beyond.location()).unwrap().0, edge.location().0);
    assert!(pets.tether_limit(owner, &beyond, edge.location()).is_none());
    assert!(pets.tether_limit(owner, &place(x + 1050.0), beyond.location()).is_none());
    let diagonal = origin.location() + cgmath::Vector2::new(720.0, 960.0);
    assert_eq!(pets.tether_limit(owner, &origin, diagonal).unwrap().0 - origin.location().0,
        cgmath::Vector2::new(600.0, 800.0));
    game.app.world_mut().run_system_once(move |pets: super::PetDefence| {
        assert!(!pets.charge_in_range(owner, &edge, beyond.location()));
        assert!(pets.charge_in_range(owner, &edge, origin.location()));
    }).unwrap();
    game.app.world_mut().entity_mut(owner).insert(edge);
    game.app.update();
    game.app.update();
    assert_eq!(game.cart(owner), Some(uid));
    assert_eq!(game.cargo(owner), goods);
    let cart = game.app.world().resource::<Companions>().position(owner, uid).unwrap();
    assert!(super::world::apart(&cart, &edge) > 700.0);
    game.pause(1);
    let pets = game.app.world().resource::<Companions>();
    let walking = pets.position(owner, uid).unwrap();
    assert!(super::world::apart(&walking, &edge) < super::world::apart(&cart, &edge));
    assert!(super::world::apart(&walking, &edge) > 700.0);
    assert!(pets.tether_limit(owner, &edge, beyond.location()).is_none());
}

#[test]
fn walking_and_running_stop_at_transport_boundary_and_reset_prediction() {
    use crate::agent::component::{Agent, MovementState};
    use crate::agent::state::{Idle, MovementTarget, Moving, StateTransitionEvent};
    use crate::comp::pos::Position;
    use silkroad_game_base::Heading;

    let mut game = road(true);
    let (owner, _peer) = game.leader(1, HUNTER, &load());
    let uid = game.cart(owner).unwrap();
    game.app.add_message::<StateTransitionEvent>();
    let world = game.app.world_mut();
    let start = world.resource::<Companions>().position(owner, uid).unwrap().location().0.x;
    world.resource_mut::<Time>().advance_by(Duration::from_secs(1));
    for (speed, target) in [
        (MovementState::default_player(), MovementTarget::Location(place(start + 1100.0).position())),
        (MovementState::default_monster(), MovementTarget::Direction(Heading(0.0))),
    ] {
        world.entity_mut(owner).remove::<Idle>().insert((
            place(start + 995.0), Agent::default(), speed, Moving::new(target),
        ));
        world.run_system_once(crate::agent::system::movement).unwrap();
        assert_eq!(world.get::<Position>(owner).unwrap().location().0.x, start + 1000.0);
        assert!(world.get::<Position>(owner).unwrap().needs_correction());
        assert!(world.get::<Moving>(owner).is_none());
        assert!(world.get::<Idle>(owner).is_some());
    }
    world.entity_mut(owner).remove::<Idle>().insert(Moving::new(
        MovementTarget::Location(place(start + 990.0).position()),
    ));
    world.run_system_once(crate::agent::system::movement).unwrap();
    assert_eq!(world.get::<Position>(owner).unwrap().location().0.x, start + 990.0);
}

#[test]
fn town_stops_only_the_thief_transport_with_or_without_goods() {
    use crate::agent::component::{Agent, MovementState};
    use crate::agent::state::{Idle, MovementTarget, Moving, StateTransitionEvent};
    use silkroad_game_base::LocalLocation;
    use cgmath::Vector2;

    let edge = LocalLocation(24999u16.into(), Vector2::new(0.0, 500.0)).to_global();
    let road_side = place(0.0).beside((edge + Vector2::new(-1.0, 0.0)).with_y(0.0), place(0.0).rotation());
    let town = edge + Vector2::new(100.0, 0.0);
    assert!(!crate::world::monster_data::is_town(road_side.location().region()));
    for (kind, loaded, blocked) in [(THIEF, true, true), (THIEF, false, true), (HUNTER, true, false)] {
        let mut game = road(true);
        let cargo = load();
        // The empty mesh used by combat tests rejects every cross-region step.
        game.app.insert_resource(Navmesh::flat_for_test(town.region()));
        let (owner, _peer) = game.leader(1, kind, if loaded { &cargo } else { &[] });
        game.app.add_message::<StateTransitionEvent>();
        let world = game.app.world_mut();
        world.resource_mut::<Time>().advance_by(Duration::from_secs(1));
        {
            let mut pets = world.resource_mut::<Companions>();
            let cart = pets.get_mut(owner, Kind::Transport).unwrap();
            cart.position = road_side;
            cart.destination = Some(town.with_y(0.0));
            assert_eq!(pets.town_blocked(owner, &road_side, town), blocked);
            assert!(pets.tether_limit(owner, &road_side, town).is_none());
            let far = edge + Vector2::new(1100.0, 0.0);
            assert!(pets.tether_limit(owner, &road_side, far).is_some());
        }
        world.entity_mut(owner).remove::<Idle>().insert((
            road_side, Agent::default(), MovementState::default_player(),
            Moving::new(MovementTarget::Location(town.with_y(0.0))),
        ));
        world.run_system_once(crate::agent::system::movement).unwrap();
        let position = world.get::<crate::comp::pos::Position>(owner).unwrap();
        assert_eq!(position.location().region(), town.region());
        game.app.update();
        let mut pets = game.app.world_mut().resource_mut::<Companions>();
        let cart = pets.get_mut(owner, Kind::Transport).unwrap();
        if blocked {
            assert_eq!(cart.position.location().0, road_side.location().0);
            assert!(cart.destination.is_none());
        } else {
            assert!(cart.destination.is_some() || cart.position.location().region() == town.region());
        }
    }
}

#[test]
fn thief_cart_follows_to_the_gate_then_rejoins_on_the_road() {
    use cgmath::Vector2;
    let edge = silkroad_game_base::LocalLocation(24999u16.into(), Vector2::new(0.0, 500.0)).to_global();
    let at = |x| place(0.0).beside((edge + Vector2::new(x, 0.0)).with_y(0.0), place(0.0).rotation());
    let mut game = road(true);
    let (owner, _peer) = game.leader(1, THIEF, &[]);
    let vehicle = game.cart(owner).unwrap();
    game.app.world_mut().resource_mut::<Companions>().get_mut(owner, Kind::Transport).unwrap().position = at(-180.);
    game.app.world_mut().entity_mut(owner).insert(at(250.));
    game.pause(1);
    game.pause(15);
    let position = || game.app.world().resource::<Companions>().position(owner, vehicle).unwrap();
    assert_eq!(position().location().region(), at(-1.).location().region());
    assert!(world::apart(&position(), &at(-2.)) < 1.);
    game.app.world_mut().entity_mut(owner).insert(at(-200.));
    game.pause(1);
    game.pause(15);
    let pos = game.app.world().resource::<Companions>().position(owner, vehicle).unwrap();
    assert!(world::apart(&pos, &at(-200.)) < 50.);
}

#[cfg(feature = "riding-horses")]
#[test]
fn town_dismounts_thief_for_both_viewers_and_continues_the_same_click() {
    use crate::agent::component::{Agent, MovementState};
    use crate::agent::state::{Idle, MovementTarget, Moving, StateTransitionEvent};
    use crate::comp::{pos::Position, visibility::Visibility};
    use crate::game::mounts::{install as install_rides, Rides};
    use silkroad_protocol::{mounts::{RideRequest, RideResponse}, movement::{PlayerMovementRequest, PlayerMovementResponse}};
    use cgmath::Vector2;
    let edge = silkroad_game_base::LocalLocation(24999u16.into(), Vector2::new(0.0, 500.0)).to_global();
    let start = place(0.).beside((edge + Vector2::new(-1., 0.)).with_y(0.), place(0.).rotation());
    let goal = (edge + Vector2::new(20., 0.)).with_y(0.);
    for loaded in [false, true] {
        let mut game = road(true);
        game.app.add_message::<StateTransitionEvent>().add_message::<PlayerInputEvent<PlayerMovementRequest>>()
            .insert_resource(Navmesh::flat_for_test(goal.to_location().region()));
        install_rides(&mut game.app);
        crate::sync::install_movement_sync(&mut game.app);
        game.app.configure_sets(PostUpdate, crate::sync::SynchronizationStage::Distribution.before(crate::sync::synchronize_updates));
        let goods = load();
        let (owner, first) = game.leader(1, THIEF, if loaded { &goods } else { &[] });
        let (other, second) = game.join(2, &[]);
        let vehicle = game.cart(owner).unwrap();
        let cargo = game.cargo(owner);
        let rider = *game.app.world().get::<GameEntity>(owner).unwrap();
        let w = game.app.world_mut();
        let observer = *w.get::<GameEntity>(other).unwrap();
        w.get_mut::<Visibility>(owner).unwrap().entities_in_radius.insert(EntityReference(other, observer));
        w.get_mut::<Visibility>(other).unwrap().entities_in_radius.insert(EntityReference(owner, rider));
        w.entity_mut(owner).insert(start);
        w.resource_mut::<Companions>().get_mut(owner, Kind::Transport).unwrap().position = start;
        let mount = || RideRequest { vehicle, mounted: true };
        game.send(owner, mount());
        assert!(game.app.world().resource::<Rides>().on_transport(owner));
        sent(&first);
        sent(&second);
        let w = game.app.world_mut();
        w.resource_mut::<Time>().advance_by(Duration::from_secs(1));
        w.entity_mut(owner).remove::<Idle>().insert((
            Agent::default(), MovementState::default_player(), Moving::new(MovementTarget::Location(goal)),
        ));
        w.run_system_once(crate::agent::system::movement).unwrap();
        assert!(w.get::<Position>(owner).unwrap().stopped_at_town());
        assert!(w.get::<Moving>(owner).is_some());
        game.app.update();
        for peer in [&first, &second] {
            let packets: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
                let packet = match packet.into_packet::<PlayerMovementResponse>() {
                    Ok(p) if p.player_id == vehicle => return Some("stop"),
                    Ok(p) if p.player_id == rider.unique_id => {
                        assert!(matches!(p.destination, silkroad_protocol::movement::MovementDestination::Location {
                            region: 24999, x: 20, z: 500, ..
                        }));
                        return Some("walk");
                    }
                    Ok(_) => return None,
                    Err(packet) => packet,
                };
                match packet.into_packet::<RideResponse>() {
                    Ok(RideResponse::Success { mounted: false, vehicle: id, .. }) if id == vehicle => Some("unlink"),
                    _ => None,
                }
            }).collect();
            assert_eq!(packets, ["stop", "unlink", "walk"]);
        }
        let w = game.app.world_mut();
        assert!(!w.resource::<Rides>().mounted(owner));
        w.run_system_once(crate::agent::system::movement).unwrap();
        assert_eq!(w.get::<Position>(owner).unwrap().location().region(), goal.to_location().region());
        game.send(owner, mount());
        assert!(!game.app.world().resource::<Rides>().mounted(owner));
        let cart = game.app.world().resource::<Companions>().position(owner, vehicle).unwrap();
        assert_eq!(cart.location().region(), start.location().region());
        assert_eq!(game.cargo(owner), cargo);
        assert!(game.ground().is_empty());
    }
}

fn named(errors: &[Error]) -> Vec<String> {
    errors.iter().map(|error| format!("{error:?}")).collect()
}

fn failures(peer: &DetachedPeer) -> Vec<String> {
    sent(peer).into_iter().filter_map(|message| if let Sent::Bag(Err(error)) = message { Some(format!("{error:?}")) } else { None }).collect()
}

#[test]
fn only_the_other_side_may_hit_a_transport_and_only_outside_towns() {
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    let (partner, _p) = game.leader(3, HUNTER, &[]);
    let (civilian, _c) = game.join(4, &[]);
    let (cart, stolen) = (game.body(hunter).unwrap().0, game.body(thief).unwrap().0);
    assert!(game.may_attack(thief, cart) && game.may_attack(thief, hunter));
    assert!(game.may_attack(hunter, stolen) && game.may_attack(partner, stolen));
    for (source, target) in [(hunter, cart), (partner, cart), (civilian, cart), (thief, stolen), (civilian, hunter), (partner, hunter)] {
        assert!(!game.may_attack(source, target));
    }
    // Monsters leave transports alone, and pets of other fights do not matter.
    let beast = game.app.world_mut().spawn_empty().id();
    assert!(!game.may_attack(beast, cart));
    let raider = game.app.world_mut().spawn(super::ambush::Raider { owner: hunter, cart }).id();
    assert!(game.may_attack(raider, cart) && game.may_attack(raider, hunter));
    for target in [stolen, thief, partner, civilian] {
        assert!(!game.may_attack(raider, target));
    }
    // Free PvP and other contests do not open a transport.
    for (index, player) in [hunter, civilian].into_iter().enumerate() {
        game.app.world_mut().entity_mut(player).insert(FreePvp::in_team(index as u8 + 1));
        let entry = Side { kind: ContestKind::GuildWar, id: 1, side: index as u64 };
        game.app.world_mut().get_mut::<Contests>(player).unwrap().join(entry);
    }
    assert!(game.may_attack(civilian, hunter) && !game.may_attack(civilian, cart));
    // A town protects the transport, its owner and the attacker.
    let town = silkroad_game_base::LocalPosition(25000.into(), cgmath::Vector3::new(500., 0., 500.)).to_global();
    let town = crate::comp::pos::Position::new(town, silkroad_game_base::Heading(0.));
    let old = game.app.world_mut().entity_mut(thief).insert(town).id();
    assert!(!game.may_attack(old, cart));
    game.app.world_mut().entity_mut(thief).insert(place(1000.0));
    game.app.world_mut().get_mut::<Cart>(cart).unwrap().in_town = true;
    assert!(!game.may_attack(thief, cart));
    assert!(!game.may_attack(raider, cart) && !game.may_attack(raider, hunter));
    game.app.world_mut().get_mut::<Cart>(cart).unwrap().in_town = false;
    // Without the outfit nobody takes part any more.
    game.app.world_mut().entity_mut(thief).insert(main_bag(&[]));
    game.app.update();
    assert!(!game.may_attack(thief, cart) && !game.may_attack(thief, hunter));
}

#[test]
fn safe_mode_protects_a_job_quest_but_no_goods() {
    let mut game = road(true);
    let (trader, _h) = game.leader(1, HUNTER, &load());
    let (walker, _w) = game.leader(2, HUNTER, &[]);
    let (thief, _t) = game.leader(3, THIEF, &[]);
    let journal = |state, safe_mode| {
        let mut quest = silkroad_agent_persistence::StoredQuest::new(815, state);
        quest.safe_mode = safe_mode;
        crate::game::quest::QuestJournal::for_test(quest)
    };
    use silkroad_agent_persistence::QuestState::{Completed, Hunting, Ready};
    for (state, safe_mode, open) in [
        (Hunting, false, true), (Hunting, true, false), (Ready, true, false), (Completed, true, true),
    ] {
        for player in [trader, walker] {
            game.app.world_mut().entity_mut(player).insert(journal(state, safe_mode));
        }
        game.app.update();
        assert_eq!(game.may_attack(thief, walker), open, "{state:?} {safe_mode}");
        // The player in Safe Mode cannot attack either.
        assert_eq!(game.may_attack(walker, thief), open, "{state:?} {safe_mode}");
        let cart = game.body(trader).unwrap().0;
        assert!(game.may_attack(thief, trader) && game.may_attack(thief, cart), "goods are never safe");
    }
}

#[test]
fn without_the_switch_no_transport_can_be_hit() {
    let mut game = road(false);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    assert!(game.body(hunter).is_none());
    assert!(!game.may_attack(thief, hunter));
}

#[test]
fn a_destroyed_transport_drops_its_goods_once_and_only_after_the_store() {
    let mut game = road(true);
    let (hunter, peer) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 40);
    let bars: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet::<EntityBarsUpdate>().ok()).collect();
    assert!(matches!(bars[..], [EntityBarsUpdate { updates: EntityBarUpdates::HP { amount: 60 }, .. }]));
    let uid = game.cart(hunter).unwrap();
    // It cannot be sent away in a fight.
    game.send(hunter, PetReleaseRequest { pet: uid });
    assert_eq!(game.cart(hunter), Some(uid));

    game.strike(thief, hunter, 1_000);
    assert!(game.body(hunter).is_none());
    game.app.update();
    assert_eq!((game.pending(), game.ground()), (1, vec![]), "nothing falls before the store");
    game.app.update();
    assert_eq!(game.pending(), 1, "one write");
    game.answer(WriteOutcome::Stored);
    game.app.update();
    assert_eq!(game.ground(), [(30, 40, false), (31, 7, false)]);
    let mut drops = game.app.world_mut().query::<&Drop>();
    assert!(drops.iter(game.app.world()).all(|drop| drop.trader.as_deref() == Some("Al") && drop.owner.is_none()));
    assert!(game.cargo(hunter).is_empty() && game.cart(hunter).is_none());
    assert!(!game.keeper(hunter).locked && !game.keeper(hunter).leads_transport());
    game.pause(60);
    assert_eq!((game.pending(), game.ground().len()), (0, 2), "never twice");
    // The scroll still works, and the new transport is whole and empty.
    game.lead(hunter);
    game.app.update();
    let body = game.body(hunter).unwrap().0;
    assert_eq!(game.app.world().get::<Health>(body).unwrap().current_health, 100);
}

#[test]
fn a_replacement_skill_transport_salvages_the_wreck_once() {
    let mut game = road(true);
    let (hunter, peer) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 1_000);
    game.app.update();
    game.answer(WriteOutcome::Stored);
    game.app.update();
    let mut replacement = cart(28);
    replacement.id = summons::CALLED;
    replacement.scroll_ref = 0;
    let world = game.app.world_mut();
    let actor = *world.get::<GameEntity>(hunter).unwrap();
    world.resource_scope(|world, mut companions: Mut<Companions>| {
        assert!(companions.summon(hunter, actor, place(1000.0), &replacement, &mut world.resource_mut::<crate::ext::EntityIdPool>()));
    });
    world.get_mut::<PetKeeper>(hunter).unwrap().put(replacement);
    let drop = world.query::<(Entity, &Drop)>().iter(world)
        .find(|(_, drop)| drop.item.stack_size() == 40).unwrap().0;
    game.app.update();
    let uid = game.app.world().resource::<Companions>().shown_pet(hunter, summons::CALLED).unwrap();
    game.app.world_mut().get_mut::<PetKeeper>(hunter).unwrap().target_trade = true;
    game.pick_up(hunter, drop);
    assert_eq!(game.pending(), 0);
    game.app.world_mut().get_mut::<PetKeeper>(hunter).unwrap().target_trade = false;
    game.pick_up(hunter, drop);
    assert_eq!(game.pending(), 1);
    game.answer(WriteOutcome::Stored);
    assert_eq!(game.ground(), [(31, 7, false)]);
    assert!(sent(&peer).iter().any(|p| matches!(p, Sent::Bag(Ok(Reply::PetPickup { pet, .. })) if *pet == uid)));
    game.pick_up(hunter, drop);
    assert_eq!(game.pending(), 0);
    game.send(hunter, PetReleaseRequest { pet: uid });
    game.answer(WriteOutcome::Stored);
    assert!(!game.keeper(hunter).leads_transport());
    assert!(game.keeper(hunter).get(summons::CALLED).is_none());
    assert_eq!(game.ground(), [(30, 40, false), (31, 7, false)]);
    assert!(game.cargo(hunter).is_empty());
}

#[test]
fn an_empty_transport_just_leaves() {
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &[]);
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 1_000);
    game.app.update();
    assert!(game.pending() == 0 && game.cart(hunter).is_none() && game.ground().is_empty());
}

#[test]
fn a_calm_transport_can_be_sent_away_again() {
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 1);
    game.pause(30);
    let uid = game.cart(hunter).unwrap();
    game.send(hunter, PetReleaseRequest { pet: uid });
    game.send(hunter, PetReleaseRequest { pet: uid });
    assert_eq!(game.pending(), 1);
    assert!(game.ground().is_empty());
    game.answer(WriteOutcome::Rejected);
    assert_eq!(game.cart(hunter), Some(uid));
    assert_eq!(game.cargo(hunter).len(), 2);
    assert!(game.ground().is_empty());
    game.send(hunter, PetReleaseRequest { pet: uid });
    game.answer(WriteOutcome::Stored);
    game.app.update();
    assert!(game.cart(hunter).is_none() && game.body(hunter).is_none());
    assert!(game.cargo(hunter).is_empty());
    assert_eq!(game.ground(), [(30, 40, false), (31, 7, false)]);
}

#[test]
fn a_loss_that_is_not_stored_drops_nothing() {
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 1_000);
    game.app.update();
    game.answer(WriteOutcome::Rejected);
    assert_eq!((game.ground(), game.cargo(hunter).len(), game.pending()), (vec![], 2, 0));
    // Tried again after a pause. This time the answer is lost.
    game.pause(3);
    assert_eq!(game.pending(), 1);
    game.answer(WriteOutcome::Uncertain);
    game.app.update();
    assert!(game.ground().is_empty() && game.pending() == 0);
    assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
    assert!(game.keeper(hunter).locked, "nothing more happens to these goods in this session");
}

#[test]
#[ignore = "requires local migrated PostgreSQL and Media.pk2"]
fn logout_drops_only_committed_transport_stacks_once() {
    use crate::{ext::DbPool, world::WorldData};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
    let mut game = road(true);
    let runtime = game.runtime.clone();
    let pool = runtime.block_on(async {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(1)
            .connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await.unwrap();
        sqlx::raw_sql(
            "CREATE TEMP TABLE character_pets (LIKE public.character_pets INCLUDING ALL);
             CREATE TEMP TABLE character_pet_items (LIKE public.character_pet_items INCLUDING ALL);
             SET search_path = pg_temp, pg_catalog;"
        ).execute(&pool).await.unwrap();
        let mut pet = cart(3);
        pet.bag.set(0, Some(goods(43102, 7)));
        pet.bag.set(2, Some(goods(43103, 40)));
        let mut tx = pool.begin().await.unwrap();
        store::PetWrite::of(1, &mut pet).apply(&mut tx).await.unwrap();
        tx.commit().await.unwrap();
        assert!(store::unload(&pool, 2, CART).await.unwrap().is_empty());
        pool
    });
    game.app.insert_resource::<DbPool>(pool.clone().into()).add_systems(Last, crate::net::despawn_disconnected);
    // A partial sale has committed but its reply has not reached the world.
    let (owner, _peer) = game.leader(1, HUNTER, &[(0, goods(43102, 20)), (2, goods(43103, 40))]);
    for _ in 0..2 {
        game.app.world_mut().write_message(ClientDisconnectedEvent(owner));
    }
    game.app.update();
    assert!(game.app.world().get_entity(owner).is_err());
    for _ in 0..200 {
        game.app.update();
        if !game.ground().is_empty() { break; }
        std::thread::sleep(Duration::from_millis(10));
    }
    game.app.update();
    assert_eq!(game.cart(owner), None);
    assert_eq!(game.ground(), [(43102, 7, false), (43103, 40, false)]);
    runtime.block_on(async {
        let state: (bool, i64) = sqlx::query_as(
            "SELECT summoned, (SELECT count(*) FROM character_pet_items) FROM character_pets"
        ).fetch_one(&pool).await.unwrap();
        assert_eq!(state, (false, 0));
        assert!(store::unload(&pool, 1, CART).await.unwrap().is_empty());
    });

    // Pick up a real stack with a Thief's skill cart, kill it, then recover
    // and release the goods. Exercise the real writes, without mock answers.
    let (thief, _t) = game.join(2, &[]);
    let (hunter, _h) = game.join(3, &[]);
    dress_for_test(game.app.world_mut(), thief, THIEF);
    dress_for_test(game.app.world_mut(), hunter, HUNTER);
    for player in [hunter, thief] {
        game.app.world_mut().entity_mut(player).insert((
            ActiveStatusEffects::default(), AgentStateQueue::default(), DamageReceiver::default(),
        ));
    }
    let summon = |game: &mut Game| {
        let pet = Pet::new(summons::CALLED, 0, Kind::Transport, WorldData::characters().find_id(35755).unwrap(), i64::MAX);
        let world = game.app.world_mut();
        let actor = *world.get::<GameEntity>(thief).unwrap();
        world.resource_scope(|world, mut companions: Mut<Companions>| {
            assert!(companions.summon(thief, actor, place(1000.0), &pet, &mut world.resource_mut::<crate::ext::EntityIdPool>()));
        });
        world.entity_mut(thief).insert((PetKeeper::new([pet]), ActiveStatusEffects::default()));
        game.app.update();
        game.app.update();
    };
    let settle = |game: &mut Game| {
        for _ in 0..200 {
            game.app.update();
            if game.pending() == 0 { return; }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("cargo store did not settle");
    };
    for manual in [false, true] {
        summon(&mut game);
        let world = game.app.world_mut();
        let drop = world.query::<(Entity, &Drop)>().iter(world)
            .find(|(_, drop)| drop.item.stack_size() == 40).unwrap().0;
        game.pick_up(thief, drop);
        settle(&mut game);
        assert_eq!(game.ground(), [(43102, 7, false)]);
        assert_eq!(game.keeper(thief).get(summons::CALLED).unwrap().bag.get(0).unwrap().stack_size(), 40);
        if manual {
            let pet = game.app.world().resource::<Companions>().shown_pet(thief, summons::CALLED).unwrap();
            game.send(thief, PetReleaseRequest { pet });
        } else {
            let body = game.body(thief).unwrap();
            assert!(game.may_attack(hunter, body.0));
            game.strike(hunter, thief, 100_000);
            assert!(game.body(thief).is_none(), "lethal hit");
            game.app.update();
        }
        assert!(game.pending() > 0 || !game.keeper(thief).leads_transport(), "loss was queued, manual={manual}");
        settle(&mut game);
        game.app.update();
        assert!(!game.keeper(thief).leads_transport(), "transport ended, manual={manual}");
        assert_eq!(game.ground(), [(43102, 7, false), (43103, 40, false)], "manual={manual}");
        let world = game.app.world_mut();
        assert!(world.query::<&Drop>().iter(world).all(|drop| drop.item.variance == Some(1)));
    }
    runtime.block_on(async {
        assert_eq!(sqlx::query_scalar::<_, i64>("SELECT count(*) FROM character_pet_items").fetch_one(&pool).await.unwrap(), 0);
        pool.close().await;
    });
}

#[test]
fn a_logout_leaves_the_goods_in_exactly_one_place() {
    // Before the loss was sent to the database: nothing was lost.
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 1_000);
    game.app.world_mut().despawn(hunter);
    game.app.update();
    game.pause(5);
    assert!(game.pending() == 0 && game.ground().is_empty() && game.body(hunter).is_none());

    // After that: the stored bag is empty, so the goods appear without an owner.
    for (outcome, dropped) in [(WriteOutcome::Stored, 2), (WriteOutcome::Rejected, 0), (WriteOutcome::Uncertain, 0)] {
        let mut game = road(true);
        let (hunter, _h) = game.leader(1, HUNTER, &load());
        let (thief, _t) = game.leader(2, THIEF, &[]);
        game.strike(thief, hunter, 1_000);
        game.app.update();
        game.app.world_mut().despawn(hunter);
        game.answer(outcome);
        game.app.update();
        assert_eq!((game.pending(), game.ground().len()), (0, dropped));
    }
}

fn drop_goods(game: &mut Game, amount: u16) -> Entity {
    game.drop_item(8_000, 1_010.0, goods(30, amount), None)
}

#[test]
fn only_purchaser_or_thief_can_recover_cargo_even_after_a_second_loss() {
    let mut game = road(true);
    let (buyer, _a) = game.leader(1, HUNTER, &[]);
    let (other, peer) = game.leader(2, HUNTER, &[]);
    let (thief, _b) = game.leader(3, THIEF, &[]);
    let cargo = raid::cargo_drop(goods(30, 12), &place(1000.0), "Seller", 1);
    let drop = game.drop_item(8000, 1010.0, cargo.item, None);
    game.pick_up(other, drop);
    assert_eq!(failures(&peer), named(&[Error::CannotBePicked]));
    assert_eq!(game.ground(), [(30, 12, false)]);
    assert_eq!(game.pending(), 0);
    game.pick_up(thief, drop);
    game.answer(WriteOutcome::Stored);
    assert!(game.ground().is_empty());
    game.strike(buyer, thief, 1_000);
    game.app.update();
    game.answer(WriteOutcome::Stored);
    game.app.update();
    assert_eq!(game.ground(), [(30, 12, false)]);
    let world = game.app.world_mut();
    let (drop, cargo) = world.query::<(Entity, &Drop)>().single(world).unwrap();
    assert_eq!(cargo.item.variance, Some(1));
    game.pick_up(buyer, drop);
    game.answer(WriteOutcome::Stored);
    assert_eq!(game.cargo(buyer), [(0, 30, 12)]);
    assert!(game.ground().is_empty());
}

#[test]
fn two_players_cannot_take_the_same_goods() {
    let mut game = road(true);
    let (thief, peer) = game.leader(1, THIEF, &[(0, goods(30, 30))]);
    let (rival, rival_peer) = game.leader(2, THIEF, &[]);
    let drop = drop_goods(&mut game, 15);
    game.app.world_mut().entity_mut(rival).insert(GoodsWanted(drop));
    game.pick_up(thief, drop);
    assert_eq!((game.pending(), game.ground()), (1, vec![(30, 15, true)]));
    let refused = [failures(&peer), failures(&rival_peer)];
    assert_eq!(refused.iter().flatten().count(), 1);
    let (winner, loser, peer) = if refused[0].is_empty() { (thief, rival, &peer) } else { (rival, thief, &rival_peer) };
    let before = game.cargo(loser);
    game.pick_up(loser, drop);
    assert_eq!(game.pending(), 1, "claimed goods stay claimed");
    game.answer(WriteOutcome::Stored);
    assert!(game.ground().is_empty());
    assert_eq!(game.cargo(loser), before);
    let total: u16 = [thief, rival].iter().flat_map(|&player| game.cargo(player)).map(|(_, _, amount)| amount).sum();
    assert_eq!(total, 45);
    let picked = sent(peer).into_iter().filter(|message| matches!(message, Sent::Bag(Ok(Reply::PetPickup { .. })))).count();
    assert_eq!(picked, game.cargo(winner).len(), "every changed slot is told");
    game.pick_up(loser, drop);
    assert_eq!(game.pending(), 0);
}

#[test]
fn goods_that_were_not_stored_go_back_or_vanish_but_never_double() {
    for (outcome, stays) in [(WriteOutcome::Rejected, true), (WriteOutcome::Uncertain, false), (WriteOutcome::Stored, false)] {
        for logout in [false, true] {
            let mut game = road(true);
            let (thief, _t) = game.leader(1, THIEF, &[]);
            let drop = drop_goods(&mut game, 15);
            game.pick_up(thief, drop);
            if logout {
                game.app.world_mut().despawn(thief);
            }
            game.answer(outcome);
            assert_eq!(game.ground(), if stays { vec![(30, 15, false)] } else { vec![] }, "{outcome:?} {logout}");
            if !logout {
                assert_eq!(game.cargo(thief).len(), usize::from(outcome == WriteOutcome::Stored));
            }
        }
    }
}

#[test]
fn only_a_present_transport_with_room_takes_goods() {
    let mut game = road(true);
    let (thief, peer) = game.leader(1, THIEF, &[(0, goods(31, 1)), (1, goods(32, 1)), (2, goods(33, 1))]);
    let drop = drop_goods(&mut game, 15);
    game.pick_up(thief, drop);
    assert_eq!(failures(&peer), named(&[Error::CompanionBagFull]));
    let far = game.drop_item(8_001, 1_900.0, goods(31, 1), None);
    game.pick_up(thief, far);
    assert_eq!(failures(&peer), named(&[Error::TransportTooFar]));
    let potion = game.drop_item(8_002, 1_010.0, item(12, TypeId(3, 3, 1, 1), 1), None);
    game.pick_up(thief, potion);
    assert_eq!(failures(&peer), named(&[Error::CannotBePicked]));
    game.app.world_mut().get_mut::<Health>(thief).unwrap().current_health = 0;
    game.pick_up(thief, drop);
    assert_eq!(failures(&peer), named(&[Error::Busy]));
    let (walker, peer) = game.join(2, &[]);
    dress_for_test(game.app.world_mut(), walker, THIEF);
    game.pick_up(walker, drop);
    assert_eq!(failures(&peer), named(&[Error::NoTransport]));
    assert_eq!((game.pending(), game.ground().iter().filter(|drop| drop.2).count()), (0, 0));
}

impl Game {
    fn merchant(&mut self, reference: u32, customer: Entity) {
        let npc = NPC { raw_heading: 0, menu: NpcMenu::Shop, option_mask: u64::MAX, travel: None };
        let object = GameEntity { ref_id: reference, unique_id: SHOP };
        let npc = self.app.world_mut().spawn((npc, object, place(1000.0))).id();
        self.app.world_mut().resource_mut::<EntityLookup>().add_entity(SHOP, npc);
        // This fixture opens a cart catalog, as requested by .jobshops on.
        self.app.world_mut().get_mut::<Career>(customer).unwrap().classic_shops = true;
        self.app.world_mut().entity_mut(customer).insert((OpenShop(npc), Target::for_test(npc)));
    }

    fn sell(&mut self, player: Entity, slot: u8, amount: u16) {
        let pet = self.cart(player).unwrap_or(1);
        let data = Operation::SellCargo { pet, slot, amount, npc_unique_id: SHOP };
        self.send(player, InventoryOperation { data });
    }

    fn gold(&self, player: Entity) -> u64 {
        self.app.world().get::<GoldPouch>(player).unwrap().amount()
    }
}

fn purchase(pet: u32, tab: u8, slot: u8) -> InventoryOperation {
    InventoryOperation { data: Operation::BuyCargo { pet, tab, slot, amount: 1, npc_unique_id: SHOP } }
}

#[test]
fn only_a_zero_id_purchase_can_select_the_owners_transport_implicitly() {
    let mut game = road(true);
    let (other, _other_peer) = game.leader(1, HUNTER, &[]);
    let (buyer, peer) = game.join(2, &[]);
    game.send(buyer, purchase(0, 0, 0));
    assert_eq!(failures(&peer), named(&[Error::NoTransport]));

    let (buyer, peer) = game.leader(3, HUNTER, &[]);
    game.merchant(robbery::BUYER_OF_STOLEN_GOODS, buyer);
    for id in [game.cart(other).unwrap(), u32::MAX] {
        game.send(buyer, purchase(id, 0, 0));
        assert_eq!(failures(&peer), named(&[Error::NoTransport]));
    }
    // Both forms reach the same shop eligibility check.
    for id in [0, game.cart(buyer).unwrap()] {
        game.send(buyer, purchase(id, 0, 0));
        assert_eq!(failures(&peer), named(&[Error::NoTradeGoodsDealer]));
    }
    let data = Operation::SellCargo { pet: 0, slot: 0, amount: 1, npc_unique_id: SHOP };
    game.send(buyer, InventoryOperation { data });
    assert_eq!(failures(&peer), named(&[Error::NoTransport]));
    assert_eq!(game.pending(), 0);
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn jangan_specialty_shop_takes_both_job_skills_without_chat_toggle() {
    use crate::world::{WorldData, BLOWFISH_KEY};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let (tab, slot, item) = (0..16).flat_map(|tab| (0..100).map(move |slot| (tab, slot)))
        .find_map(|(tab, slot)| WorldData::get_npc_shop_item(42907, tab, slot).map(|offer| (tab, slot, offer.item_id)))
        .unwrap();
    for model in [35752, 35755] {
        let mut game = road(true);
        let (buyer, peer) = game.join(1, &[]);
        dress_for_test(game.app.world_mut(), buyer, HUNTER);
        let pet = Pet::new(summons::CALLED, 0, Kind::Transport, WorldData::characters().find_id(model).unwrap(), i64::MAX);
        let world = game.app.world_mut();
        let actor = *world.get::<GameEntity>(buyer).unwrap();
        world.resource_scope(|world, mut pets: Mut<Companions>| {
            assert!(pets.summon(buyer, actor, place(1000.0), &pet, &mut world.resource_mut::<crate::ext::EntityIdPool>()));
        });
        world.entity_mut(buyer).insert((PetKeeper::new([pet]), GoldPouch::new(50_000)));
        game.app.update();
        game.app.world_mut().run_system_once(crate::game::jobs::show_changed_dress).unwrap();
        let uid = game.app.world().resource::<Companions>().shown_pet(buyer, summons::CALLED).unwrap();
        let career = game.app.world().get::<Career>(buyer).unwrap();
        assert!(career.shop_enabled(2010) && !career.shop_enabled(35148));
        assert!(!career.classic_shops);
        game.merchant(2010, buyer);
        game.app.world_mut().get_mut::<Career>(buyer).unwrap().classic_shops = false;
        sent(&peer);
        for (request, total) in [(0, 1u16), (uid, 2)] {
            game.send(buyer, purchase(request, tab, slot));
            assert_eq!(game.pending(), 1);
            game.answer(WriteOutcome::Stored);
            assert_eq!(game.gold(buyer), 50_000 - 10_000 * u64::from(total));
            assert_eq!(stacks(game.keeper(buyer).get(summons::CALLED).unwrap()), [(0, item, total)]);
            assert!(sent(&peer).iter().any(|m| matches!(m,
                Sent::Bag(Ok(Reply::BuyCargo { pet, amount, .. })) if *pet == uid && *amount == total
            )));
        }
        game.app.world_mut().get_mut::<PetKeeper>(buyer).unwrap().target_trade = true;
        game.send(buyer, purchase(uid, tab, slot));
        assert_eq!(game.pending(), 0);
        assert_eq!(game.gold(buyer), 30_000);
    }
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn official_cargo_purchase_replies_with_the_summoned_transport_id() {
    use crate::world::{WorldData, BLOWFISH_KEY};
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), BLOWFISH_KEY,
    ).unwrap();
    WorldData::load_data_from(&media).unwrap();
    let (tab, slot) = (0..16).flat_map(|tab| (0..100).map(move |slot| (tab, slot)))
        .find(|&(tab, slot)| WorldData::get_npc_shop_item(42909, tab, slot).is_some_and(|o| o.item_id == 43106))
        .unwrap();
    let mut game = road(true);
    let (buyer, peer) = game.leader(1, HUNTER, &[]);
    let uid = game.cart(buyer).unwrap();
    assert_ne!(uid, 0);
    game.merchant(2059, buyer);
    game.app.world_mut().get_mut::<Career>(buyer).unwrap().classic_shops = false;
    game.send(buyer, purchase(0, tab, slot));
    assert_eq!(failures(&peer), named(&[Error::NoTradeGoodsDealer]));
    assert_eq!(game.pending(), 0);
    game.app.world_mut().get_mut::<Career>(buyer).unwrap().classic_shops = true;
    game.app.world_mut().entity_mut(buyer).insert(GoldPouch::new(50_000));
    game.send(buyer, purchase(0, tab, slot));
    assert_eq!(game.pending(), 1);
    game.send(buyer, purchase(0, tab, slot));
    assert_eq!((game.pending(), failures(&peer)), (1, named(&[Error::Busy])));
    game.answer(WriteOutcome::Rejected);
    assert_eq!(failures(&peer), named(&[Error::Busy]));
    assert_eq!((game.gold(buyer), game.cargo(buyer)), (50_000, vec![]));

    for (request, total) in [(0, 1u16), (uid, 2)] {
        game.send(buyer, purchase(request, tab, slot));
        assert_eq!(game.pending(), 1);
        game.answer(WriteOutcome::Stored);
        assert_eq!(game.gold(buyer), 50_000 - 10_000 * u64::from(total));
        assert_eq!(game.cargo(buyer), [(0, 43106, total)]);
        assert!(sent(&peer).iter().any(|m| matches!(m,
            Sent::Bag(Ok(Reply::BuyCargo { pet, amount, .. })) if *pet == uid && *amount == total
        )));
    }
}

#[test]
fn thieves_sell_to_their_own_buyer_and_nobody_else_does() {
    let mut game = road(true);
    let (thief, peer) = game.leader(1, THIEF, &load());
    game.merchant(robbery::BUYER_OF_STOLEN_GOODS, thief);
    game.sell(thief, 0, 10);
    assert_eq!((game.pending(), game.gold(thief)), (1, 0));
    // A second sale waits for the first.
    game.sell(thief, 0, 40);
    assert_eq!((game.pending(), failures(&peer)), (1, named(&[Error::Busy])));
    game.answer(WriteOutcome::Stored);
    assert_eq!((game.gold(thief), game.cargo(thief)), (50_000, vec![(0, 30, 30), (2, 31, 7)]));
    game.sell(thief, 0, 31);
    assert_eq!(failures(&peer), named(&[Error::InvalidTarget]));
    game.merchant(42_907, thief);
    game.sell(thief, 0, 1);
    assert_eq!(failures(&peer), named(&[Error::NoTradeGoodsDealer]));

    let (hunter, peer) = game.leader(2, HUNTER, &load());
    game.merchant(robbery::BUYER_OF_STOLEN_GOODS, hunter);
    game.sell(hunter, 0, 1);
    assert_eq!((failures(&peer), game.pending()), (named(&[Error::NoTradeGoodsDealer]), 0));
}

#[test]
fn a_transport_that_falls_during_a_sale_loses_only_what_is_left() {
    for (outcome, gold, first) in [(WriteOutcome::Stored, 50_000, 30), (WriteOutcome::Rejected, 0, 40)] {
        let mut game = road(true);
        let (thief, _t) = game.leader(1, THIEF, &load());
        let (hunter, _h) = game.leader(2, HUNTER, &[]);
        game.merchant(robbery::BUYER_OF_STOLEN_GOODS, thief);
        game.sell(thief, 0, 10);
        game.strike(hunter, thief, 1_000);
        game.pause(5);
        assert_eq!((game.pending(), game.ground().len()), (1, 0), "the sale comes first");
        game.answer(outcome);
        assert_eq!((game.gold(thief), game.pending()), (gold, 1));
        // The destroyed transport sells nothing more.
        game.sell(thief, 0, 10);
        assert_eq!(game.pending(), 1);
        game.answer(WriteOutcome::Stored);
        game.app.update();
        assert_eq!(game.ground(), [(30, first, false), (31, 7, false)]);
        assert!(game.cargo(thief).is_empty());
        assert_eq!(game.gold(thief), gold);
        assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 0);
    }
}

#[test]
fn experience_comes_with_the_stored_sale() {
    for outcome in [WriteOutcome::Stored, WriteOutcome::Rejected] {
        let mut game = road(true);
        let (thief, peer) = game.leader(1, THIEF, &load());
        game.merchant(robbery::BUYER_OF_STOLEN_GOODS, thief);
        game.sell(thief, 0, 10);
        sent(&peer);
        let mut pending = game.app.world_mut().resource_mut::<Pending>();
        let super::commands::Effect::Trade { gain, .. } = &mut pending.0[0].effect else { panic!("a sale") };
        assert_eq!(*gain, None, "job_progress is off");
        *gain = Some(Gain { before: (1, 0), after: (3, 4) });
        game.answer(outcome);
        let news: Vec<_> = std::iter::from_fn(|| peer.sent()).filter_map(|packet| packet.into_packet::<JobProgress>().ok()).collect();
        let stored = outcome == WriteOutcome::Stored;
        assert_eq!(news, if stored { vec![JobProgress::new(3, 4)] } else { vec![] });
        assert_eq!(game.app.world().get::<Career>(thief).unwrap().level(), if stored { 3 } else { 1 });
    }
}

#[test]
fn a_transport_out_of_sight_has_no_body_and_keeps_its_wounds() {
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    game.strike(thief, hunter, 40);
    let old = game.body(hunter).unwrap();
    game.app.world_mut().resource_mut::<Companions>().get_mut(hunter, Kind::Transport).unwrap().lost = true;
    game.app.update();
    game.app.update();
    let new = game.body(hunter).unwrap();
    assert!(old.0 != new.0 && old.1.unique_id != new.1.unique_id);
    assert_eq!(game.app.world().get::<Health>(new.0).unwrap().current_health, 60);
    let _: &Pet = game.keeper(hunter).get(CART).unwrap();
}

#[test]
fn a_kit_and_a_hit_on_a_transport_both_count() {
    use super::health::Care;
    let mut game = road(true);
    let (trader, _) = game.leader(1, HUNTER, &[]);
    let (thief, _) = game.leader(2, THIEF, &[]);
    let hp = |game: &mut Game| {
        let mut companions = game.app.world_mut().resource_mut::<Companions>();
        companions.get_mut(trader, Kind::Transport).unwrap().raid.hp
    };
    let full = hp(&mut game);
    assert!(full > 60);
    game.strike(thief, trader, 60);
    game.app.update();
    assert_eq!(hp(&mut game), full - 60);
    // The kit is paid, and before the next frame another hit lands.
    let mut companions = game.app.world_mut().resource_mut::<Companions>();
    companions.get_mut(trader, Kind::Transport).unwrap().treat(Care::Mend(40));
    game.strike(thief, trader, 10);
    game.app.update();
    assert_eq!(hp(&mut game), full - 30);
    let body = game.body(trader).unwrap().0;
    assert_eq!(game.app.world().get::<Health>(body).unwrap().current_health, full - 30);
    // The request of the client takes the same way, with the flags of the item.
    let kit = super::health_tests::remedy(31, TypeId(3, 3, 1, 4), [30, 10, -1, -1], [-1; 4]);
    let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(trader).unwrap();
    let slot = bag_slot(&bag, 40);
    bag.put_item_at(slot, kit).unwrap();
    bag.take_final_slots();
    let uid = game.app.world().resource::<Companions>().shown_pet(trader, CART).unwrap();
    let mut type_id = TypeId(3, 3, 1, 4).to_packed_le_bytes();
    type_id[0] |= 5;
    game.send(trader, ItemUseRequest { slot: 40, type_id, extra: uid.to_le_bytes().to_vec() });
    let pending = &game.app.world().resource::<Pending>().0;
    let gain = 30 + full / 10;
    assert!(matches!(pending[0].effect, Effect::Care { care: Care::Mend(paid), .. } if paid == gain));
    game.answer(WriteOutcome::Stored);
    // The next one works after a second, not as soon as the first is stored.
    game.strike(thief, trader, 50);
    let mut bag = game.app.world_mut().get_mut::<PlayerInventory>(trader).unwrap();
    let _ = bag.put_item_at(slot, kit);
    bag.take_final_slots();
    for (seconds, writes) in [(0, 0), (1, 1)] {
        game.pause(seconds);
        game.send(trader, ItemUseRequest { slot: 40, type_id, extra: uid.to_le_bytes().to_vec() });
        assert_eq!(game.pending(), writes);
    }
}

/// The owner loads while something else keeps the bag busy.
fn sink_while_loading(game: &mut Game, hunter: Entity, thief: Entity) {
    game.app.world_mut().get_mut::<PlayerInventory>(hunter).unwrap().quest_pending = true;
    game.strike(thief, hunter, 1_000);
    for state in [SpawningState::Loading, SpawningState::Finished] {
        game.app.world_mut().get_mut::<Player>(hunter).unwrap().character.state = state;
        game.app.update();
        game.app.update();
    }
    assert!(game.cart(hunter).is_none() && game.pending() == 0, "nobody sees it again");
}

#[test]
fn loading_does_not_save_the_goods_of_a_destroyed_transport() {
    let mut game = road(true);
    let (hunter, _h) = game.leader(1, HUNTER, &load());
    let (thief, _t) = game.leader(2, THIEF, &[]);
    sink_while_loading(&mut game, hunter, thief);
    game.app.world_mut().get_mut::<PlayerInventory>(hunter).unwrap().quest_pending = false;
    game.app.update();
    assert_eq!(game.pending(), 1);
    game.answer(WriteOutcome::Stored);
    game.app.update();
    assert_eq!(game.ground(), [(30, 40, false), (31, 7, false)]);
    let mut companions = game.app.world_mut().resource_mut::<Companions>();
    assert!(companions.get_mut(hunter, Kind::Transport).is_none());
    assert!(!game.keeper(hunter).leads_transport());
}

#[test]
fn a_move_in_a_transport_that_never_returns_ends_the_wait() {
    for (outcome, reloads) in [(WriteOutcome::Stored, 1), (WriteOutcome::Rejected, 0)] {
        let mut game = road(true);
        let (hunter, _h) = game.leader(1, HUNTER, &load());
        let (thief, _t) = game.leader(2, THIEF, &[]);
        let operation = Operation::DepositPetItem { pet: game.cart(hunter).unwrap(), inventory_slot: 18, pet_slot: 2 };
        let pet = game.keeper(hunter).get(CART).unwrap().clone();
        game.app.world_mut().get_mut::<PetKeeper>(hunter).unwrap().locked = true;
        sink_while_loading(&mut game, hunter, thief);
        let (_open, result) = tokio::sync::oneshot::channel();
        game.app.world_mut().resource_mut::<Pending>().0.push(super::commands::Change {
            player: hunter,
            character: 1,
            result: Ticket::Bag(result),
            outcome: None,
            bag: Vec::new().into(),
            pet,
            effect: Effect::Move(operation),
        });
        game.answer(outcome);
        // A refused move changed nothing, so then the loss is stored next.
        assert!(!game.app.world().resource::<Pending>().0.iter().any(|change| matches!(change.effect, Effect::Move(_))));
        assert_eq!(game.app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), reloads);
        assert_eq!(game.keeper(hunter).locked, reloads == 1 || game.pending() == 1);
    }
}

#[test]
#[ignore = "requires local 1.696 Media.pk2"]
fn loaded_cart_kill_pays_only_after_stored_loss() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841",
    ).unwrap();
    crate::game::jobs::load_tables(&media).unwrap();
    for outcome in [WriteOutcome::Stored, WriteOutcome::Rejected, WriteOutcome::Uncertain] {
        let mut game = road(true);
        game.app.world_mut().resource_mut::<GameConfig>().systems.job_progress = true;
        let (hunter, _h) = game.leader(1, HUNTER, &load());
        let (thief, peer) = game.leader(2, THIEF, &[]);
        game.strike(thief, hunter, 1_000);
        game.app.update();
        assert_eq!(game.pending(), 1);
        assert!(game.app.world().get::<PlayerInventory>(thief).unwrap().quest_pending);
        assert_eq!(game.app.world().get::<Career>(thief).unwrap().level(), 1);
        sent(&peer);
        game.answer(outcome);
        game.app.update();
        let news: Vec<_> = std::iter::from_fn(|| peer.sent())
            .filter_map(|packet| packet.into_packet::<JobProgress>().ok()).collect();
        let stored = outcome == WriteOutcome::Stored;
        assert_eq!(news, if stored { vec![JobProgress::new(2, 21)] } else { vec![] });
        assert_eq!(game.ground().len(), if stored { 2 } else { 0 });
    }
}

#[cfg(feature = "riding-horses")]
#[test]
fn dealer_and_thief_must_wait_twenty_seconds_before_boarding_again() {
    use crate::game::mounts::{install as install_rides, Rides};
    use silkroad_protocol::{mounts::{RideRequest, RideResponse}, movement::PlayerMovementRequest};
    let mut game = road(true);
    game.app.add_message::<PlayerInputEvent<PlayerMovementRequest>>()
        .add_systems(Update, crate::game::logout::note_combat);
    install_rides(&mut game.app);
    let (hunter, h) = game.leader(1, HUNTER, &load());
    let (thief, t) = game.leader(2, THIEF, &[]);
    let before = game.cargo(hunter);
    game.strike(thief, hunter, 1);
    game.pause(12);
    game.strike(thief, hunter, 1);
    game.pause(19);
    for (owner, peer) in [(hunter, &h), (thief, &t)] {
        let vehicle = game.cart(owner).unwrap();
        game.send(owner, RideRequest { vehicle, mounted: true });
        assert!(!game.app.world().resource::<Rides>().mounted(owner));
        assert!(std::iter::from_fn(|| peer.sent()).any(|packet|
            matches!(packet.as_packet::<RideResponse>(), Some(RideResponse::Failure { reason: 0xe40b }))));
    }
    game.pause(1);
    for owner in [hunter, thief] {
        let vehicle = game.cart(owner).unwrap();
        game.send(owner, RideRequest { vehicle, mounted: true });
        assert!(game.app.world().resource::<Rides>().has_vehicle(owner, vehicle));
    }
    assert_eq!(game.cargo(hunter), before);
}

#[cfg(feature = "riding-horses")]
#[test]
fn boarding_a_loaded_cart_keeps_one_world_id_and_one_bag() {
    use crate::game::mounts::{install as install_rides, Rides};
    use silkroad_protocol::{mounts::RideRequest, movement::PlayerMovementRequest};
    let mut game = road(true);
    game.app.add_message::<PlayerInputEvent<PlayerMovementRequest>>();
    install_rides(&mut game.app);
    let (owner, _first) = game.leader(1, HUNTER, &load());
    let (other, _second) = game.leader(2, THIEF, &[]);
    let vehicle = game.cart(owner).unwrap();
    let cargo = game.cargo(owner);
    let board = || RideRequest { vehicle, mounted: true };
    game.send(other, board());
    assert!(!game.app.world().resource::<Rides>().mounted(other));
    game.app.world_mut().entity_mut(owner).insert(place(1110.0));
    game.send(owner, board());
    assert!(!game.app.world().resource::<Rides>().mounted(owner));
    game.app.world_mut().entity_mut(owner).insert((place(1000.0), crate::game::disguise::monster_for_test()));
    game.send(owner, board());
    assert!(!game.app.world().resource::<Rides>().mounted(owner), "a monster does not ride");
    game.app.world_mut().entity_mut(owner).insert(ActiveStatusEffects::default());
    game.send(owner, board());
    game.send(owner, board());
    assert!(game.app.world().resource::<Rides>().has_vehicle(owner, vehicle));
    game.app.world_mut().entity_mut(owner).insert(place(1240.0));
    game.app.update();
    let pets = game.app.world().resource::<Companions>();
    assert!(world::apart(&pets.position(owner, vehicle).unwrap(), &place(1240.0)) < 0.01);
    assert!(game.app.world().resource::<Rides>().mounted(owner));
    game.send(owner, RideRequest { vehicle, mounted: false });
    assert!(!game.app.world().resource::<Rides>().mounted(owner));
    assert_eq!(game.cart(owner), Some(vehicle));
    assert_eq!(game.cargo(owner), cargo);
    game.send(owner, board());
    game.send(owner, PetReleaseRequest { pet: vehicle });
    game.answer(WriteOutcome::Stored);
    assert!(game.cargo(owner).is_empty());
    assert_eq!(game.ground().len(), cargo.len());
    game.app.update();
    assert!(!game.app.world().resource::<Rides>().mounted(owner));
}

#[cfg(feature = "riding-horses")]
#[test]
fn observer_unlinks_before_either_despawn_and_relinks_after_cart_spawn() {
    use crate::comp::visibility::Visibility;
    use crate::game::mounts::{install as install_rides, Rides};
    use silkroad_protocol::{
        mounts::{RideRequest, RideResponse}, movement::PlayerMovementRequest,
        spawn::{EntityDespawn, EntitySpawn, GroupEntitySpawnStart},
    };
    let mut game = road(true);
    game.app.add_message::<PlayerInputEvent<PlayerMovementRequest>>()
        .init_resource::<crate::chat::guild::Directory>()
        .init_resource::<crate::chat::guild_extras::Plates>()
        .add_systems(PostUpdate, crate::game::visibility::player_visibility_update);
    install_rides(&mut game.app);
    let (owner, _first) = game.leader(1, HUNTER, &load());
    let (other, peer) = game.join(2, &[]);
    let vehicle = game.cart(owner).unwrap();
    let rider = *game.app.world().get::<GameEntity>(owner).unwrap();
    let reference = EntityReference(owner, rider);
    let packets = || std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
        let packet = match packet.into_packet::<RideResponse>() {
            Ok(RideResponse::Success { rider: who, mounted, vehicle: what }) => {
                assert_eq!((who, what), (rider.unique_id, vehicle));
                return Some(if mounted { "link" } else { "unlink" });
            }
            Ok(_) => panic!("observer got a rejection"),
            Err(packet) => packet,
        };
        let packet = match packet.into_packet::<GroupEntitySpawnStart>() {
            Ok(_) => return Some("player group"),
            Err(packet) => packet,
        };
        let packet = match packet.into_packet::<EntityDespawn>() {
            Ok(msg) => { assert_eq!(msg.entity_id, vehicle); return Some("cart gone"); }
            Err(packet) => packet,
        };
        packet.into_packet::<EntitySpawn>().ok().map(|_| "cart shown")
    }).collect::<Vec<_>>();
    game.send(owner, RideRequest { vehicle, mounted: true });
    assert!(packets().is_empty());
    for _ in 0..2 {
        game.app.world_mut().get_mut::<Visibility>(other).unwrap().entities_in_radius.insert(reference);
        game.app.update();
        assert_eq!(packets(), ["cart shown", "link"]);
        let mut view = game.app.world_mut().get_mut::<Visibility>(other).unwrap();
        view.entities_in_radius.remove(&reference);
        view.removed_entities.push(reference);
        game.app.update();
        assert_eq!(packets(), ["unlink", "player group", "cart gone"]);
        game.app.update();
        assert!(packets().is_empty());
        assert!(game.app.world().resource::<Rides>().has_vehicle(owner, vehicle));
    }
}
