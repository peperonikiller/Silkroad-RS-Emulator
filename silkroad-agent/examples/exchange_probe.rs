//! Two-socket smoke test against a disposable local agent. Requires two
//! short-lived test reservations. Never use credentials from a play server.
use pk2_sync::sync::readonly::Pk2;
use silkroad_data::{characterdata::load_character_map, itemdata::load_item_map};
use silkroad_definitions::type_id::{ObjectItem, ObjectType};
use silkroad_protocol::inventory::{CheckTradesAllowed, TradesAllowedResponse};
use silkroad_protocol::{
    auth::{AuthRequest, AuthResponse, AuthResult},
    character::{CharacterJoinRequest, CharacterJoinResponse, CharacterJoinResult, FinishLoading},
    exchange::*,
    inventory::{
        InventoryItemData, InventoryOperation, InventoryOperationError, InventoryOperationRequest as Op,
        InventoryOperationResponseData as Ack, InventoryOperationResult as ResultPacket,
    },
    party::{InvitationAnswer, PartyInvitation},
    spawn::{register_ref_id, CharacterSpawn, CharacterSpawnEnd, CharacterSpawnStart},
    world::CharacterFinished,
    IdentityInformation,
};
use skrillax_packet::Packet;
use skrillax_stream::{
    handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup},
    registry::PacketRegistry,
    stream::{InStreamError, SilkroadStreamRead, SilkroadStreamWrite, SilkroadTcpExt},
};
use std::time::Duration;
use tokio::net::{
    tcp::{OwnedReadHalf, OwnedWriteHalf},
    TcpStream,
};

#[path = "exchange_probe/bundle.rs"]
mod bundle;

type Reader = SilkroadStreamRead<OwnedReadHalf>;
type Writer = SilkroadStreamWrite<OwnedWriteHalf>;
type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

struct Peer {
    reader: Reader,
    writer: Writer,
    uid: u32,
    weapon: bool,
}

async fn receive<T: Packet + 'static>(reader: &mut Reader) -> T {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            match reader.next_packet().await {
                Ok(packet) if packet.opcode() == T::ID => return packet.into_packet::<T>().unwrap(),
                Ok(packet) if matches!(packet.opcode(), 0x3080 | 0x3085..=0x308C | 0xB081..=0xB084 | 0xB034) => {
                    panic!("expected {:04X}, received {:04X}", T::ID, packet.opcode())
                },
                Ok(_) | Err(InStreamError::UnmatchedOpcode(_)) => continue,
                Err(err) => panic!("reading opcode {:04x}: {err:?}", T::ID),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout on {:04X}", T::ID))
}

