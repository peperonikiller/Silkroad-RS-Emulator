//! Asking for the Cave of Discipline and paying for it. `instance::cave_tests` has the cave itself.
use super::store::{self, Order, Purse, Settled};
use super::tests::{game, holding};
use super::*;
use crate::comp::gold::GoldPouch;
use crate::game::instance::{CaveCall, CaveFee, Caves};
use silkroad_protocol::fortress::{codes, Manage, ManageReply};
use skrillax_server::DetachedPeer;

const OPEN: Manage = Manage::OpenCave { fortress: 1 };
const ENTER: Manage = Manage::EnterCave { fortress: 1 };

fn asked(app: &mut App, player: Entity, action: Manage) {
    app.world_mut().resource_mut::<Work>().attempts = Throttle::new(5, Duration::from_secs(1));
    super::tests::ask(app, player, action);
}

fn calls(app: &mut App) -> Vec<CaveCall> {
    app.world_mut().resource_mut::<Messages<CaveCall>>().drain().collect()
}

/// Members 1 (the master) and 2 of the guild that owns Jangan, and a stranger.
fn people(app: &mut App) -> [(Entity, DetachedPeer); 3] {
    let people = [(1, 7, 3), (2, 7, 0), (3, 9, 3)].map(|(id, guild, grade)| {
        let (player, peer) = super::tests::visitor(app, id, Some(guild));
        let state = silkroad_protocol::local_guild::GuildState { guild, grade, ..default() };
        app.world_mut().resource_mut::<Queue>().remember(player, state);
        (player, peer)
    });
    app.update();
    for (_, peer) in &people {
        while peer.sent().is_some() {}
    }
    people
}

fn replies(peer: &DetachedPeer) -> Vec<ManageReply> {
    crate::chat::fixture::received(peer)
}

fn refused(kind: u8, error: u16) -> Vec<ManageReply> {
    vec![ManageReply::Refused { kind, error }]
}

#[test]
fn only_the_master_opens_and_only_members_enter() {
    let (mut app, _runtime) = game(true);
    app.world_mut().resource_mut::<Caves>().open_for_test(None);
    let [(master, pm), (member, ps), (stranger, po)] = people(&mut app);
    asked(&mut app, member, OPEN);
    assert_eq!(replies(&ps), refused(0x1e, codes::NOT_MASTER));
    asked(&mut app, stranger, OPEN);
    assert_eq!(replies(&po), refused(0x1e, codes::NOT_MASTER));
    asked(&mut app, member, ENTER);
    assert_eq!(replies(&ps), refused(0x1f, codes::NO_CAVE));
    assert!(calls(&mut app).is_empty() && app.world().resource::<Work>().jobs.is_empty());

    super::tests::ask_and_answer(&mut app, master, OPEN, Some(Settled::CaveOpened { guild: 7 }));
    assert_eq!(calls(&mut app), [CaveCall::Open { player: master, fortress: 1, guild: 7 }]);
    assert!(replies(&pm).is_empty(), "the cave answers when it is there");
    super::tests::ask_and_answer(&mut app, master, OPEN, Some(Settled::Refused(codes::NO_MORE_CAVES)));
    assert_eq!((replies(&pm), calls(&mut app)), (refused(0x1e, codes::NO_MORE_CAVES), vec![]));

    app.world_mut().resource_mut::<Caves>().open_for_test(Some((1, 7)));
    asked(&mut app, master, OPEN);
    assert_eq!(replies(&pm), refused(0x1e, codes::CAVE_EXISTS));
    asked(&mut app, member, ENTER);
    let enter = CaveCall::Enter { player: member, character: 2, fortress: 1, guild: 7, paid: false };
    assert_eq!(calls(&mut app), [enter]);
    asked(&mut app, stranger, ENTER);
    assert_eq!((replies(&po), calls(&mut app)), (refused(0x1f, codes::NOT_MASTER), vec![]));

    let look = Manage::Cave { fortress: 1 };
    super::tests::ask_and_answer(&mut app, member, look, Some(Settled::Caves { created: 1 }));
    assert_eq!(replies(&ps), [ManageReply::Cave { created: 1, people: Some(0), paid: false }]);
    // The way out is no question for the manager.
    asked(&mut app, member, Manage::LeaveCave { stale: 1 });
    assert!(replies(&ps).is_empty());
}

#[test]
fn a_war_or_a_new_owner_closes_the_cave() {
    let (mut app, _runtime) = game(true);
    let [(master, peer), ..] = people(&mut app);
    app.world_mut().resource_mut::<Caves>().open_for_test(Some((1, 7)));
    app.update();
    assert!(calls(&mut app).is_empty());
    app.world_mut().resource_mut::<Fortresses>().owned.as_mut().unwrap().insert(1, holding(9, 0));
    app.update();
    assert_eq!(calls(&mut app), [CaveCall::Close { fortress: 1 }]);
    app.world_mut().resource_mut::<Fortresses>().owned.as_mut().unwrap().insert(1, holding(7, 0));
    app.world_mut().resource_mut::<war::Wars>().rage_for_test(1);
    app.update();
    assert_eq!(calls(&mut app), [CaveCall::Close { fortress: 1 }]);
    while peer.sent().is_some() {}
    for (action, kind) in [(OPEN, 0x1e), (ENTER, 0x1f)] {
        asked(&mut app, master, action);
        assert_eq!(replies(&peer), refused(kind, codes::NOT_DURING_WAR));
    }
}

