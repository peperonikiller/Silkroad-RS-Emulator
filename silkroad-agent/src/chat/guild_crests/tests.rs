use super::super::fixture::received;
use super::super::guild_extras::tests::{app as base, ask, master};
use super::*;
use crate::game::spend_item::{bag, ticket};
use silkroad_game_base::Item;
use silkroad_protocol::local_guild::GuildState;
use skrillax_server::DetachedPeer;
use std::sync::Arc;
use tokio::runtime::Runtime;

const SLOT: u8 = 20;

fn app(runtime: &Arc<Runtime>, on: bool) -> App {
    let mut app = base(runtime, true);
    app.world_mut().resource_mut::<GameConfig>().systems.guild_crests = on;
    install(&mut app);
    app
}

fn crest_item(ref_id: u32, params: [isize; 4]) -> Item {
    let mut item = ticket(ref_id, "ITEM_ETC_GUILD_CREST", 1);
    let mut reference = item.reference.clone();
    reference.common.type_id = CREST_ITEM;
    reference.params = params;
    item.reference = Box::leak(Box::new(reference));
    item
}

fn owner(app: &mut App, params: [isize; 4]) -> (Entity, DetachedPeer) {
    let (entity, peer) = master(app, 1, 9, 0.0);
    app.world_mut().entity_mut(entity).insert(bag(&[(SLOT, crest_item(9268, params))]));
    (entity, peer)
}

/// With the flags that the client leaves in the low four bits.
fn using(extra: Vec<u8>) -> ItemUseRequest {
    let mut type_id = CREST_ITEM.to_packed_le_bytes();
    type_id[0] |= 0x0c;
    ItemUseRequest { slot: SLOT, type_id, extra }
}

fn has_item(app: &App, player: Entity) -> bool {
    claims_item_use(app.world().get::<PlayerInventory>(player).unwrap(), &using(vec![]))
}

fn answer(app: &mut App, outcome: Outcome) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<Crests>().jobs[0].result = rx;
    tx.send(outcome).unwrap();
    app.update();
}

fn error(peer: &DetachedPeer) -> u16 {
    match received::<ItemUseResponse>(peer).pop() {
        Some(ItemUseResponse::Failure { error_code }) => error_code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_item_decides_and_the_picture_has_one_size() {
    let picture = [7; CREST_BYTES];
    let guild = Order::read([1, 1, 0, 0], &picture).unwrap();
    assert_eq!(guild, Order { kind: Kind::Guild, picture: Some(Box::new(picture)) });
    assert_eq!(Order::read([2, 2, 0, 0], &[]), Some(Order { kind: Kind::Alliance, picture: None }));
    for (params, extra) in [
        ([1, 1, 0, 0], &picture[..255]),
        ([1, 1, 0, 0], &[7; 257]),
        ([1, 1, 0, 0], &[]),
        ([1, 2, 0, 0], &picture),
        ([3, 1, 0, 0], &picture),
        ([-1, 1, 0, 0], &picture),
        ([1, 3, 0, 0], &[]),
    ] {
        assert_eq!(Order::read(params, extra), None);
    }
}

#[test]
fn while_the_switch_is_off_nothing_is_answered() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, false);
    let (player, peer) = owner(&mut app, [1, 1, 0, 0]);
    ask(&mut app, player, using(vec![7; CREST_BYTES]));
    ask(&mut app, player, CrestRequest { kind: GUILD_CREST, guild: 9 });
    let crests = app.world().resource::<Crests>();
    assert!(peer.sent().is_none() && crests.jobs.is_empty() && crests.readings.is_empty());
}

#[test]
fn the_item_is_used_up_only_after_the_commit() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = owner(&mut app, [1, 1, 0, 0]);
    ask(&mut app, player, using(vec![7; CREST_BYTES]));
    assert!(peer.sent().is_none() && has_item(&app, player));
    assert!(app.world().get::<PlayerInventory>(player).unwrap().busy());
    // A second use waits.
    ask(&mut app, player, using(vec![7; CREST_BYTES]));
    assert_eq!(error(&peer), BUSY);
    assert_eq!(app.world().resource::<Crests>().jobs.len(), 1);
    answer(&mut app, Outcome::Done);
    let type_id = using(vec![]).type_id;
    let used = ItemUseResponse::Success { slot: SLOT, remaining_amount: 0, type_id };
    assert_eq!(received::<ItemUseResponse>(&peer), [used]);
    assert!(!has_item(&app, player) && !app.world().get::<PlayerInventory>(player).unwrap().busy());
}

#[test]
fn a_refused_crest_keeps_the_item_and_a_lost_commit_disconnects() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = owner(&mut app, [1, 2, 0, 0]);
    ask(&mut app, player, using(vec![]));
    answer(&mut app, Outcome::Refused);
    assert_eq!(error(&peer), INVALID_ITEM);
    assert!(has_item(&app, player) && !app.world().get::<PlayerInventory>(player).unwrap().busy());
    ask(&mut app, player, using(vec![]));
    answer(&mut app, Outcome::Reload);
    assert_eq!(app.world().resource::<Messages<ClientDisconnectedEvent>>().len(), 1);
    assert!(app.world().get::<PlayerInventory>(player).unwrap().busy());
}

