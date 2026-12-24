use super::*;
use crate::agent::component::{Agent, AgentGoalReachedEvent, MovementState};
use crate::agent::goal::apply_goal;
use crate::agent::state::{run_transitions, Idle, Moving, StateTransitionEvent};
use crate::comp::inventory::PlayerInventory;
use crate::comp::skill::SkillBook;
use crate::config::GameConfig;
use silkroad_data::skilldata::TargetOption;
use silkroad_definitions::rarity::{EntityRarity, EntityRarityType};
use silkroad_definitions::TypeId;
use silkroad_game_base::{GlobalPosition, Heading, Item, ItemTypeData, MainInventorySlot};
use skrillax_server::Connection;
use std::sync::Arc;

fn at(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(10_000. + x, 0., 10_000.)), Heading(0.))
}

fn world(runtime: &Arc<tokio::runtime::Runtime>) -> App {
    let _guard = runtime.enter();
    // Nothing listens there. The test must not reach a database.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<GameConfig>()
        .init_resource::<SynchronizationCollector>()
        .init_resource::<ActionIdCounter>()
        .init_resource::<EntityLookup>()
        .init_resource::<ProgressionWrites>()
        .init_resource::<super::super::revival::Offers>()
        .init_resource::<super::super::exchange::Exchanges>()
        .init_resource::<super::super::party::Parties>()
        .init_resource::<super::super::pulses::Pulses>()
        .init_resource::<crate::chat::guild::Directory>()
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(Navmesh::from(silkroad_navmesh::GlobalNavmesh::default()))
        .add_message::<StateTransitionEvent>()
        .add_message::<AgentGoalReachedEvent>()
        .add_message::<DamageReceiveEvent>()
        .add_message::<PlayerInputEvent<PerformAction>>()
        .add_systems(Update, (handle_action, apply_goal, run_transitions).chain());
    #[cfg(feature = "riding-horses")]
    app.init_resource::<super::super::mounts::Rides>();
    app
}

fn step(app: &mut App) {
    app.world_mut().resource_mut::<Time>().advance_by(Duration::from_millis(10));
    app.update();
}

#[test]
#[ignore = "set SILKROAD_MEDIA_PK2 to a local 1.696 Media.pk2"]
fn packed_debuffs_out_of_range_walk_closer_and_pay_only_on_arrival() {
    let media = pk2_sync::sync::readonly::Pk2::open_readonly(
        std::env::var_os("SILKROAD_MEDIA_PK2").unwrap(),
        "169841",
    )
    .unwrap();
    WorldData::load_data_from(&media).unwrap();
    let runtime = Arc::new(tokio::runtime::Runtime::new().unwrap());
    let gear = |kind: fn(TypeId) -> bool| {
        let mut rows: Vec<_> = WorldData::items().iter().filter(|item| kind(item.common.type_id)).collect();
        rows.sort_by_key(|item| (item.common.type_id.3, item.common.ref_id));
        rows.dedup_by_key(|item| item.common.type_id.3);
        rows
    };
    let weapons = gear(|id| matches!(id, TypeId(3, 1, 6, _)));
    let shields = gear(|id| matches!(id, TypeId(3, 1, 4, _)));
    let hands = |skill: &RefSkillData| {
        weapons.iter().flat_map(|weapon| shields.iter().map(move |shield| [*weapon, *shield])).find_map(|items| {
            let mut bag = PlayerInventory::for_test(20);
            for (slot, reference) in [6, 7].into_iter().zip(items) {
                bag.set_item(MainInventorySlot::from_raw(slot).unwrap(), Item {
                    magic: [0; 11],
                    advanced: 0,
                    sockets: [-1; 3], locked: false,
                    reference,
                    variance: None,
                    type_data: ItemTypeData::Equipment { upgrade_level: 0, durability: None },
                }).unwrap();
            }
            super::super::attack::check_hands(skill, &bag).is_ok().then_some(bag)
        })
    };
    let mut tested = 0;
    for skill in WorldData::skills().iter().filter(|skill| {
        skill.mastery.is_some()
            && skill.requires_target
            && is_buff_or_imbue_skill(skill)
            && skill.target.intersects(TargetOption::ENEMY_MONSTER)
            && !crate::agent::chain::is_follow_up(skill.ref_id)
            && !matches!(skill.type_, silkroad_data::skilldata::SkillType::Passive)
    }) {
        let Some(bag) = hands(skill) else { continue };
        let mut app = world(&runtime);
        let (connection, _peer) = Connection::detached();
        let id = |unique_id| GameEntity { unique_id, ref_id: 1907 };
        let caster = app.world_mut().spawn((
            (Client(connection), Player::for_test("caster"), id(1), at(0.), GoalTracker::default()),
            (AgentStateQueue::default(), ActiveStatusEffects::default(), Agent::default(), MovementState::default_player()),
            (Health::new(1_000_000), Mana::with_max(1_000_000), SkillBook::new(&[(skill.group, skill.level)]), bag, Idle),
        )).id();
        let mob = app.world_mut().spawn((
            id(2), at(3_000.), Health::new(100), ActiveStatusEffects::default(),
            Monster { target: None, rarity: EntityRarity::new(false, EntityRarityType::Normal) },
        )).id();
        app.world_mut().resource_mut::<EntityLookup>().add_entity(2, mob);
        let paid = |app: &App| {
            let actor = app.world().entity(caster);
            let timers = &actor.get::<Player>().unwrap().timers;
            (1_000_000 - actor.get::<Mana>().unwrap().current_mana, timers.blocked(skill.group, app.world().resource::<Time>().elapsed()))
        };
        app.world_mut().write_message(PlayerInputEvent::new(caster, PerformAction::Do(DoActionType::UseSkill {
            ref_id: skill.ref_id,
            target: ActionTarget::Entity(2),
        })));
        step(&mut app);
        assert!(app.world().entity(caster).contains::<Moving>(), "{} does not approach", skill.id);
        assert_eq!(paid(&app), (0, false), "{} paid too early", skill.id);
        assert!(app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().next().is_none());

        app.world_mut().entity_mut(caster).insert(at(2_995.));
        step(&mut app);
        step(&mut app);
        assert_eq!(paid(&app).0, skill.consumed_mp, "{} was not cast on arrival", skill.id);
        assert_eq!(app.world_mut().resource_mut::<Messages<DamageReceiveEvent>>().drain().count(), 1, "{}", skill.id);
        assert!(!app.world().get::<GoalTracker>(caster).unwrap().has_goal());
        step(&mut app);
        assert_eq!(paid(&app).0, skill.consumed_mp, "{} was cast twice", skill.id);
        tested += 1;
    }
    assert!(tested > 100, "only {tested} debuffs were cast");
}