#[test]
fn the_fee_is_taken_once_and_only_after_the_commit() {
    let (mut app, _runtime) = game(true);
    let [(master, pm), (member, ps), _] = people(&mut app);
    let gold = |app: &App, player| app.world().get::<GoldPouch>(player).unwrap().amount();
    let due = |app: &mut App, player| {
        app.world_mut().write_message(CaveFee { player, fortress: 1 });
        app.update();
    };
    due(&mut app, master);
    assert_eq!(replies(&pm), refused(0x1f, codes::GOLD));
    app.world_mut().get_mut::<GoldPouch>(master).unwrap().gain(1_000_000);
    due(&mut app, master);
    due(&mut app, master);
    assert_eq!(replies(&pm), refused(0x1f, codes::WRONG_STATE), "a second request while it is stored");
    assert!(app.world().get::<PlayerInventory>(master).unwrap().busy());
    super::tests::answer(&mut app, Some(Settled::CavePaid { guild: 7 }));
    app.update();
    assert_eq!((gold(&app, master), replies(&pm)), (401_000, vec![]));
    assert!(!app.world().get::<PlayerInventory>(master).unwrap().busy());
    assert_eq!(calls(&mut app), [CaveCall::Enter { player: master, character: 1, fortress: 1, guild: 7, paid: true }]);

    app.world_mut().get_mut::<GoldPouch>(member).unwrap().gain(1_000_000);
    due(&mut app, member);
    super::tests::answer(&mut app, Some(Settled::Refused(codes::GUILD_POINTS)));
    app.update();
    assert_eq!((gold(&app, member), replies(&ps)), (1_001_000, refused(0x1f, codes::GUILD_POINTS)));
    assert!(calls(&mut app).is_empty() && !app.world().get::<PlayerInventory>(member).unwrap().busy());
}

#[tokio::test]
#[ignore = "requires SILKROAD_TEST_DATABASE_URL, uses a schema that is rolled back"]
async fn cave_transactions() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("SILKROAD_TEST_DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE SCHEMA fortress_cave_test; SET LOCAL search_path TO fortress_cave_test;
         CREATE TABLE characters(id int PRIMARY KEY, user_id int, server_id int DEFAULT 1, charname varchar,
           deletion_end timestamptz, gold bigint DEFAULT 1000000);
         INSERT INTO characters(id, user_id, charname) SELECT n, n, 'Player'||n FROM generate_series(1, 10) n;",
    )
    .execute(&mut *tx)
    .await?;
    for migration in [
        include_str!("../../../../migrations/20261219000001_local_guild.sql"),
        include_str!("../../../../migrations/20261227000011_guild_unions.sql"),
        include_str!("../../../../migrations/20261227000016_guild_history.sql"),
        include_str!("../../../../migrations/20261229000026_fortress.sql"),
        include_str!("../../../../migrations/20261231224500_fortress_cave.sql"),
        "ALTER TABLE local_guild ADD COLUMN points integer NOT NULL DEFAULT 0 CHECK (points >= 0);
         INSERT INTO local_guild(id, server_id, name, points) VALUES (1, 1, 'One', 3100), (2, 1, 'Two', 9000);
         INSERT INTO local_guild_member VALUES (1, 1, 3), (2, 1, 0), (3, 2, 3);
         INSERT INTO local_fortress(server_id, fortress_id, guild_id) VALUES (1, 1, 1);",
    ] {
        sqlx::raw_sql(migration).execute(&mut *tx).await?;
    }
    let denied = Settled::Refused(codes::NOT_MASTER);
    assert_eq!(store::apply(&mut tx, 1, 1, 3, &Order::CountCaves).await?, denied);
    assert_eq!(store::apply(&mut tx, 1, 1, 2, &Order::OpenCave).await?, denied);
    for created in 0..2 {
        assert_eq!(store::apply(&mut tx, 1, 1, 2, &Order::CountCaves).await?, Settled::Caves { created });
        assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::OpenCave).await?, Settled::CaveOpened { guild: 1 });
    }
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::OpenCave).await?, Settled::Refused(codes::NO_MORE_CAVES));
    sqlx::query("UPDATE local_fortress_cave SET day = day - 1").execute(&mut *tx).await?;
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::CountCaves).await?, Settled::Caves { created: 0 });
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::OpenCave).await?, Settled::CaveOpened { guild: 1 });
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &Order::CountCaves).await?, Settled::Caves { created: 1 });

    let fee = |account, gold| Order::PayCave(Purse { gold, account });
    assert_eq!(store::apply(&mut tx, 1, 1, 3, &fee(3, 1_000_000)).await?, denied);
    assert_eq!(store::apply(&mut tx, 1, 1, 2, &fee(2, 599_999)).await?, Settled::Refused(codes::GOLD));
    assert_eq!(store::apply(&mut tx, 1, 1, 2, &fee(2, 1_000_000)).await?, Settled::CavePaid { guild: 1 });
    assert_eq!(store::apply(&mut tx, 1, 1, 1, &fee(1, 1_000_000)).await?, Settled::Refused(codes::GUILD_POINTS));
    let left: Vec<i64> = sqlx::query_scalar("SELECT gold FROM characters WHERE id < 3 ORDER BY id").fetch_all(&mut *tx).await?;
    let points: i32 = sqlx::query_scalar("SELECT points FROM local_guild WHERE id = 1").fetch_one(&mut *tx).await?;
    assert_eq!((left, points), (vec![1_000_000, 400_000], 100));
    let Settled::Spending(spent) = store::apply(&mut tx, 1, 1, 1, &Order::Spending).await? else { panic!("no rows") };
    assert_eq!(spent.iter().map(|row| (row.name.as_str(), row.points, row.kind)).collect::<Vec<_>>(), [("Player2", 3_000, 7)]);
    tx.rollback().await
}