async fn join(east: bool, transferred: bool, full: bool, bundle: Option<bundle::Step>) -> TestResult<Peer> {
    let addr = "127.0.0.1:25780";
    let (name, key) = if east {
        ("TradeEast", "SR_TRADE_EAST")
    } else {
        ("TradeWest", "SR_TRADE_WEST")
    };
    let token = std::env::var(format!("{key}_TOKEN"))?.parse()?;
    let username = std::env::var(format!("{key}_USER"))?;
    let name = name.to_owned();
    let registry = PacketRegistry::builder()
        .register_passive_handshake()
        .register::<IdentityInformation>()
        .register::<AuthRequest>()
        .register::<AuthResponse>()
        .register::<CharacterJoinRequest>()
        .register::<CharacterJoinResponse>()
        .register::<CharacterSpawnStart>()
        .register::<CharacterSpawn>()
        .register::<CharacterSpawnEnd>()
        .register::<FinishLoading>()
        .register::<CharacterFinished>()
        .register_incoming::<PartyInvitation>()
        .register_outgoing::<InvitationAnswer>()
        .register_incoming::<CheckTradesAllowed>()
        .register_outgoing::<TradesAllowedResponse>()
        .register::<InventoryOperation>()
        .register::<ResultPacket>()
        .register_outgoing::<ExchangeInvite>()
        .register_outgoing::<ExchangeCancel>()
        .register_outgoing::<ExchangeApprove>()
        .register_outgoing::<ExchangeConfirm>()
        .register_incoming::<ExchangeInviteResponse>()
        .register_incoming::<ExchangeConfirmResponse>()
        .register_incoming::<ExchangeApproveResponse>()
        .register_incoming::<ExchangeCancelResponse>()
        .register_incoming::<ExchangeStarted>()
        .register_incoming::<ExchangePeerConfirmed>()
        .register_incoming::<ExchangeCompleted>()
        .register_incoming::<ExchangeCancelled>()
        .register_incoming::<ExchangePeerUpdate>()
        .register_incoming::<ExchangeSnapshot>()
        .build()?;
    let (mut reader, mut writer) = TcpStream::connect(addr).await?.into_silkroad_stream(registry);
    silkroad_protocol::wire_entity::WireEntityCatalog::install(&reader.context());
    PassiveSecuritySetup::handle(&mut reader, &mut writer).await?;
    writer
        .write_packet(IdentityInformation::new("SR_Client".into(), 0))
        .await?;
    let _: IdentityInformation = receive(&mut reader).await;
    writer
        .write_packet(AuthRequest {
            token,
            username,
            password: String::new(),
            unknown: 0,
            mac_bytes: [0; 6],
        })
        .await?;
    let auth: AuthResponse = receive(&mut reader).await;
    assert!(matches!(auth.result, AuthResult::Success { .. }));
    writer
        .write_packet(CharacterJoinRequest {
            character_name: name.clone(),
        })
        .await?;
    let join: CharacterJoinResponse = receive(&mut reader).await;
    assert!(matches!(join.result, CharacterJoinResult::Success));
    let _: CharacterSpawnStart = receive(&mut reader).await;
    let spawn: CharacterSpawn = receive(&mut reader).await;
    assert_eq!(spawn.character_name, name);
    reader.context().set(ExchangeViewer(spawn.unique_id));

    let items = &spawn.inventory.items.as_ref().unwrap().inner;
    if let Some(step) = bundle {
        step.check(east, items, spawn.gold);
    } else if full && !east {
        assert_eq!(items.len(), 32);
        for at in (18..=48).filter(|&slot| slot != 19) {
            let filler = &items.iter().find(|item| item.slot == at).unwrap().content_data;
            assert_eq!(filler.res_id, 4);
            assert_eq!(filler.expendable_data.as_ref().unwrap().stack_size, 1);
        }
    } else {
        assert_eq!(items.len(), 2);
    }
    let slot = |at| items.iter().find(|i| i.slot == at).unwrap();
    let (gold, has_weapon, at) = match (east, transferred) {
        (true, false) => (500, true, 19),
        (false, false) => (150, false, 17),
        (true, true) => (425, false, 18),
        (false, true) => (225, true, 18),
    };
    if bundle.is_none() {
        assert_eq!(spawn.gold, gold);
    }
    check_item(slot(at), has_weapon);
    let potion = &slot(if east { 17 } else { 19 }).content_data;
    assert_eq!(potion.res_id, 4);
    assert_eq!(
        potion.expendable_data.as_ref().unwrap().stack_size,
        if east { 17 } else { 3 }
    );
    let _: CharacterSpawnEnd = receive(&mut reader).await;
    writer.write_packet(FinishLoading).await?;
    let _: CharacterFinished = receive(&mut reader).await;
    let _: CheckTradesAllowed = receive(&mut reader).await;
    if east {
        writer.write_packet(TradesAllowedResponse::Allowed).await?;
    }
    println!("PASS {name} loaded with expected bag and {} gold", spawn.gold);
    Ok(Peer {
        reader,
        writer,
        uid: spawn.unique_id,
        weapon: has_weapon,
    })
}

fn check_item(item: &InventoryItemData, weapon: bool) {
    let data = &item.content_data;
    if weapon {
        assert_eq!(data.res_id, 10775);
        let eq = data.equipment_data.as_ref().unwrap();
        assert_eq!((eq.plus_level, eq.variance, eq.durability), (3, 528, 42));
    } else {
        assert_eq!(data.res_id, 62);
        assert_eq!(data.expendable_data.as_ref().unwrap().stack_size, 80);
    }
}

async fn start(a: &mut Peer, b: &mut Peer, answer: u8) -> TestResult<()> {
    a.writer.write_packet(ExchangeInvite { target: b.uid }).await?;
    assert!(matches!(receive(&mut b.reader).await,PartyInvitation::Exchange{inviter} if inviter==a.uid));
    b.writer.write_packet(InvitationAnswer::Accept { answer }).await?;
    let response: ExchangeInviteResponse = receive(&mut a.reader).await;
    if answer == 1 {
        assert_eq!(response, ExchangeInviteResponse::Success { peer: b.uid });
        assert_eq!(receive::<ExchangeStarted>(&mut b.reader).await.peer, a.uid);
    } else {
        assert_eq!(response, ExchangeInviteResponse::Failure { reason: 0x1828 });
    }
    Ok(())
}

