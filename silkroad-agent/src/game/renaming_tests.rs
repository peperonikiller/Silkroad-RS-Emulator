use super::super::spend_item::{bag, ticket};
use super::*;
use crate::chat::fixture::{player, received};
use crate::comp::exp::Leveled;
use crate::comp::mastery::MasteryKnowledge;
use crate::comp::net::Client;
use crate::comp::npc::NpcMenu;
use crate::comp::visibility::Visibility;
use crate::comp::{Health, Mana};
use silkroad_game_base::{GlobalPosition, Heading};
use silkroad_protocol::inventory::InventoryOperationResult;
use skrillax_server::{Connection, DetachedPeer};
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;

const NPC_ID: u32 = 900;

struct Game {
    app: App,
    player: Entity,
    peer: DetachedPeer,
    _runtime: Arc<Runtime>,
}

/// One player with two character permits beside the NPC. The pool points at a
/// closed port.
fn game() -> Game {
    let runtime = Arc::new(Runtime::new().unwrap());
    let _guard = runtime.enter();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(100))
        .connect_lazy_with(sqlx::postgres::PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut config = GameConfig::default();
    config.systems.renaming = true;
    let mut app = App::new();
    app.insert_resource(TaskCreator::from(runtime.clone()))
        .insert_resource::<DbPool>(pool.into())
        .insert_resource(config)
        .init_resource::<ProgressionWrites>()
        .init_resource::<Parties>()
        .init_resource::<Directory>()
        .add_message::<ClientDisconnectedEvent>();
    install(&mut app);
    let place = || Position::new(GlobalPosition(cgmath::Vector3::new(2000.0, 0.0, 2000.0)), Heading(0.0));
    let npc = NPC { raw_heading: 0, menu: NpcMenu::Standard, option_mask: NPC_MENU_MASK, travel: None };
    let npc = app.world_mut().spawn((GameEntity { unique_id: NPC_ID, ref_id: 33342 }, place(), npc)).id();
    let (connection, peer) = Connection::detached();
    let player = app
        .world_mut()
        .spawn((
            Client(connection),
            player(1, "Old"),
            GameEntity { unique_id: 500, ref_id: 1907 },
            Leveled::new(20, 20),
            Health::new(100),
            Mana::with_max(100),
            place(),
            MasteryKnowledge::new(&[]),
            Visibility::with_radius(100.0),
            bag(&[(20, ticket(1, Kind::Character.permits()[0], 2))]),
            Target::for_test(npc),
        ))
        .id();
    Game { app, player, peer, _runtime: runtime }
}

impl Game {
    fn send(&mut self, kind: u8, step: u8, name: Option<&str>) {
        let input = RenameRequest { kind, step, npc: NPC_ID, name: name.map(str::to_owned) };
        let player = self.player;
        self.app.world_mut().write_message(PlayerInputEvent::new(player, input));
        self.app.update();
    }

    /// End the only open job with a result of the test's choice.
    fn settle(&mut self, outcome: Outcome) {
        let (send, result) = oneshot::channel();
        send.send(outcome).unwrap();
        let mut renames = self.app.world_mut().resource_mut::<Renames>();
        assert_eq!(renames.jobs.len(), 1);
        renames.jobs[0].result = result;
        self.app.update();
    }

    fn answers(&self) -> Vec<RenameResponse> {
        received(&self.peer)
    }

    fn jobs(&self) -> usize {
        self.app.world().resource::<Renames>().jobs.len()
    }

    fn bag(&self) -> (bool, u16) {
        let bag = self.app.world().get::<PlayerInventory>(self.player).unwrap();
        (bag.busy(), bag.items().map(|(_, item)| item.stack_size()).sum())
    }

    fn disconnected(&self) -> bool {
        !self.app.world().resource::<Messages<ClientDisconnectedEvent>>().is_empty()
    }

    fn checked(&mut self, name: &str) {
        self.send(CHARACTER_NAME, CHECK, Some(name));
        self.settle(Outcome::Done);
        assert_eq!(self.answers(), [RenameResponse::success(CHARACTER_NAME, CHECK, name)]);
    }
}

