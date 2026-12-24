use super::*;
use crate::comp::gold::GoldPouch;
use crate::comp::npc::NpcMenu;
use crate::config::GameConfig;
use silkroad_agent_persistence::ServerUser;
use silkroad_game_base::{Character, GlobalPosition, Heading, Race, Stats};
use skrillax_server::{Connection, DetachedPeer};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::sync::Arc;
use std::time::Instant;
use tokio::runtime::Runtime;

const MANAGER: u32 = 77;

/// The pool points at a closed port, so every real query fails.
fn app(runtime: &Arc<Runtime>, on: bool) -> App {
    let _guard = runtime.enter();
    let pool = PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy_with(PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.guild_extras = on;
    let mut app = App::new();
    app.insert_resource(config)
        .insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .init_resource::<Time>()
        .init_resource::<Directory>()
        .init_resource::<EntityLookup>()
        .init_resource::<ProgressionWrites>()
        .add_message::<ClientDisconnectedEvent>();
    install(&mut app);
    app
}

fn place(x: f32) -> Position {
    Position::new(GlobalPosition(cgmath::Vector3::new(x, 0.0, 2000.0)), Heading(0.0))
}

fn member(app: &mut App) -> (Entity, DetachedPeer) {
    let npc = NPC { raw_heading: 0, menu: NpcMenu::Special, option_mask: CREATE_MASK, travel: None };
    let manager = app.world_mut().spawn((GameEntity { unique_id: MANAGER, ref_id: 2021 }, place(0.0), npc)).id();
    app.world_mut().resource_mut::<EntityLookup>().add_entity(MANAGER, manager);
    let (connection, peer) = Connection::detached();
    let player = Player {
        preferences: crate::game::social::Preferences::new(0),
        timers: default(),
        user: ServerUser {
            id: 1,
            username: "member".into(),
            permissions: default(),
            job: 0,
            premium_type: 0,
            premium_end: None,
        },
        character: Character {
            id: 1,
            name: "Member".into(),
            race: Race::Chinese,
            scale: 0,
            level: 20,
            max_level: 20,
            exp: 0,
            sp: 0,
            sp_exp: 0,
            stats: Stats::new_preallocated(20, 20),
            stat_points: 0,
            current_hp: 100,
            current_mp: 100,
            berserk_points: 0,
            gold: 0,
            beginner_mark: false,
            gm: false,
            state: SpawningState::Finished,
            masteries: vec![],
            skills: vec![],
        },
        return_teleport_id: None,
        reverse: default(),
    };
    let bundle = (
        Client(connection),
        player,
        Health::new(100),
        place(0.0),
        Target::for_test(manager),
        PlayerInventory::for_test(49),
        GoldPouch::new(10),
    );
    let entity = app.world_mut().spawn(bundle).id();
    app.world_mut().resource_mut::<Directory>().0.insert(entity, (9, "Dawn".into()));
    (entity, peer)
}

fn ask<T: Send + Sync + 'static>(app: &mut App, player: Entity, input: T) {
    app.world_mut().write_message(PlayerInputEvent::new(player, input));
    app.update();
}

/// Opens with this answer in place of the one from the database.
fn open_with(app: &mut App, player: Entity, opened: Opened) {
    ask(app, player, StorageOpen { npc: MANAGER });
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<Openings>().0[0].result = rx;
    assert!(tx.send(opened).is_ok());
    app.update();
}

fn room() -> Opened {
    let stored = LoadedAccountChest { capacity: 30, gold: 70, items: vec![] };
    let items = Box::leak(Box::new(silkroad_data::DataMap::new(vec![])));
    Opened::Room(AccountChest::from_loaded_with_items(&stored, items))
}

fn opcodes(peer: &DetachedPeer) -> Vec<u16> {
    std::iter::from_fn(|| peer.sent()).map(|packet| packet.opcode()).collect()
}

fn opened(peer: &DetachedPeer) -> StorageOpened {
    peer.sent().unwrap().into_packet().ok().unwrap()
}

fn is_open(app: &App, player: Entity) -> bool {
    app.world().get::<GuildStorage>(player).is_some()
}

#[test]
fn capacity_grows_by_a_page_for_each_level() {
    assert_eq!([0, 1, 2, 3, 4, 5, 200].map(capacity), [30, 30, 30, 60, 90, 120, 120]);
}

#[test]
fn while_the_switch_is_off_requests_are_ignored() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, false);
    let (player, peer) = member(&mut app);
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    ask(&mut app, player, StorageContent { npc: MANAGER });
    ask(&mut app, player, StorageClose { npc: MANAGER });
    assert!(opcodes(&peer).is_empty() && app.world().resource::<Openings>().0.is_empty());
}