async fn edit(a: &mut Peer, b: &mut Peer, data: Op) -> TestResult<()> {
    a.writer.write_packet(InventoryOperation { data }).await?;
    let ResultPacket::Success(response) = receive(&mut a.reader).await else {
        panic!("edit was denied")
    };
    match (data, response) {
        (
            Op::OfferItem { inventory_slot },
            Ack::OfferItem {
                inventory_slot: s,
                trade_slot: 0,
            },
        ) if s == inventory_slot => {
            let ExchangeSnapshot::Local(own) = receive(&mut a.reader).await else {
                panic!("expected owner's offer")
            };
            assert_eq!((own.owner, own.rows.len()), (a.uid, 1));
            assert_eq!((own.rows[0].inventory_slot, own.rows[0].item.slot), (inventory_slot, 0));
            check_item(&own.rows[0].item, a.weapon);
            let ExchangePeerUpdate::Item(item) = receive(&mut b.reader).await else {
                panic!("missing item")
            };
            assert_eq!(item.slot, 0);
            check_item(&item, a.weapon);
        },
        (Op::OfferGold { amount }, Ack::OfferGold { amount: v }) if v == amount => {
            assert!(matches!(receive(&mut b.reader).await,ExchangePeerUpdate::Gold{amount:n} if n==amount));
        },
        (Op::RemoveOffer { trade_slot: 0 }, Ack::RemoveOffer { trade_slot: 0 }) => {
            let ExchangeSnapshot::Local(own) = receive(&mut a.reader).await else {
                panic!("expected empty owner grid")
            };
            assert!(own.owner == a.uid && own.rows.is_empty());
            let ExchangeSnapshot::Peer(list) = receive(&mut b.reader).await else {
                panic!("expected empty peer grid")
            };
            assert_eq!(list.owner, a.uid);
            assert!(list.rows.is_empty());
        },
        _ => panic!("unexpected edit acknowledgement"),
    }
    Ok(())
}

async fn confirm(a: &mut Peer, b: &mut Peer) -> TestResult<()> {
    a.writer.write_packet(ExchangeConfirm).await?;
    assert_eq!(
        receive::<ExchangeConfirmResponse>(&mut a.reader).await,
        ExchangeConfirmResponse::Success
    );
    let _: ExchangePeerConfirmed = receive(&mut b.reader).await;
    Ok(())
}
async fn approve(a: &mut Peer, success: bool) -> TestResult<()> {
    a.writer.write_packet(ExchangeApprove).await?;
    let reply: ExchangeApproveResponse = receive(&mut a.reader).await;
    assert_eq!(reply == ExchangeApproveResponse::Success, success);
    Ok(())
}