#[test]
fn a_stored_name_takes_the_permit_and_ends_the_session() {
    let mut game = game();
    game.send(CHARACTER_NAME, START, None);
    game.settle(Outcome::Done);
    assert_eq!(game.answers(), [RenameResponse::success(CHARACTER_NAME, START, "")]);
    game.checked("New");
    assert_eq!(game.bag(), (false, 2), "nothing is taken before the player agrees");
    game.send(CHARACTER_NAME, CONFIRM, None);
    assert_eq!(game.bag(), (true, 2));
    assert!(game.answers().is_empty() && !game.disconnected());
    game.settle(Outcome::Done);
    assert_eq!(game.bag(), (false, 1));
    assert!(matches!(game.peer.sent().unwrap().into_packet::<InventoryOperationResult>(), Ok(_)));
    assert_eq!(game.answers(), [RenameResponse::success(CHARACTER_NAME, CONFIRM, "New")]);
    assert!(game.disconnected());
}

#[test]
fn a_confirmation_needs_its_own_checked_name() {
    let mut game = game();
    game.send(CHARACTER_NAME, CONFIRM, None);
    assert_eq!(game.jobs(), 0);
    game.checked("New");
    game.send(CHARACTER_NAME, CONFIRM, None);
    game.settle(Outcome::Refused(reason::NAME_UNAVAILABLE));
    let refused = RenameResponse::failure(CHARACTER_NAME, CONFIRM, reason::NAME_UNAVAILABLE);
    assert_eq!(game.answers(), [refused]);
    assert_eq!((game.bag(), game.disconnected()), ((false, 2), false));
    game.send(CHARACTER_NAME, CONFIRM, None);
    assert_eq!(game.jobs(), 0, "a confirmation is good for one attempt");
    // A name checked for the character cannot become the name of the guild.
    game.checked("New");
    let permit = ticket(2, Kind::Guild.permits()[0], 1);
    let player = game.player;
    game.app.world_mut().entity_mut(player).insert(bag(&[(20, permit)]));
    game.send(GUILD_NAME, CONFIRM, None);
    assert_eq!(game.jobs(), 0);
}

#[test]
fn unusable_requests_are_refused_without_a_query() {
    let mut game = game();
    for name in ["", "x", "Thirteenchars", "Two Words", "[GM]Lin"] {
        game.send(CHARACTER_NAME, CHECK, Some(name));
        let refused = RenameResponse::failure(CHARACTER_NAME, CHECK, reason::NAME_UNAVAILABLE);
        assert_eq!(game.answers(), [refused], "{name:?}");
    }
    game.send(GUILD_NAME, START, None);
    assert_eq!(game.answers(), [RenameResponse::failure(GUILD_NAME, START, reason::NO_PERMIT)]);
    let player = game.player;
    let other = game.app.world_mut().spawn_empty().id();
    *game.app.world_mut().resource_mut::<Parties>() = Parties::for_test(&[player, other], 0);
    game.send(CHARACTER_NAME, START, None);
    assert_eq!(game.answers(), [RenameResponse::failure(CHARACTER_NAME, START, reason::IN_PARTY)]);
    game.send(JOB_ALIAS, START, None);
    game.send(CHARACTER_NAME, 4, None);
    assert!(game.answers().is_empty());
    assert_eq!(game.jobs(), 0);
}

#[test]
fn distance_death_and_the_switch_stop_requests() {
    type Change = fn(&mut World, Entity);
    let changes: [Change; 4] = [
        |world, _| world.resource_mut::<GameConfig>().systems.renaming = false,
        |world, player| world.get_mut::<Health>(player).unwrap().reduce(1000),
        |world, player| world.get_mut::<PlayerInventory>(player).unwrap().quest_pending = true,
        |world, player| {
            let place = GlobalPosition(cgmath::Vector3::new(4000.0, 0.0, 2000.0));
            world.entity_mut(player).insert(Position::new(place, Heading(0.0)));
        },
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut game = game();
        let player = game.player;
        change(game.app.world_mut(), player);
        game.send(CHARACTER_NAME, START, None);
        assert_eq!((game.jobs(), game.answers().len()), (0, 0), "case {i}");
    }
}

#[test]
fn an_unknown_result_keeps_the_bag_locked() {
    let mut game = game();
    game.checked("New");
    game.send(CHARACTER_NAME, CONFIRM, None);
    // A repeated confirmation does not start a second change.
    game.send(CHARACTER_NAME, CONFIRM, None);
    assert_eq!(game.jobs(), 1);
    game.settle(Outcome::Reload);
    assert_eq!(game.bag(), (true, 2));
    assert!(game.answers().is_empty() && game.disconnected());
}