#[test]
fn opening_needs_a_living_member_at_the_manager() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = member(&mut app);
    ask(&mut app, player, StorageOpen { npc: MANAGER + 1 });
    assert_eq!(opened(&peer), StorageOpened::failure(TOO_FAR));
    app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0;
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    assert_eq!(opened(&peer), StorageOpened::failure(DEAD));
    app.world_mut().get_mut::<Health>(player).unwrap().current_health = 1;
    app.world_mut().resource_mut::<Directory>().0.clear();
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    assert_eq!(opened(&peer), StorageOpened::failure(DENIED));
    // Content is never sent for a room that is not open.
    ask(&mut app, player, StorageContent { npc: MANAGER });
    assert_eq!(opcodes(&peer), [0xb252]);
}

#[test]
fn an_unreachable_database_opens_nothing() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = member(&mut app);
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    let started = Instant::now();
    while !app.world().resource::<Openings>().0.is_empty() {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        app.update();
    }
    assert_eq!(opened(&peer), StorageOpened::failure(NOT_DONE));
    assert!(!is_open(&app, player));
}

#[test]
fn a_second_member_learns_who_uses_the_storage() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = member(&mut app);
    open_with(&mut app, player, Opened::InUse("Bo".into()));
    assert_eq!(opened(&peer), StorageOpened::in_use("Bo".into()));
    assert!(!is_open(&app, player));
}

#[test]
fn the_content_follows_the_opening_and_closing_waits_for_a_transfer() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = member(&mut app);
    open_with(&mut app, player, room());
    assert_eq!(opcodes(&peer), [0xb250]);
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    assert_eq!(opened(&peer), StorageOpened::failure(BUSY));
    ask(&mut app, player, StorageContent { npc: MANAGER });
    assert_eq!(peer.sent().unwrap().into_packet::<StorageBegin>().ok().unwrap(), StorageBegin { gold: 70 });
    let chunk = peer.sent().unwrap().into_packet::<StorageChunk>().ok().unwrap();
    assert_eq!(chunk.data, [30, 0], "capacity and an empty list");
    assert_eq!(opcodes(&peer), [0x3254]);

    app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = true;
    ask(&mut app, player, StorageClose { npc: MANAGER });
    assert!(is_open(&app, player) && opcodes(&peer).is_empty());
    let storage = app.world().get::<GuildStorage>(player).unwrap();
    assert!(!storage.usable(app.world().get::<Player>(player).unwrap()), "no further transfer starts");
    app.world_mut().get_mut::<PlayerInventory>(player).unwrap().quest_pending = false;
    app.update();
    assert!(!is_open(&app, player));
    assert_eq!(opcodes(&peer), [0xb251]);
}

#[test]
fn distance_death_expulsion_and_a_lost_lease_close_the_room() {
    let runtime = Arc::new(Runtime::new().unwrap());
    for reason in 0..4 {
        let mut app = app(&runtime, true);
        let (player, peer) = member(&mut app);
        open_with(&mut app, player, room());
        app.update();
        assert!(is_open(&app, player));
        opcodes(&peer);
        match reason {
            0 => *app.world_mut().get_mut::<Position>(player).unwrap() = place(9000.0),
            1 => app.world_mut().get_mut::<Health>(player).unwrap().current_health = 0,
            2 => app.world_mut().resource_mut::<Directory>().0.clear(),
            _ => {
                let (tx, rx) = tokio::sync::oneshot::channel();
                tx.send(false).unwrap();
                app.world_mut().get_mut::<GuildStorage>(player).unwrap().renewal = Some(rx);
            },
        }
        app.update();
        assert!(!is_open(&app, player), "{reason}");
        assert_eq!(opcodes(&peer), [0xb251]);
    }
}

