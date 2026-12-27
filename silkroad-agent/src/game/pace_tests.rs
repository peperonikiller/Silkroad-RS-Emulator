//! How long the server takes for a row of drops or monsters. The numbers in
//! docs/automation.md come from the test that prints them.
use crate::agent::component::{Agent, AgentGoalReachedEvent, MovementState};
use crate::agent::goal::{apply_goal, handle_state_reached_notification, AgentGoal, GoalTracker};
use crate::agent::state::*;
use crate::agent::system::{action, movement, pickup};
use crate::agent::AgentSet;
use crate::comp::damage::DamageReceiver;
use crate::comp::drop::Drop;
use crate::comp::gold::GoldPouch;
use crate::comp::inventory::PlayerInventory;
use crate::comp::monster::Monster;
use crate::comp::net::Client;
use crate::comp::player::Player;
use crate::comp::pos::Position;
use crate::comp::skill::SkillBook;
use crate::comp::status::ActiveStatusEffects;
use crate::comp::visibility::Visibility;
use crate::comp::{GameEntity, Health, Mana};
use crate::config::{pickup_delay_ms, GameConfig};
use crate::event::{DamageReceiveEvent, EntityDeath};
use crate::ext::{ActionIdCounter, Navmesh};
use crate::game::stall::tests::{definition, stack};
use crate::input::PlayerInputEvent;
use crate::sync::SynchronizationCollector;
use crate::world::{EntityLookup, WorldData};
use bevy::prelude::*;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::TypeId;
use silkroad_game_base::{GlobalPosition, Heading, Item, ItemTypeData, MainInventorySlot, SpawningState};
use silkroad_protocol::inventory::InventoryOperationResult;
use silkroad_protocol::combat::{ActionTarget, DoActionType, PerformAction, PerformActionResponse};
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::Duration;

const STEP: u64 = 10;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn base(runtime: &Arc<tokio::runtime::Runtime>) -> App {
    let _guard = runtime.enter();
    // Nothing listens there. The test must not reach a database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<GameConfig>()
        .init_resource::<crate::game::companions::Companions>()
        .init_resource::<crate::ext::EntityIdPool>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<EntityLookup>()
        .init_resource::<crate::persistence::ProgressionWrites>()
        .init_resource::<crate::persistence::VitalWrites>()
        .init_resource::<crate::game::revival::Offers>()
        .init_resource::<crate::game::exchange::Exchanges>()
        .init_resource::<crate::game::party::Parties>()
        .init_resource::<crate::game::pulses::Pulses>()
        .init_resource::<crate::chat::guild::Directory>()
        .insert_resource(crate::tasks::TaskCreator::from(runtime.clone()))
        .insert_resource::<crate::ext::DbPool>(pool.into())
        .insert_resource(Navmesh::flat_for_test(at(0.).position().region()))
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<EntityDeath>()
        .add_message::<crate::game::quest::QuestPickup>()
        .add_message::<crate::game::stealth::MarkAround>()
        .add_message::<crate::game::hostility::Strike>()
        .add_message::<crate::game::ground::Plant>()
        .add_message::<crate::game::trace::Put>()
        .add_message::<crate::game::disguise::Finished>()
        .add_message::<PlayerInputEvent<PerformAction>>();
    #[cfg(feature = "riding-horses")]
    app.init_resource::<crate::game::mounts::Rides>();
    app
}

fn load() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(), "169841").unwrap();
    WorldData::load_data_from(&media).unwrap();
}

/// The systems between a request and its answer, in the order of the server.
fn world(runtime: &Arc<tokio::runtime::Runtime>) -> App {
    let mut app = base(runtime);
    app.configure_sets(Update, (AgentSet::Transition, AgentSet::Execute).chain())
        .add_systems(Update, (
            crate::game::action::handle_action.before(AgentSet::Transition),
            (apply_goal, run_transitions, handle_state_reached_notification).chain().in_set(AgentSet::Transition),
            (pickup, movement, action).in_set(AgentSet::Execute),
            crate::game::damage::handle_damage.after(AgentSet::Execute),
        ));
    app
}

fn hero(app: &mut App, slots: usize) -> (Entity, DetachedPeer) {
    let (connection, peer) = Connection::detached();
    let mut player = Player::for_test("hunter");
    player.character.state = SpawningState::Finished;
    let hero = app.world_mut().spawn((
        (Client(connection), player, GameEntity { unique_id: 1, ref_id: 1907 }, at(0.), GoalTracker::default()),
        (AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default(), MovementState::default_player()),
        (Health::new(1_000), Mana::with_max(1_000), SkillBook::new(&[]), Idle, Visibility::with_radius(500.)),
        (PlayerInventory::for_test(slots), GoldPouch::new(0), DamageReceiver::default()),
    )).id();
    app.world_mut().resource_mut::<EntityLookup>().add_entity(1, hero);
    (hero, peer)
}

