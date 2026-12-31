use super::*;
use skrillax_packet::{Packet, SecurityBytes};
use skrillax_security::handshake::{CheckBytesInitialization, PassiveEncryptionInitializationData};
use skrillax_security::{ActiveHandshake, PassiveHandshake, SecurityFeature, SilkroadSecurityError};
use skrillax_serde::{ByteSize, Deserialize, Serialize};
use skrillax_stream::handshake::{
    HandshakeAccepted, HandshakeChallenge, HandshakeError, HandshakePacketRegistryExt, PassiveSecuritySetup,
};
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

/// Answers a handshake the way the 1.696 client does, including what it uses
/// instead of a zero seed.
async fn official_client(client: TcpStream) -> Result<(), InStreamError> {
    let registry = PacketRegistry::builder().register_passive_handshake().build().unwrap();
    let (mut reader, mut writer) = client.into_silkroad_stream(registry);
    let (opcode, hello) = reader.next().await?.consume();
    assert_eq!((opcode, hello.len(), hello[0]), (handshake::HANDSHAKE_OPCODE, 37, 14));
    let number = |at: usize| u32::from_le_bytes(hello[at..at + 4].try_into().unwrap());
    let long = |at: usize| u64::from_le_bytes(hello[at..at + 8].try_into().unwrap());
    writer.enable_security_checks(Arc::new(official_checks(&hello)));

    let mut setup = PassiveHandshake::default();
    let init = PassiveEncryptionInitializationData {
        seed: long(1),
        handshake_seed: long(17),
        additional_seeds: [number(25), number(29), number(33)],
    };
    let (key, b) = setup.initialize(Some(init)).unwrap().unwrap();
    writer.write_packet(HandshakeChallenge { b, key }).await.unwrap();
    let (opcode, answer) = reader.next().await?.consume();
    assert_eq!((opcode, answer.len(), answer[0]), (handshake::HANDSHAKE_OPCODE, 9, 16));
    setup.finish(u64::from_le_bytes(answer[1..9].try_into().unwrap())).unwrap();
    writer.write_packet(HandshakeAccepted).await.unwrap();
    Ok(())
}

fn official_checks(hello: &[u8]) -> SecurityBytes {
    let number = |at: usize| u32::from_le_bytes(hello[at..at + 4].try_into().unwrap());
    let or = |seed: u32, instead: u32| if seed == 0 { instead } else { seed };
    SecurityBytes::from_seeds(
        or(number(13), handshake::CLIENT_CHECKSUM_FOR_ZERO),
        or(number(9), handshake::CLIENT_COUNT_FOR_ZERO),
    )
}

#[tokio::test]
async fn the_official_client_connects_when_a_random_seed_is_zero() {
    for (count_seed, crc_seed) in [(0, 0), (0, 7), (7, 0), (7, 9)] {
        let (socket, client) = sockets().await;
        let registry = PacketRegistry::builder().register_active_handshake().build().unwrap();
        let (mut reader, mut writer) = socket.into_silkroad_stream(registry);
        let mut setup = ActiveHandshake::default();
        let mut init = setup.initialize(SecurityFeature::all()).unwrap();
        init.checks = Some(CheckBytesInitialization { count_seed, crc_seed });
        let (server, client) = within(async {
            tokio::join!(
                async {
                    let result = handshake::run(&mut reader, &mut writer, setup, init).await;
                    let result = result.map_err(|error| handshake::failure(&error));
                    drop((reader, writer));
                    result
                },
                official_client(client)
            )
        })
        .await;
        assert_eq!(server, Ok(()), "count seed {count_seed}, checksum seed {crc_seed}");
        assert!(client.is_ok());
    }
}

#[test]
fn both_sides_agree_on_the_checks_for_every_seed() {
    let agree = |init| {
        let (hello, server) = handshake::start(init).unwrap();
        assert!(hello[9..13] != [0; 4] && hello[13..17] != [0; 4], "a zero seed was sent");
        let client = official_checks(&hello);
        for _ in 0..4 {
            assert_eq!(server.generate_count_byte(), client.generate_count_byte());
        }
        let checksum = |side: &SecurityBytes| side.checksum_builder().update(b"any packet").digest();
        assert_eq!(checksum(&server), checksum(&client));
    };
    let mut init = ActiveHandshake::default().initialize(SecurityFeature::all()).unwrap();
    for count_seed in 0..=255 {
        for crc_seed in 0..=255 {
            init.checks = Some(CheckBytesInitialization { count_seed, crc_seed });
            agree(init);
        }
    }
    for _ in 0..5000 {
        agree(ActiveHandshake::default().initialize(SecurityFeature::all()).unwrap());
    }
}

#[test]
fn a_logged_handshake_failure_holds_no_key() {
    let error = HandshakeError::SecurityError(SilkroadSecurityError::KeyExchangeMismatch {
        received: 123_456_789,
        calculated: 987_654_321,
    });
    assert_eq!(handshake::failure(&error), "key exchange failed");
}

#[test]
fn a_recording_keeps_local_messages_and_hides_private_ones() {
    use skrillax_packet::OutgoingPacket;
    let folder = std::env::temp_dir().join(format!("skrillax-record-{}", std::process::id()));
    let local = "127.0.0.1:1".parse().unwrap();
    assert!(record::Recorder::create(&folder, "192.0.2.7:1".parse().unwrap(), 1).is_none());
    assert!(!folder.exists());
    let recorder = record::Recorder::create(&folder, local, 7).unwrap();
    recorder.received(0x7021, &[1, 0xAB]);
    for hidden in [0x6103, 0x6102, 0x7025, 0x7580] {
        recorder.received(hidden, b"hunter2");
    }
    recorder.sent(&OutgoingPacket::Massive {
        opcode: 0x3019,
        packets: vec![vec![1, 2].into(), vec![3].into()],
    });
    let file = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    assert!(file.to_string_lossy().ends_with("-7.jsonl"));
    let text = std::fs::read_to_string(file).unwrap();
    let lines: Vec<_> = text.lines().map(|line| line.split_once(',').unwrap().1).collect();
    assert_eq!(lines[0], r#""dir":"in","op":"7021","len":2,"hex":"01ab"}"#);
    assert_eq!(lines[1], r#""dir":"in","op":"6103","len":7}"#);
    assert!(lines[2..5].iter().all(|line| line.ends_with(r#""len":7}"#)));
    assert_eq!(lines[5], r#""dir":"out","op":"3019","len":3,"hex":"010203"}"#);
    std::fs::remove_dir_all(folder).unwrap();
}