// The two clients have independent TCP streams. Record which side actually
// heard from the server, rather than treating a refused invitation as silence.
// The scheduler test covers the deterministic same-frame case.
async fn preference_race(a: &mut Peer, b: &mut Peer) -> TestResult<()> {
    let mut prompted = [0; 2];
    for _ in 0..6 {
        for allow in [true, false] {
            b.writer
                .write_packet(if allow {
                    TradesAllowedResponse::Allowed
                } else {
                    TradesAllowedResponse::Disallowed
                })
                .await?;
            a.writer.write_packet(ExchangeInvite { target: b.uid }).await?;
            let denied = ExchangeInviteResponse::Failure { reason: 0x1828 };
            tokio::select! {
                invitation = receive::<PartyInvitation>(&mut b.reader) => {
                    assert!(matches!(invitation, PartyInvitation::Exchange { inviter } if inviter == a.uid));
                    prompted[usize::from(allow)] += 1;
                    b.writer.write_packet(InvitationAnswer::Accept { answer: 0 }).await?;
                    assert_eq!(receive::<ExchangeInviteResponse>(&mut a.reader).await, denied);
                },
                response = receive::<ExchangeInviteResponse>(&mut a.reader) => {
                    assert_eq!(response, denied);
                },
            }
            // Let a late reply on the other socket drain before the next pair.
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }
    println!("Preference changes immediately before invitations. 3080 after allow {}/6, after refusal {}/6. All 12 ended with B081 refusal.", prompted[1], prompted[0]);
    Ok(())
}

// Block exactly the test sword row so that a real disconnect is observed
// after both approvals but before COMMIT. The probe never writes to SQL.
// Observe the actual lock chain instead of relying on sleeps.
async fn wait_for_lock(pool: &sqlx::PgPool, blocker: i32, prefix: &str) -> TestResult<i32> {
    let pid = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let blocked: Option<i32> = sqlx::query_scalar(
                // The logout update can queue behind an earlier stat save
                // already waiting for the same character. Follow the chain.
                "WITH RECURSIVE blocked(pid) AS (
                    SELECT $1::int
                    UNION
                    SELECT a.pid FROM pg_stat_activity a JOIN blocked b
                      ON b.pid=ANY(pg_blocking_pids(a.pid))
                    WHERE a.datname=current_database() AND a.wait_event_type='Lock'
                 )
                 SELECT pid FROM pg_stat_activity JOIN blocked USING(pid)
                 WHERE pid<>$1 AND query LIKE $2 LIMIT 1",
            )
            .bind(blocker)
            .bind(prefix)
            .fetch_optional(pool)
            .await?;
            if let Some(pid) = blocked {
                return Ok::<_, sqlx::Error>(pid);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .map_err(|_| "Expected a blocked fixture operation")??;
    Ok(pid)
}

async fn fixture_pool() -> TestResult<sqlx::PgPool> {
    let connect: sqlx::postgres::PgConnectOptions = std::env::var("SILKROAD_TEST_DATABASE_URL")?
        .parse()
        .map_err(|_| "Invalid disposable database address")?;
    if connect.get_host() != "127.0.0.1" || connect.get_port() != 55432 || connect.get_socket().is_some() {
        return Err("Use only the disposable loopback database on port 55432".into());
    }
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(2)
        .connect_with(connect)
        .await?;
    Ok(pool)
}

// Deliberately fail the last item move after both wallet updates and the
// first row move. The disposable fixture must install its own check first.
async fn rollback(east: &mut Peer, west: &mut Peer) -> TestResult<()> {
    let pool = fixture_pool().await?;
    let installed: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM pg_constraint WHERE conrelid='character_items'::regclass
          AND conname='probe_reject_sword' AND contype='c')",
    )
    .fetch_one(&pool)
    .await?;
    if !installed {
        return Err("Missing isolated rollback fixture constraint".into());
    }
    start(east, west, 1).await?;
    edit(east, west, Op::OfferItem { inventory_slot: 18 }).await?;
    edit(west, east, Op::OfferItem { inventory_slot: 18 }).await?;
    edit(east, west, Op::OfferGold { amount: 25 }).await?;
    edit(west, east, Op::OfferGold { amount: 100 }).await?;
    confirm(east, west).await?;
    confirm(west, east).await?;
    approve(east, true).await?;
    west.writer.write_packet(ExchangeApprove).await?;
    assert_eq!(
        receive::<ExchangeApproveResponse>(&mut west.reader).await,
        ExchangeApproveResponse::Failure { reason: 0x182B }
    );
    for peer in [&mut *east, &mut *west] {
        assert_eq!(receive::<ExchangeCancelled>(&mut peer.reader).await.reason, 0x182B);
    }

    // A fresh invitation and both original item offers must work on the
    // same sockets, without waiting for an account reload.
    start(west, east, 1).await?;
    edit(west, east, Op::OfferItem { inventory_slot: 18 }).await?;
    edit(east, west, Op::OfferItem { inventory_slot: 18 }).await?;
    east.writer.write_packet(ExchangeCancel).await?;
    assert_eq!(
        receive::<ExchangeCancelResponse>(&mut east.reader).await,
        ExchangeCancelResponse::Success
    );
    let _: ExchangeCancelled = receive(&mut west.reader).await;
    println!("PASS failed last row, both cancellations and both original offers on a fresh trade");
    Ok(())
}