fn step(app: &mut App) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(STEP));
    app.update();
}

fn ask(app: &mut App, player: Entity, kind: fn(ActionTarget) -> DoActionType, uid: u32) {
    app.world_mut().write_message(PlayerInputEvent::new(player, PerformAction::Do(kind(ActionTarget::Entity(uid)))));
}

fn take(target: ActionTarget) -> DoActionType {
    DoActionType::PickupItem { target }
}

fn strike(target: ActionTarget) -> DoActionType {
    DoActionType::Attack { target }
}

fn lay(app: &mut App, uid: u32, x: f32, gold: bool) -> Entity {
    let item = stack(definition("ITEM", true), 1);
    let item = if gold { Item { type_data: ItemTypeData::Gold { amount: 5 }, ..item } } else { item };
    let drop = app.world_mut().spawn((
        Drop { owner: None, owner_character: None, shared_party: None, quest_id: None, trader: None, claimed: false, item },
        at(x), GameEntity { unique_id: uid, ref_id: 1 },
    )).id();
    app.world_mut().resource_mut::<EntityLookup>().add_entity(uid, drop);
    drop
}

/// Milliseconds until ten drops are gone and the character is free again. The
/// client asks for the next drop at once, or at most once per `pause`.
fn collect(runtime: &Arc<tokio::runtime::Runtime>, gap: f32, gold: bool, pause: u64) -> u64 {
    let mut app = world(runtime);
    app.world_mut().resource_mut::<GameConfig>().pickup_delay_ms = pickup_delay_ms();
    let (player, _peer) = hero(&mut app, 60);
    let drops: Vec<_> = (0..10).map(|n| (n + 10, lay(&mut app, n + 10, gap * n as f32, gold))).collect();
    let (mut asked, mut wait) = (None, 0);
    for now in (0..60_000).step_by(STEP as usize) {
        let next = drops.iter().find(|(_, drop)| app.world().get::<Drop>(*drop).is_some()).map(|(uid, _)| *uid);
        if next.is_none() && app.world().entity(player).contains::<Idle>() {
            return now;
        }
        if let Some(uid) = next.filter(|_| wait == 0 && (pause > 0 || next != asked)) {
            ask(&mut app, player, take, uid);
            (asked, wait) = (next, pause);
        }
        step(&mut app);
        wait = wait.saturating_sub(STEP);
    }
    panic!("the drops were not picked up");
}

/// Milliseconds until each of three monsters is dead, 3 m apart from each other,
/// and how long one swing takes in the game data.
fn fight(runtime: &Arc<tokio::runtime::Runtime>) -> (Vec<u64>, u64) {
    let mut app = world(runtime);
    let (player, _peer) = hero(&mut app, 60);
    let sword = WorldData::items().iter().filter(|item| matches!(item.common.type_id, TypeId(3, 1, 6, 2)))
        .min_by_key(|item| item.common.ref_id).unwrap();
    app.world_mut().get_mut::<PlayerInventory>(player).unwrap().set_item(MainInventorySlot::from_raw(6).unwrap(), Item {
        reference: sword, type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
        ..stack(definition("ITEM", true), 1)
    }).unwrap();
    let blow = crate::game::attack::Attack::find_attack_for_player(app.world().get::<PlayerInventory>(player).unwrap()).unwrap();
    let swing = u64::try_from(blow.timings.duration).unwrap();
    let mobs: Vec<_> = (0..3).map(|n| {
        let mob = app.world_mut().spawn((
            GameEntity { unique_id: n + 10, ref_id: 1933 }, at(30. * (n + 1) as f32), Health::new(1),
            ActiveStatusEffects::default(), AgentStateQueue::default(), DamageReceiver::default(), Idle,
            Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) },
        )).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(n + 10, mob);
        (n + 10, mob)
    }).collect();
    let (mut asked, mut kills) = (None, Vec::new());
    for now in (0..60_000).step_by(STEP as usize) {
        let next = mobs.iter().find(|(_, mob)| !app.world().get::<Health>(*mob).unwrap().is_dead()).map(|(uid, _)| *uid);
        if next != asked {
            if asked.is_some() {
                kills.push(now);
            }
            let Some(uid) = next else { return (kills, swing) };
            ask(&mut app, player, strike, uid);
            asked = next;
        }
        step(&mut app);
    }
    panic!("the monsters survived");
}