#[test]
fn an_unreachable_database_changes_nothing() {
    let mut game = game();
    game.checked("New");
    game.send(CHARACTER_NAME, CONFIRM, None);
    let started = std::time::Instant::now();
    while game.jobs() > 0 {
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
        game.app.update();
    }
    let refused = RenameResponse::failure(CHARACTER_NAME, CONFIRM, reason::NAME_UNAVAILABLE);
    assert_eq!(game.answers(), [refused]);
    assert_eq!((game.bag(), game.disconnected()), ((false, 2), false));
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses temporary tables that are rolled back"]
async fn names_and_permits_change_together() -> Result<(), sqlx::Error> {
    let pool = PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE characters(id int primary key,server_id int,charname text,deletion_end timestamptz) ON COMMIT DROP;
         INSERT INTO characters VALUES(1,1,'Old'),(2,1,'Taken'),(3,2,'Elsewhere');
         CREATE UNIQUE INDEX ON characters(server_id,lower(charname));
         CREATE TEMP TABLE character_items(character_id int,slot smallint,item_obj_id int,amount smallint) ON COMMIT DROP;
         CREATE TEMP TABLE personal_mail(recipient int,sender text) ON COMMIT DROP;
         INSERT INTO personal_mail VALUES(2,'Old'),(3,'Old'),(1,'Taken');
         CREATE TEMP TABLE local_guild(id int,server_id int,name text) ON COMMIT DROP;
         INSERT INTO local_guild VALUES(1,1,'First'),(2,1,'Second');
         CREATE TEMP TABLE local_guild_member(guild_id int,character_id int,grade int) ON COMMIT DROP;
         INSERT INTO local_guild_member VALUES(1,1,3),(1,2,1);",
    )
    .execute(&mut *tx)
    .await?;
    let live = bag(&[(20, ticket(1, Kind::Character.permits()[0], 2))]);
    let permit = || Kind::Character.permit(&live).unwrap();
    assert_eq!(write(&mut tx, Kind::Character, 1, "New", permit()).await?, Outcome::Reload, "no stored permit");
    sqlx::query("INSERT INTO character_items VALUES(1,$1,1,2)")
        .bind(i16::from(silkroad_agent_persistence::storage_slot(20)))
        .execute(&mut *tx)
        .await?;
    let taken = Outcome::Refused(reason::NAME_UNAVAILABLE);
    assert_eq!(write(&mut tx, Kind::Character, 1, "tAKEN", permit()).await?, taken);
    assert_eq!(write(&mut tx, Kind::Character, 1, "Old", permit()).await?, taken);
    assert_eq!(refusal(&mut tx, Kind::Character, 1, "OLD").await?, None);
    assert_eq!(write(&mut tx, Kind::Character, 1, "Elsewhere", permit()).await?, Outcome::Done);
    let left: i16 = sqlx::query_scalar("SELECT amount FROM character_items").fetch_one(&mut *tx).await?;
    assert_eq!(left, 1);
    let senders: Vec<String> =
        sqlx::query_scalar("SELECT sender FROM personal_mail ORDER BY recipient").fetch_all(&mut *tx).await?;
    assert_eq!(senders, ["Taken", "Elsewhere", "Old"]);

    assert_eq!(refusal(&mut tx, Kind::Guild, 2, "").await?, Some(reason::NOT_MASTER));
    assert_eq!(refusal(&mut tx, Kind::Guild, 1, "").await?, None);
    assert_eq!(refusal(&mut tx, Kind::Guild, 1, "second").await?, Some(reason::GUILD_NAME_UNAVAILABLE));
    let live = bag(&[(20, ticket(1, Kind::Guild.permits()[0], 1))]);
    let permit = Kind::Guild.permit(&live).unwrap();
    assert_eq!(write(&mut tx, Kind::Guild, 1, "Third", permit).await?, Outcome::Done);
    let name: String = sqlx::query_scalar("SELECT name FROM local_guild WHERE id=1").fetch_one(&mut *tx).await?;
    assert_eq!(name, "Third");
    tx.rollback().await
}
