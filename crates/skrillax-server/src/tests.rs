use super::*;
use skrillax_packet::Packet;
use skrillax_serde::{ByteSize, Deserialize, Serialize};
use skrillax_stream::handshake::{HandshakePacketRegistryExt, PassiveSecuritySetup};
use tokio::io::AsyncReadExt;

#[derive(Clone, Debug, Packet, ByteSize, Serialize, Deserialize)]
#[packet(opcode = 0x4243)]
struct Ping {
    number: u32,
    padding: String,
}

impl Ping {
    fn new(number: u32) -> Self {
        Ping {
            number,
            padding: String::new(),
        }
    }
}

type ClientStream = (SilkroadStreamRead<OwnedReadHalf>, SilkroadStreamWrite<OwnedWriteHalf>);

/// Runs one connection over a real local socket, exactly as the accept loop does.
async fn sockets() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
    (listener.accept().await.unwrap().0, client)
}

async fn connect() -> (Connection, ClientStream) {
    let (socket, client) = sockets().await;
    let (inbound_sender, inbound) = bounded(INBOUND_LIMIT);
    let (outbound, outbound_receiver) = bounded(OUTBOUND_LIMIT);
    let cancel = CancellationToken::new();
    let connection = Connection {
        remote_addr: client.local_addr().unwrap(),
        identifier: 1,
        inbound,
        outbound,
        cancel: cancel.clone(),
    };
    let registry = PacketRegistry::builder()
        .register::<Ping>()
        .register_active_handshake()
        .build()
        .unwrap();
    let server = tokio::spawn(Connection::handle(
        socket,
        1,
        registry,
        cancel,
        inbound_sender,
        outbound_receiver,
        Arc::new(|_| {}),
    ));
    let registry = PacketRegistry::builder()
        .register::<Ping>()
        .register_passive_handshake()
        .build()
        .unwrap();
    let (mut reader, mut writer) = client.into_silkroad_stream(registry);
    PassiveSecuritySetup::handle(&mut reader, &mut writer).await.unwrap();
    assert!(server.await.unwrap());
    (connection, (reader, writer))
}

async fn within<T>(future: impl std::future::Future<Output = T>) -> T {
    timeout(Duration::from_secs(20), future).await.expect("took too long")
}