#[test]
#[ignore = "requires 1.696 Media.pk2"]
fn packed_pace_of_ten_drops_and_three_monsters() {
    load();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    for (what, gap) in [("within reach", 0.), ("1 m apart", 10.), ("3 m apart", 30.)] {
        let row = [(false, 0), (true, 0), (false, 1_000)].map(|(gold, pause)| collect(&runtime, gap, gold, pause));
        // Ten holds and the walks.
        let walk = (155. * gap) as u64;
        assert!(row[..2].iter().all(|&ms| (5_500..=5_650 + walk).contains(&ms)), "{what}: {row:?}");
        println!("PACE ten drops {what}: items {} ms, gold {} ms, items asked once a second {} ms", row[0], row[1], row[2]);
    }
    // The swing of the weapon is the only wait. It must not get shorter either.
    let (kills, swing) = fight(&runtime);
    println!("PACE three monsters: dead at {kills:?} ms, one swing takes {swing} ms");
    for pair in kills.windows(2) {
        assert!((swing..=swing + 2 * STEP).contains(&(pair[1] - pair[0])), "{kills:?}");
    }
}

/// What the client reads about a pickup, in order.
fn talk(peer: &DetachedPeer) -> Vec<&'static str> {
    std::iter::from_fn(|| peer.sent()).filter_map(|packet| {
        if let Some(result) = packet.as_packet::<InventoryOperationResult>() {
            return Some(if matches!(result, InventoryOperationResult::Success(_)) { "item" } else { "refused" });
        }
        packet.as_packet::<PerformActionResponse>()
            .map(|answer| if matches!(answer, PerformActionResponse::Stop(_)) { "stop" } else { "do" })
    }).collect()
}

/// A character that has just reached a drop.
fn reach(app: &mut App, player: Entity, target: Entity) {
    let mut character = app.world_mut().entity_mut(player);
    character.remove::<Idle>().insert(PickingUp::new(PickupParameter { target }));
    character.get_mut::<GoalTracker>().unwrap().switch_goal(AgentGoal::picking_up(target));
}

fn ground(runtime: &Arc<tokio::runtime::Runtime>) -> App {
    let mut app = base(runtime);
    app.add_systems(Update, pickup);
    app
}

#[test]
fn a_pickup_holds_as_long_as_the_setting_says_within_bounds() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    for (setting, hold) in [(0, 100), (550, 550), (60_000, 1_000)] {
        for queued in [false, true] {
            let mut app = ground(&runtime);
            app.world_mut().resource_mut::<GameConfig>().pickup_delay_ms = setting;
            let (player, peer) = hero(&mut app, 20);
            let drop = lay(&mut app, 10, 0., false);
            reach(&mut app, player, drop);
            step(&mut app);
            assert_eq!(talk(&peer), ["item", "stop"]);
            assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
            if queued {
                app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal_notified(AgentGoal::attacking(drop));
            }
            let mut waited = 0;
            while !app.world().entity(player).contains::<Idle>() {
                step(&mut app);
                waited += STEP;
            }
            assert_eq!(waited, hold);
            // The old stop must not end a newer command.
            assert_eq!(talk(&peer), if queued { vec![] } else { vec!["stop"] });
        }
    }
}

#[test]
fn a_refused_pickup_ends_its_request_and_leaves_the_drop() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    for case in ["claimed", "somebody else's", "quest item", "busy bag"] {
        let mut app = ground(&runtime);
        app.world_mut().resource_mut::<GameConfig>().pickup_delay_ms = 550;
        let (player, peer) = hero(&mut app, 20);
        let target = lay(&mut app, 10, 0., false);
        let mut drop = app.world_mut().get_mut::<Drop>(target).unwrap();
        match case {
            "claimed" => drop.claimed = true,
            "somebody else's" => {
                drop.owner = Some(crate::comp::EntityReference(target, GameEntity { unique_id: 77, ref_id: 1907 }));
                drop.owner_character = Some(77);
            },
            "quest item" => {
                let mut reference = drop.item.reference.clone();
                reference.common.type_id = TypeId(3, 3, 9, 0);
                drop.item.reference = Box::leak(Box::new(reference));
            },
            _ => app.world_mut().get_mut::<PlayerInventory>(player).unwrap().exchange_held = true,
        }
        reach(&mut app, player, target);
        step(&mut app);
        assert_eq!(talk(&peer), ["refused"], "{case}");
        // Only a busy bag is tried again.
        assert_eq!(app.world().get::<GoalTracker>(player).unwrap().has_goal(), case == "busy bag", "{case}");
        for _ in 0..55 {
            assert!(app.world().entity(player).contains::<PickingUp>(), "{case}");
            step(&mut app);
        }
        assert!(app.world().entity(player).contains::<Idle>(), "{case}");
        assert_eq!(talk(&peer), ["stop"], "{case}");
        assert!(app.world().get::<Drop>(target).is_some(), "{case}");
        assert_eq!(app.world().get::<PlayerInventory>(player).unwrap().items().count(), 0, "{case}");
    }
}