#[test]
fn transfers_must_name_the_manager_that_was_opened() {
    use InventoryOperationRequest as Ask;
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, _peer) = member(&mut app);
    open_with(&mut app, player, room());
    let world = app.world();
    let storage = world.get::<GuildStorage>(player).unwrap();
    let lookup = world.resource::<EntityLookup>();
    let near = |request: Ask, x: f32| storage.at_manager(&request, &place(x), lookup, |id| world.get::<Position>(id));
    let deposit = |npc_unique_id| Ask::DepositGuildItem { inventory_slot: 17, chest_slot: 0, npc_unique_id };
    assert!(near(deposit(MANAGER), 0.0) && !near(deposit(MANAGER + 1), 0.0) && !near(deposit(MANAGER), 9000.0));
    assert!(near(Ask::WithdrawGuildGold { amount: 1 }, 0.0) && !near(Ask::WithdrawGuildGold { amount: 1 }, 9000.0));
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn one_lease_at_a_time() -> Result<(), sqlx::Error> {
    let pool = PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA guild_storage_test; SET LOCAL search_path TO guild_storage_test;
         CREATE TABLE characters(id int PRIMARY KEY,server_id int DEFAULT 1,charname varchar,deletion_end timestamptz);
         INSERT INTO characters(id,charname) SELECT n,'Player'||n FROM generate_series(1,5) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../migrations/20261219000002_guild_rights.sql"),
        include_str!("../../../migrations/20261227000009_guild_extras.sql"),
        include_str!("../../../migrations/20261227000010_guild_storage.sql"),
        include_str!("../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../migrations/20261227000018_guild_election_winner.sql"),
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    sqlx::raw_sql(
        "INSERT INTO local_guild(id,server_id,name) VALUES (1,1,'One');
         INSERT INTO local_guild_member VALUES (1,1,3,31),(2,1,2,8),(3,1,2,7);",
    )
    .execute(&mut *tx)
    .await?;
    assert!(matches!(try_open(&mut tx, 1, 1).await?, Opened::Refused(LEVEL_TOO_LOW)));
    sqlx::query("UPDATE local_guild SET level=3").execute(&mut *tx).await?;
    assert!(matches!(try_open(&mut tx, 1, 3).await?, Opened::Refused(DENIED)));
    assert!(matches!(try_open(&mut tx, 1, 4).await?, Opened::Refused(DENIED)));
    assert!(matches!(try_open(&mut tx, 1, 1).await?, Opened::Room(LoadedAccountChest { capacity: 60, gold: 0, .. })));
    assert!(matches!(try_open(&mut tx, 1, 2).await?, Opened::InUse(name) if name == "Player1"));
    assert!(permitted(&mut tx, 1, 1).await? && !permitted(&mut tx, 1, 2).await?);
    // After a crash the lease runs out.
    sqlx::query("UPDATE local_guild_storage SET held_until=now()").execute(&mut *tx).await?;
    assert!(!permitted(&mut tx, 1, 1).await?);
    assert!(matches!(try_open(&mut tx, 1, 2).await?, Opened::Room(_)));
    // While a decided vote waits, neither the master nor the winner gets a new
    // lease. The present one runs out.
    sqlx::query("UPDATE local_guild_member SET rights=8 WHERE character_id=3").execute(&mut *tx).await?;
    assert!(prolong(&mut tx, 1, 2).await?);
    sqlx::query("INSERT INTO local_guild_election(guild_id,winner) VALUES (1,2)").execute(&mut *tx).await?;
    assert!(!prolong(&mut tx, 1, 2).await?, "the winner");
    sqlx::query("UPDATE local_guild_storage SET held_until=now()").execute(&mut *tx).await?;
    for id in [1, 2] {
        assert!(matches!(try_open(&mut tx, 1, id).await?, Opened::Refused(BUSY)), "{id}");
    }
    assert!(matches!(try_open(&mut tx, 1, 3).await?, Opened::Room(_)));
    assert!(prolong(&mut tx, 1, 3).await?, "others are not affected");
    sqlx::query("UPDATE local_guild_election SET winner=NULL").execute(&mut *tx).await?;
    sqlx::query("UPDATE local_guild_storage SET held_until=now()").execute(&mut *tx).await?;
    assert!(matches!(try_open(&mut tx, 1, 2).await?, Opened::Room(_)));
    sqlx::query("UPDATE local_guild_member SET rights=1 WHERE character_id=2").execute(&mut *tx).await?;
    assert!(!permitted(&mut tx, 1, 2).await?, "the right was taken away");
    tx.rollback().await
}

#[test]
fn a_job_outfit_keeps_the_storage_closed() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = member(&mut app);
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    // Dressed while the database was still busy.
    crate::game::jobs::dress_for_test(app.world_mut(), player, 2);
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<Openings>().0[0].result = rx;
    assert!(tx.send(room()).is_ok());
    app.update();
    assert_eq!(opened(&peer), StorageOpened::failure(JOB_OUTFIT));
    ask(&mut app, player, StorageOpen { npc: MANAGER });
    assert_eq!(opened(&peer), StorageOpened::failure(JOB_OUTFIT));
    assert!(!is_open(&app, player) && app.world().resource::<Openings>().0.is_empty());
}