#[tokio::test]
async fn a_full_inbound_queue_slows_the_sender_and_keeps_order() {
    let (connection, (_reader, mut writer)) = connect().await;
    let total = INBOUND_LIMIT as u32 * 4;
    let sender = tokio::spawn(async move {
        for number in 0..total {
            writer.write_packet(Ping::new(number)).await.unwrap();
        }
        writer
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(connection.inbound.len(), INBOUND_LIMIT);
    within(async {
        for number in 0..total {
            let packet = connection.next_async().await.unwrap();
            assert_eq!(packet.as_packet::<Ping>().unwrap().number, number);
        }
    })
    .await;
    assert!(!connection.is_disconnected());
    drop(sender.await.unwrap());
}

#[tokio::test]
async fn a_client_that_never_reads_is_disconnected_without_blocking() {
    let (connection, (mut reader, _writer)) = connect().await;
    let packet = Ping {
        number: 0,
        padding: "x".repeat(4000),
    };
    let started = std::time::Instant::now();
    let sent = (0..OUTBOUND_LIMIT * 20)
        .take_while(|_| connection.send(packet.clone()).is_ok())
        .count();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(sent >= OUTBOUND_LIMIT, "a full burst must fit, {sent} did");
    assert!(connection.is_disconnected());
    assert!(connection.send(Ping::new(1)).is_err());
    within(async { while reader.next_packet().await.is_ok() {} }).await;
}

#[test]
fn a_burst_up_to_the_limit_fits_and_the_next_packet_disconnects() {
    let (connection, peer) = Connection::detached();
    for number in 0..OUTBOUND_LIMIT as u32 {
        connection.send(Ping::new(number)).unwrap();
    }
    assert!(!peer.is_cancelled());
    assert!(connection.send(Ping::new(0)).is_err());
    assert!(peer.is_cancelled());
    assert_eq!(peer.sent().unwrap().as_packet::<Ping>().unwrap().number, 0);
    assert!(connection.send(Ping::new(0)).is_err(), "stays closed when space frees up");
}

#[tokio::test]
async fn releasing_a_connection_delivers_queued_packets_then_closes_the_socket() {
    let (connection, (mut reader, _writer)) = connect().await;
    for number in 0..100 {
        connection.send(Ping::new(number)).unwrap();
    }
    let cancel = connection.cancel.clone();
    drop(connection);
    within(async {
        for number in 0..100 {
            let packet = reader.next_packet().await.unwrap();
            assert_eq!(packet.as_packet::<Ping>().unwrap().number, number);
        }
        // The client never closes its side. The server must do so by itself.
        assert!(reader.next_packet().await.is_err());
        cancel.cancelled().await;
    })
    .await;
}

#[tokio::test]
async fn cancelling_a_blocked_reader_ends_it() {
    let (connection, (_reader, mut writer)) = connect().await;
    let sender = tokio::spawn(async move {
        for number in 0..INBOUND_LIMIT as u32 * 2 {
            if writer.write_packet(Ping::new(number)).await.is_err() {
                break;
            }
        }
        writer
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    connection.cancel.cancel();
    within(async { while !connection.inbound.is_disconnected() || !connection.outbound.is_disconnected() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    } })
    .await;
    drop(sender.await.unwrap());
}

async fn handshake_only(cancel: CancellationToken) -> (JoinHandle<bool>, TcpStream) {
    let (socket, client) = sockets().await;
    let (inbound, _) = bounded(1);
    let (_, outbound) = bounded(1);
    let registry = PacketRegistry::builder().register_active_handshake().build().unwrap();
    let task = tokio::spawn(Connection::handle(
        socket,
        1,
        registry,
        cancel,
        inbound,
        outbound,
        Arc::new(|_| {}),
    ));
    (task, client)
}

#[tokio::test]
async fn a_silent_client_is_dropped_after_the_handshake_timeout() {
    let (task, mut client) = handshake_only(CancellationToken::new()).await;
    // The server speaks first. Never answer.
    let mut hello = [0; 1];
    client.read_exact(&mut hello).await.unwrap();
    tokio::time::pause();
    tokio::time::advance(HANDSHAKE_TIMEOUT + Duration::from_secs(1)).await;
    assert!(!task.await.unwrap());
    tokio::time::resume();
    within(async { while matches!(client.read(&mut [0; 256]).await, Ok(1..)) {} }).await;
}

#[tokio::test]
async fn stopping_the_server_ends_a_pending_handshake() {
    let cancel = CancellationToken::new();
    let (task, mut client) = handshake_only(cancel.clone()).await;
    cancel.cancel();
    assert!(!within(task).await.unwrap());
    within(async { while matches!(client.read(&mut [0; 256]).await, Ok(1..)) {} }).await;
}

#[tokio::test]
async fn an_unreadable_packet_is_skipped_and_the_next_one_arrives() {
    let (connection, (_reader, mut writer)) = connect().await;
    // Text in a Windows code page, then a packet that ends too early.
    for data in [&[1u8, 0, 0, 0, 1, 0, 0xe9][..], &[1, 0]] {
        let packet = skrillax_packet::OutgoingPacket::Simple {
            opcode: Ping::ID,
            data: data.to_vec().into(),
        };
        writer.write(packet).await.unwrap();
    }
    writer.write_packet(Ping::new(7)).await.unwrap();
    let packet = within(connection.next_async()).await.unwrap();
    assert_eq!(packet.as_packet::<Ping>().unwrap().number, 7);
    assert!(!connection.is_disconnected());
}