#[test]
fn wrong_pictures_and_other_members_are_refused() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = owner(&mut app, [1, 1, 0, 0]);
    ask(&mut app, player, using(vec![7; 255]));
    assert_eq!(error(&peer), INVALID_ITEM);
    ask(&mut app, player, ItemUseRequest { type_id: [0; 4], ..using(vec![7; CREST_BYTES]) });
    assert_eq!(error(&peer), INVALID_ITEM);
    app.world_mut().resource_mut::<Queue>().remember(player, GuildState { guild: 9, grade: 2, ..default() });
    ask(&mut app, player, using(vec![7; CREST_BYTES]));
    assert_eq!(error(&peer), INVALID_ITEM);
    assert!(app.world().resource::<Crests>().jobs.is_empty() && has_item(&app, player));
}

fn show_me(app: &mut App, player: Entity, kind: u8, guild: u32) {
    app.world_mut().write_message(PlayerInputEvent::new(player, CrestRequest { kind, guild }));
}

/// Replaces the answer of the database to the first reading.
fn picture(app: &mut App, result: Result<Option<CrestReply>, sqlx::Error>) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.world_mut().resource_mut::<Crests>().readings[0].result = rx;
    tx.send(result).unwrap();
    app.update();
}

fn waiting(app: &App) -> usize {
    app.world().resource::<Crests>().waiting.values().map(VecDeque::len).sum()
}

fn reading(app: &App) -> usize {
    app.world().resource::<Crests>().readings.len()
}

fn advance(app: &mut App, time: Duration) {
    app.world_mut().resource_mut::<Time>().advance_by(time);
    app.update();
}

fn crest(kind: u8) -> CrestReply {
    CrestReply::Success { kind, number: 6, pixels: [7; CREST_BYTES], guild: "Dawn".into() }
}

#[test]
fn pictures_are_read_once_and_the_rest_waits() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    for guild in [9, 9, 0, u32::MAX] {
        show_me(&mut app, player, GUILD_CREST, guild);
    }
    show_me(&mut app, player, 3, 9);
    app.update();
    assert_eq!((reading(&app), waiting(&app)), (1, 0));
    picture(&mut app, Ok(Some(crest(GUILD_CREST))));
    assert_eq!(received::<CrestReply>(&peer), [crest(GUILD_CREST)]);
    // The client never asks again, so nothing below the limit is dropped.
    for guild in 100..100 + MAX_WAITING as u32 + 50 {
        show_me(&mut app, player, ALLIANCE_CREST, guild);
    }
    app.update();
    let first = PICTURE_BURST as usize - 1;
    assert_eq!((reading(&app), waiting(&app)), (first, MAX_WAITING - first));
    // The same ones again, one of them read and one waiting.
    show_me(&mut app, player, ALLIANCE_CREST, 100);
    show_me(&mut app, player, ALLIANCE_CREST, 300);
    app.update();
    assert_eq!(waiting(&app), MAX_WAITING - first);
    app.world_mut().resource_mut::<Crests>().readings.clear();
    advance(&mut app, PICTURE_INTERVAL * 3);
    assert_eq!((reading(&app), waiting(&app)), (3, MAX_WAITING - first - 3));
    let next = app.world().resource::<Crests>().readings[0].crest;
    assert_eq!(next, (Kind::Alliance, 100 + first as i32), "in the order of the requests");
    app.world_mut().despawn(player);
    app.update();
    assert_eq!(waiting(&app), 0);
}

#[test]
fn a_failed_read_is_repeated_a_few_times() {
    let runtime = Arc::new(Runtime::new().unwrap());
    let mut app = app(&runtime, true);
    let (player, peer) = master(&mut app, 1, 9, 0.0);
    show_me(&mut app, player, ALLIANCE_CREST, 9);
    app.update();
    picture(&mut app, Err(sqlx::Error::PoolTimedOut));
    assert_eq!((reading(&app), waiting(&app)), (0, 1), "not at once");
    advance(&mut app, READ_AGAIN);
    picture(&mut app, Ok(Some(crest(ALLIANCE_CREST))));
    assert_eq!(received::<CrestReply>(&peer), [crest(ALLIANCE_CREST)]);
    assert_eq!((reading(&app), waiting(&app)), (0, 0));
    // No crest is an answer of the database and not an error.
    show_me(&mut app, player, ALLIANCE_CREST, 10);
    app.update();
    picture(&mut app, Ok(None));
    assert_eq!((reading(&app), waiting(&app)), (0, 0));
    show_me(&mut app, player, GUILD_CREST, 9);
    app.update();
    for _ in 1..MAX_READS {
        picture(&mut app, Err(sqlx::Error::PoolTimedOut));
        advance(&mut app, READ_AGAIN);
        assert_eq!(reading(&app), 1);
    }
    picture(&mut app, Err(sqlx::Error::PoolTimedOut));
    assert_eq!((reading(&app), waiting(&app)), (0, 0));
    assert!(peer.sent().is_none());
}