async fn disconnect_during_commit(mut east: Peer, mut west: Peer, restore: bool) -> TestResult<()> {
    let pool = fixture_pool().await?;
    let mut gate = pool.begin().await?;
    sqlx::query("SET LOCAL idle_in_transaction_session_timeout = '20s'")
        .execute(&mut *gate)
        .await?;
    sqlx::query("SET LOCAL lock_timeout = '2s'").execute(&mut *gate).await?;
    let sword_owner = if restore { "TradeEast" } else { "TradeWest" };
    let gate_pid: i32 = sqlx::query_scalar(
        "SELECT pg_backend_pid() FROM character_items i
         JOIN characters c ON c.id=i.character_id
         JOIN servers s ON s.identifier=c.server_id
         WHERE s.port=25780 AND s.rpc_port=25337 AND c.charname=$1
         AND i.slot=$2 AND i.item_obj_id=10775 AND i.upgrade_level=3
         AND i.durability=42 AND i.variance=528 FOR UPDATE OF i",
    )
    .bind(sword_owner)
    .bind(if restore { 19_i16 } else { 18_i16 })
    .fetch_one(&mut *gate)
    .await?;

    start(&mut east, &mut west, 1).await?;
    edit(
        &mut east,
        &mut west,
        Op::OfferItem {
            inventory_slot: if restore { 19 } else { 18 },
        },
    )
    .await?;
    edit(
        &mut west,
        &mut east,
        Op::OfferItem {
            inventory_slot: if restore { 17 } else { 18 },
        },
    )
    .await?;
    edit(
        &mut east,
        &mut west,
        Op::OfferGold {
            amount: if restore { 100 } else { 25 },
        },
    )
    .await?;
    edit(
        &mut west,
        &mut east,
        Op::OfferGold {
            amount: if restore { 25 } else { 100 },
        },
    )
    .await?;
    confirm(&mut east, &mut west).await?;
    confirm(&mut west, &mut east).await?;
    approve(&mut east, true).await?;
    west.writer.write_packet(ExchangeApprove).await?;
    let agent_pid = wait_for_lock(&pool, gate_pid, "SELECT id, slot, item_obj_id%").await?;

    println!("PASS observed the settlement waiting on the original sword row");
    // Neither new submissions nor cancellation can undo the stored ticket.
    // A premature completion or final acknowledgement also fails receive().
    east.writer.write_packet(ExchangeCancel).await?;
    assert!(matches!(
        receive::<ExchangeCancelResponse>(&mut east.reader).await,
        ExchangeCancelResponse::Failure { .. }
    ));
    approve(&mut west, false).await?;
    let (mut survivor, leaving) = if restore { (east, west) } else { (west, east) };
    drop(leaving);
    wait_for_lock(&pool, agent_pid, "UPDATE characters SET last_logout%").await?;
    gate.rollback().await?;
    if !restore {
        assert_eq!(
            receive::<ExchangeApproveResponse>(&mut survivor.reader).await,
            ExchangeApproveResponse::Success
        );
    }
    let _: ExchangeCompleted = receive(&mut survivor.reader).await;
    approve(&mut survivor, false).await?;
    println!(
        "PASS settlement held, cancel and duplicate rejected, logout blocked behind both approvals, survivor completed"
    );
    Ok(())
}