#[test]
fn a_full_bag_frees_the_character_at_once_and_a_fresh_request_can_take_the_drop() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = ground(&runtime);
    // Eighteen slots are thirteen for equipment, four more and one for items.
    let (player, peer) = hero(&mut app, 18);
    let [first, second] = [10, 11].map(|uid| lay(&mut app, uid, 0., false));
    for drop in [first, second] {
        let mut drop = app.world_mut().get_mut::<Drop>(drop).unwrap();
        drop.item.type_data = ItemTypeData::Consumable { amount: drop.item.reference.max_stack_size };
    }
    reach(&mut app, player, first);
    step(&mut app);
    assert_eq!(talk(&peer), ["item", "stop"]);
    app.world_mut().entity_mut(player).remove::<PickingUp>();
    reach(&mut app, player, second);
    step(&mut app);
    assert_eq!(talk(&peer), ["refused", "stop"]);
    let state = app.world().entity(player);
    assert!(state.contains::<Idle>() && !state.contains::<PickingUp>());
    assert!(!state.get::<GoalTracker>().unwrap().has_goal());
    assert!(!app.world().get::<Drop>(second).unwrap().claimed);
    // Room again. A request that is already queued for something else stays.
    let mut bag = app.world_mut().get_mut::<PlayerInventory>(player).unwrap();
    *bag = PlayerInventory::for_test(18);
    reach(&mut app, player, second);
    app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal_notified(AgentGoal::attacking(first));
    step(&mut app);
    assert_eq!(talk(&peer), ["item", "stop"]);
    let goal = app.world().get::<GoalTracker>(player).unwrap();
    assert!(goal.is_attacking() && goal.should_notify());
}

#[test]
fn a_drop_that_somebody_else_took_ends_the_walk_to_it() {
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    let (player, peer) = hero(&mut app, 20);
    let drop = lay(&mut app, 10, 300., false);
    app.world_mut().get_mut::<GoalTracker>(player).unwrap().switch_goal(AgentGoal::picking_up(drop));
    app.world_mut().despawn(drop);
    for expected in [vec!["stop"], vec![]] {
        step(&mut app);
        assert_eq!(talk(&peer), expected);
    }
    assert!(!app.world().get::<GoalTracker>(player).unwrap().has_goal());
}

#[test]
#[ignore = "requires 1.696 Media.pk2"]
fn packed_flood_of_requests_gains_nothing() {
    load();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let mut app = world(&runtime);
    // Drops that are gone cannot be found any more, as on the server.
    app.add_systems(PostUpdate, |mut lookup: ResMut<EntityLookup>, there: Query<(Entity, &GameEntity)>| {
        *lookup = EntityLookup::default();
        for (entity, id) in &there {
            lookup.add_entity(id.unique_id, entity);
        }
    });
    app.world_mut().resource_mut::<GameConfig>().pickup_delay_ms = 550;
    let hunters = [hero(&mut app, 60), hero(&mut app, 60)];
    let drops: Vec<_> = (10..20).map(|uid| (uid, lay(&mut app, uid, 0., false))).collect();
    let mut taken = Vec::new();
    for now in (0..6_000).step_by(STEP as usize) {
        // Both ask for everything in every frame.
        for (player, _) in &hunters {
            for (uid, _) in &drops {
                ask(&mut app, *player, take, *uid);
            }
        }
        step(&mut app);
        let left = drops.iter().filter(|(_, drop)| app.world().get::<Drop>(*drop).is_some()).count();
        taken.resize(10 - left, now);
    }
    let count = |player| app.world().get::<PlayerInventory>(player).unwrap().items()
        .map(|(_, item)| usize::from(item.stack_size())).sum::<usize>();
    assert_eq!((taken.len(), hunters.iter().map(|(player, _)| count(*player)).sum::<usize>()), (10, 10));
    // Two hunters, so no more than two drops for each hold.
    for pair in taken.windows(3) {
        assert!(pair[2] - pair[0] >= 550, "{taken:?}");
    }
}