#[tokio::test]
#[ignore = "requires a local PostgreSQL connection, uses only temporary tables"]
async fn crest_and_item_are_stored_together() -> Result<(), sqlx::Error> {
    let pool = sqlx::PgPool::connect(&std::env::var("DATABASE_URL").unwrap()).await?;
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(
        "CREATE TEMP TABLE local_guild (id integer PRIMARY KEY, name varchar(16), level smallint DEFAULT 3);
         CREATE TEMP TABLE local_guild_member (character_id integer PRIMARY KEY, guild_id integer, grade smallint);
         CREATE TEMP TABLE local_alliance (id integer PRIMARY KEY, leader integer);
         CREATE TEMP TABLE local_alliance_guild (guild_id integer PRIMARY KEY, alliance_id integer);
         CREATE TEMP TABLE character_items (character_id integer, slot smallint, item_obj_id integer, amount smallint);
         INSERT INTO local_guild VALUES (9, 'Dawn', 3), (10, 'Dusk', 5);
         INSERT INTO local_guild_member VALUES (1, 9, 3), (2, 9, 2), (3, 10, 3);
         INSERT INTO local_alliance VALUES (4, 9);
         INSERT INTO local_alliance_guild VALUES (9, 4), (10, 4);
         INSERT INTO character_items VALUES (1, 20, 9268, 1), (2, 20, 9268, 1), (3, 20, 9268, 1);",
    )
    .execute(&mut *tx)
    .await?;
    let sql = include_str!("../../../../migrations/20261229000015_guild_crests.sql");
    let sql = sql.replace("CREATE TABLE", "CREATE TEMP TABLE").replace("CREATE SEQUENCE", "CREATE TEMP SEQUENCE");
    sqlx::raw_sql(&sql).execute(&mut *tx).await?;
    let item = Spend::at(&bag(&[(SLOT, crest_item(9268, [1, 1, 0, 0]))]), SLOT, |_| true).unwrap();
    let picture = Some(Box::new([7; CREST_BYTES]));
    let guild = Order { kind: Kind::Guild, picture: picture.clone() };
    assert_eq!(store::write(&mut tx, 2, 9, &guild, item).await?, Outcome::Refused);
    let alliance = Order { kind: Kind::Alliance, picture };
    assert_eq!(store::write(&mut tx, 3, 10, &alliance, item).await?, Outcome::Refused, "does not lead");
    assert_eq!(store::write(&mut tx, 1, 9, &guild, item).await?, Outcome::Refused, "level 3");
    sqlx::query("UPDATE local_guild SET level = 4 WHERE id = 9").execute(&mut *tx).await?;
    assert_eq!(store::write(&mut tx, 1, 9, &alliance, item).await?, Outcome::Refused, "level 4");
    assert_eq!(store::write(&mut tx, 1, 9, &guild, item).await?, Outcome::Done);
    sqlx::query("UPDATE local_guild SET level = 5 WHERE id = 9").execute(&mut *tx).await?;
    assert_eq!(store::write(&mut tx, 1, 9, &guild, item).await?, Outcome::Refused, "delete the old one first");
    // The item is gone, so the caller has to roll back.
    assert_eq!(store::write(&mut tx, 1, 9, &alliance, item).await?, Outcome::Reload);
    let shown = store::read(&mut tx, Kind::Guild, 9).await?;
    assert!(matches!(&shown, Some(CrestReply::Success { kind: 1, guild, .. }) if guild == "Dawn"));
    // The request names a guild, and the answer carries the name of this guild.
    for (guild, name) in [(9, "Dawn"), (10, "Dusk")] {
        let shown = store::read(&mut tx, Kind::Alliance, guild).await?;
        assert!(matches!(&shown, Some(CrestReply::Success { kind: 2, guild, .. }) if guild == name));
    }
    assert!(store::read(&mut tx, Kind::Alliance, 4).await?.is_none(), "4 is the alliance");
    assert!(store::read(&mut tx, Kind::Guild, 10).await?.is_none());
    // An older crest of a small guild can go.
    sqlx::raw_sql(
        "UPDATE local_guild SET level = 1 WHERE id = 9; INSERT INTO character_items VALUES (1, 20, 9268, 1);",
    )
    .execute(&mut *tx)
    .await?;
    let delete = Order { kind: Kind::Guild, picture: None };
    assert_eq!(store::write(&mut tx, 1, 9, &delete, item).await?, Outcome::Done);
    tx.rollback().await
}