#[tokio::main]
async fn main() -> TestResult<()> {
    let mode = std::env::args()
        .nth(1)
        .expect("specify a probe mode from docs/player-trading.md");
    let bundle = bundle::Step::parse(&mode);
    assert!(
        bundle.is_some()
            || matches!(
                mode.as_str(),
                "cancel"
                    | "disconnect"
                    | "settle"
                    | "rollback"
                    | "preferences"
                    | "commit-drop"
                    | "commit-restore"
                    | "verify"
                    | "full"
                    | "verify-full"
            )
    );
    let pk2 = Pk2::open_readonly(std::env::var("SR_JOIN_MEDIA")?, "169841")?;
    let items = load_item_map(&pk2)?;
    silkroad_protocol::runtime::initialize_stone_ids(
        items.iter().map(|item| (item.common.ref_id, item.common.type_id)),
    );
    silkroad_protocol::runtime::initialize_equipment_ids(
        items
            .iter()
            .filter(|item| {
                matches!(
                    ObjectType::from_type_id(&item.common.type_id),
                    Some(ObjectType::Item(ObjectItem::Equippable(_) | ObjectItem::Pet(_)))
                )
            })
            .map(|item| item.common.ref_id)
            .collect::<std::collections::HashSet<_>>(),
    );
    let chars = load_character_map(&pk2)?;
    register_ref_id(
        items
            .iter()
            .map(|entry| &entry.common)
            .chain(chars.iter().map(|entry| &entry.common))
            .filter_map(|entry| ObjectType::from_type_id(&entry.type_id).map(|kind| (entry.ref_id, kind)))
            .collect(),
    );

    let full = mode == "full" || mode == "verify-full";
    let transferred =
        bundle.is_some() || matches!(mode.as_str(), "verify" | "preferences" | "commit-drop" | "rollback");
    let mut a = join(true, transferred, full, bundle).await?;
    let mut b = join(false, transferred, full, bundle).await?;
    if let Some(step) = bundle {
        b.writer.write_packet(TradesAllowedResponse::Allowed).await?;
        return step.run(&mut a, &mut b).await;
    }
    tokio::time::sleep(Duration::from_millis(650)).await;
    if mode == "preferences" {
        return preference_race(&mut a, &mut b).await;
    }
    // West has not replied yet. Unanswered and explicit refusal must
    // both keep the shared 3080 prompt closed.
    a.writer.write_packet(ExchangeInvite { target: b.uid }).await?;
    assert_eq!(
        receive::<ExchangeInviteResponse>(&mut a.reader).await,
        ExchangeInviteResponse::Failure { reason: 0x1828 }
    );
    b.writer.write_packet(TradesAllowedResponse::Disallowed).await?;
    tokio::time::sleep(Duration::from_millis(200)).await;
    a.writer.write_packet(ExchangeInvite { target: b.uid }).await?;
    assert_eq!(
        receive::<ExchangeInviteResponse>(&mut a.reader).await,
        ExchangeInviteResponse::Failure { reason: 0x1828 }
    );
    b.writer.write_packet(TradesAllowedResponse::Allowed).await?;
    tokio::time::sleep(Duration::from_millis(200)).await;
    start(&mut a, &mut b, 0).await?;
    println!("PASS 3536 query, missing reply, 3537 refusal and opt-in");
    if mode == "rollback" {
        return rollback(&mut a, &mut b).await;
    }
    if matches!(mode.as_str(), "commit-drop" | "commit-restore") {
        return disconnect_during_commit(a, b, mode == "commit-restore").await;
    }
    if mode == "verify" || mode == "verify-full" {
        return Ok(());
    }
    start(&mut a, &mut b, 1).await?;
    println!("PASS disabled invitations, decline and acceptance");
    edit(&mut a, &mut b, Op::OfferItem { inventory_slot: 19 }).await?;
    a.writer
        .write_packet(InventoryOperation {
            data: Op::Move {
                source: 19,
                target: 18,
                amount: 1,
            },
        })
        .await?;
    assert!(matches!(
        receive(&mut a.reader).await,
        ResultPacket::Failure(InventoryOperationError::Busy)
    ));
    edit(&mut a, &mut b, Op::RemoveOffer { trade_slot: 0 }).await?;
    edit(&mut b, &mut a, Op::OfferItem { inventory_slot: 17 }).await?;
    edit(&mut a, &mut b, Op::OfferItem { inventory_slot: 19 }).await?;
    for data in [Op::OfferGold { amount: 501 }, Op::OfferItem { inventory_slot: 19 }] {
        a.writer.write_packet(InventoryOperation { data }).await?;
        assert!(matches!(receive(&mut a.reader).await, ResultPacket::Failure(_)));
    }
    edit(&mut a, &mut b, Op::OfferGold { amount: 90 }).await?;
    edit(&mut b, &mut a, Op::OfferGold { amount: 25 }).await?;
    confirm(&mut a, &mut b).await?;
    confirm(&mut b, &mut a).await?;
    approve(&mut a, true).await?;
    edit(&mut a, &mut b, Op::OfferGold { amount: 100 }).await?;
    approve(&mut b, false).await?;
    println!("PASS bag hold, item refresh, two gold offers and reconfirmation required");
    if mode == "cancel" {
        b.writer.write_packet(ExchangeCancel).await?;
        assert_eq!(
            receive::<ExchangeCancelResponse>(&mut b.reader).await,
            ExchangeCancelResponse::Success
        );
        let _: ExchangeCancelled = receive(&mut a.reader).await;
        approve(&mut a, false).await?;
    } else if mode == "disconnect" {
        drop(b);
        let _: ExchangeCancelled = receive(&mut a.reader).await;
        approve(&mut a, false).await?;
    } else {
        confirm(&mut a, &mut b).await?;
        confirm(&mut b, &mut a).await?;
        approve(&mut a, true).await?;
        approve(&mut a, false).await?;
        if full {
            approve(&mut b, false).await?;
            for peer in [&mut a, &mut b] {
                assert_eq!(receive::<ExchangeCancelled>(&mut peer.reader).await.reason, 0x1822);
            }
        } else {
            approve(&mut b, true).await?;
            let _: ExchangeCompleted = receive(&mut b.reader).await;
            let _: ExchangeCompleted = receive(&mut a.reader).await;
        }
        approve(&mut b, false).await?;
    }
    println!("PASS {mode} and stale approval rejection");
    Ok(())
}
