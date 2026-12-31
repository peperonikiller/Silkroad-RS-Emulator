use kanal::{bounded, unbounded, AsyncReceiver, AsyncSender, ReceiveError, Receiver, SendError, Sender};
use skrillax_packet::PacketError;
use skrillax_stream::packet::SerdeContext;
use skrillax_stream::registry::PacketRegistry;
use skrillax_stream::stream::{
    DynamicPacket, InStreamError, OutStreamError, SilkroadStreamRead, SilkroadStreamWrite, SilkroadTcpExt,
};
use std::fmt::Debug;
use std::io::{self, ErrorKind};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::{timeout, timeout_at, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{debug, instrument, trace, warn};

mod handshake;
mod log_limit;
pub mod management;
mod record;

pub use log_limit::LogLimit;

/// Packets decoded but not yet handled, per client. Once full, the reader stops
/// taking data from the socket and TCP slows the sender down. A real client
/// sends a handful of packets per second, so this holds many seconds of input.
pub const INBOUND_LIMIT: usize = 128;

/// Packets queued for one client. World entry sends every visible entity in one
/// group (three packets), so it needs tens of packets plus one appearance update
/// per visible player. A crowd of several hundred players moving and fighting
/// adds a few hundred per second. This leaves room for several seconds of that
/// on a stalled link, on top of the socket buffers. The empty queue costs about
/// 160 KiB of address space per client.
pub const OUTBOUND_LIMIT: usize = 4096;

/// The client answers the handshake automatically, so this only has to cover
/// two round trips on a poor link.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

/// A peer that accepts no data for this long is gone or refuses to read.
const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// Time to deliver what is still queued after the server let go of a client.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(5);

static STREAM_IDENTIFIER: AtomicU64 = AtomicU64::new(1);

type ContextInitializer = Arc<dyn Fn(&SerdeContext) + Send + Sync>;

#[derive(Clone)]
pub struct Connection {
    remote_addr: SocketAddr,
    identifier: u64,
    inbound: Receiver<Received>,
    outbound: Sender<DynamicPacket>,
    cancel: CancellationToken,
}

/// A decoded packet and the payload length of the frame it arrived in.
pub struct Received {
    pub packet: DynamicPacket,
    pub length: usize,
}

/// The network side of a [`Connection::detached`] connection.
#[doc(hidden)]
pub struct DetachedPeer {
    inbound: Sender<Received>,
    outbound: Receiver<DynamicPacket>,
    cancel: CancellationToken,
}

impl DetachedPeer {
    /// Queues a packet as if the client had sent it. False when the queue is full.
    pub fn push<S: Into<DynamicPacket>>(&self, packet: S) -> bool {
        let packet = packet.into();
        self.inbound
            .try_send(Received { packet, length: 0 })
            .unwrap_or(false)
    }

    /// Takes the next packet that the server sent.
    pub fn sent(&self) -> Option<DynamicPacket> {
        self.outbound.try_recv().ok().flatten()
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}

impl Connection {
    /// A connection without a socket, to drive server systems in tests.
    #[doc(hidden)]
    pub fn detached() -> (Self, DetachedPeer) {
        let (inbound_sender, inbound) = bounded(INBOUND_LIMIT);
        let (outbound, outbound_receiver) = bounded(OUTBOUND_LIMIT);
        let cancel = CancellationToken::new();
        let connection = Connection {
            remote_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            identifier: STREAM_IDENTIFIER.fetch_add(1, Ordering::SeqCst),
            inbound,
            outbound,
            cancel: cancel.clone(),
        };
        let peer = DetachedPeer {
            inbound: inbound_sender,
            outbound: outbound_receiver,
            cancel,
        };
        (connection, peer)
    }

    pub fn next(&self) -> Result<Option<DynamicPacket>, ReceiveError> {
        Ok(self.next_received()?.map(|received| received.packet))
    }

    pub fn next_received(&self) -> Result<Option<Received>, ReceiveError> {
        self.inbound.try_recv()
    }

    pub async fn next_async(&self) -> Result<DynamicPacket, ReceiveError> {
        Ok(self.inbound.as_async().recv().await?.packet)
    }

    /// Queues a packet without ever waiting. A client that lets its queue fill
    /// up is disconnected, since dropping single packets would desynchronize it.
    pub fn send<S: Into<DynamicPacket> + Debug>(&self, packet: S) -> Result<(), SendError> {
        if self.cancel.is_cancelled() {
            return Err(SendError::Closed);
        }
        debug!("Sending packet: {:?}", packet);
        if self.outbound.try_send(packet.into())? {
            return Ok(());
        }
        warn!(
            identifier = self.identifier,
            limit = OUTBOUND_LIMIT,
            "Client does not keep up with outgoing packets, disconnecting."
        );
        self.cancel.cancel();
        Err(SendError::Closed)
    }

    pub fn id(&self) -> u64 {
        self.identifier
    }

    /// Stop both halves of this transport without discarding its owner's world state.
    pub fn close_transport(&self) {
        self.cancel.cancel();
    }

    pub fn is_disconnected(&self) -> bool {
        self.cancel.is_cancelled() || self.inbound.is_disconnected() || self.outbound.is_disconnected()
    }

    pub fn remote_address(&self) -> SocketAddr {
        self.remote_addr
    }

    #[instrument(skip(socket, registry, inbound, outbound, cancel, initialize_context))]
    async fn handle(
        socket: TcpStream,
        identifier: u64,
        registry: PacketRegistry,
        cancel: CancellationToken,
        inbound: Sender<Received>,
        outbound: Receiver<DynamicPacket>,
        initialize_context: ContextInitializer,
    ) -> bool {
        let recorder = socket
            .peer_addr()
            .ok()
            .and_then(|peer| record::Recorder::from_environment(peer, identifier));
        let (mut reader, mut writer) = socket.into_silkroad_stream(registry);
        initialize_context(&reader.context());
        // Returning drops both halves, which closes the socket.
        let handshake = tokio::select! {
            _ = cancel.cancelled() => return false,
            result = timeout(HANDSHAKE_TIMEOUT, handshake::accept(&mut reader, &mut writer)) => result,
        };
        match handshake {
            Ok(Ok(())) => {},
            Ok(Err(err)) => {
                warn!(%err, reason = %handshake::failure(&err), "Failed to finish handshake.");
                return false;
            },
            Err(_) => {
                debug!("Handshake timed out.");
                return false;
            },
        }

        if let Some(recorder) = recorder {
            let received = recorder.clone();
            reader.on_after_read(move |packet, _| received.received(packet.opcode(), packet.data()));
            writer.on_before_write(move |packet, _| recorder.sent(packet));
        }

        let outbound = outbound.to_async();
        let inbound = inbound.to_async();
        let send_cancel = cancel.clone();
        tokio::spawn(Self::handle_send(writer, outbound, identifier, send_cancel));
        tokio::spawn(Self::handle_receive(reader, inbound, identifier, cancel));
        true
    }

    #[instrument(skip(writer, outbound_receiver, cancel))]
    async fn handle_send(
        mut writer: SilkroadStreamWrite<OwnedWriteHalf>,
        outbound_receiver: AsyncReceiver<DynamicPacket>,
        identifier: u64,
        cancel: CancellationToken,
    ) {
        // The reader has no other way to learn that nobody handles its packets
        // anymore. Both halves must be dropped for the socket to close.
        let _stop_reader = cancel.clone().drop_guard();
        let mut drain_until = None;
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    return;
                }
                recv = outbound_receiver.recv() => {
                    let Ok(packet) = recv else {
                        return;
                    };
                    let mut deadline = Instant::now() + WRITE_TIMEOUT;
                    if outbound_receiver.is_disconnected() {
                        deadline = *drain_until.get_or_insert_with(|| Instant::now() + DRAIN_TIMEOUT);
                    }
                    let written = tokio::select! {
                        _ = cancel.cancelled() => return,
                        written = timeout_at(deadline, writer.write_packet(packet)) => written,
                    };
                    let Ok(written) = written else {
                        debug!(identifier, "Client stopped accepting data.");
                        return;
                    };

                    match written {
                        Ok(_) => {},
                        Err(OutStreamError::IoError(io_error)) => {
                            cancel.cancel();
                            if matches!(io_error.kind(), ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset) {
                                trace!(identifier, "Connection was closed by the peer.");
                            } else {
                                warn!(identifier, %io_error, "Encountered some I/O error in connection.");
                            }
                            return;
                        },
                        Err(OutStreamError::Framing(_)) => {
                            warn!(identifier, "Tried to send an encrypted packet, but encryption was not set up.");
                        },
                        Err(OutStreamError::UnknownOpcode(opcode)) => {
                            warn!(identifier, opcode, "Tried to send an unknown opcode.");
                        },
                        Err(OutStreamError::PacketError(e)) => {
                            warn!(identifier, %e);
                        },
                        Err(OutStreamError::DynamicPacketType(e)) => {
                            warn!(identifier, %e);
                        }
                    }
                }
            }
        }
    }

    #[instrument(skip(reader, inbound_sender, cancel))]
    async fn handle_receive(
        mut reader: SilkroadStreamRead<OwnedReadHalf>,
        inbound_sender: AsyncSender<Received>,
        identifier: u64,
        cancel: CancellationToken,
    ) {
        let frame_length = Arc::new(AtomicUsize::new(0));
        let last_length = frame_length.clone();
        reader.on_after_read(move |frame, _| last_length.store(frame.data().len(), Ordering::Relaxed));
        let mut unknown = LogLimit::default();
        let mut unreadable = LogLimit::default();
        loop {
            tokio::select! {
                _ = cancel.cancelled() => {
                    return;
                }
                recv = reader.next_packet() => {
                    match recv {
                        Ok(packet) => {
                            let length = frame_length.load(Ordering::Relaxed);
                            // Waits while the queue is full, so the socket is not read either.
                            let sent = tokio::select! {
                                _ = cancel.cancelled() => return,
                                sent = inbound_sender.send(Received { packet, length }) => sent,
                            };
                            if sent.is_err() {
                                return;
                            }
                        },
                        Err(InStreamError::EndOfStream) => {
                            debug!("Disconnected.");
                            return;
                        },
                        Err(InStreamError::UnmatchedOpcode(opcode)) => {
                            if let Some(suppressed) = unknown.permit(std::time::Instant::now()) {
                                let length = frame_length.load(Ordering::Relaxed);
                                warn!(opcode = %format_args!("{opcode:#06x}"), length, suppressed, "Encountered unknown opcode.");
                            }
                            continue;
                        },
                        // The frame is complete and already removed, so the next packet is
                        // intact. A name with letters outside ASCII arrives in the code page
                        // of the client and ends here. That must not end the session.
                        Err(InStreamError::PacketError(PacketError::SerializationError(error))) => {
                            if let Some(suppressed) = unreadable.permit(std::time::Instant::now()) {
                                let length = frame_length.load(Ordering::Relaxed);
                                warn!(%error, length, suppressed, "Ignored a packet that could not be read.");
                            }
                            continue;
                        },
                        Err(other) => {
                            warn!(error = %other, "Unexpected error occurred.");
                            cancel.cancel();
                            return;
                        }
                    }
                }
            }
        }
    }
}

struct AsyncServerRunner {
    token: CancellationToken,
    stream_receiver: Receiver<Connection>,
    handle: JoinHandle<()>,
}

impl AsyncServerRunner {
    async fn run(
        listener: TcpListener,
        packet_registry: PacketRegistry,
        cancel_token: CancellationToken,
        connection_sender: Sender<Connection>,
        initialize_context: ContextInitializer,
    ) {
        loop {
            tokio::select! {
                _ = cancel_token.cancelled() => break,
                accepted = listener.accept() => {
                    match accepted {
                        Ok((socket, addr)) => {
                            let identifier = STREAM_IDENTIFIER.fetch_add(1, Ordering::SeqCst);
                            let (inbound_sender, inbound_receiver) = bounded(INBOUND_LIMIT);
                            let (outbound_sender, outbound_receiver) = bounded(OUTBOUND_LIMIT);
                            let child = cancel_token.child_token();
                            let connection = Connection {
                                remote_addr: addr,
                                identifier,
                                inbound: inbound_receiver,
                                outbound: outbound_sender,
                                cancel: child.clone(),
                            };

                            let packet_registry = packet_registry.clone();
                            let connection_sender = connection_sender.clone();
                            let initialize_context = initialize_context.clone();
                            tokio::spawn(async move {
                                if Connection::handle(
                                    socket,
                                    identifier,
                                    packet_registry,
                                    child,
                                    inbound_sender,
                                    outbound_receiver,
                                    initialize_context,
                                ).await {
                                    if let Err(e) = connection_sender.send(connection) {
                                        warn!(%e, "Could not send client over.");
                                    }
                                }
                            });
                            continue;
                        },
                        Err(e) => {
                            warn!(%e, "Could not accept client.")
                        }
                    }
                }
            }
        }
    }
}

pub struct Server {
    listen_addr: SocketAddr,
    async_connector: AsyncServerRunner,
}

impl Server {
    pub fn new(addr: SocketAddr, packet_registry: PacketRegistry) -> Result<Self, io::Error> {
        Self::new_with_context_initializer(addr, packet_registry, |_| {})
    }

    /// Creates a server that initializes each connection's serialization context
    /// before its handshake or packet-processing tasks begin.
    pub fn new_with_context_initializer<F>(
        addr: SocketAddr,
        packet_registry: PacketRegistry,
        initialize_context: F,
    ) -> Result<Self, io::Error>
    where
        F: Fn(&SerdeContext) + Send + Sync + 'static,
    {
        let (sender, receiver) = unbounded();
        let cancel = CancellationToken::new();

        let inner_cancel = cancel.clone();
        let socket = TcpSocket::new_v4()?;
        socket.bind(addr)?;
        let listener = socket.listen(1024)?;
        let initialize_context = Arc::new(initialize_context);
        let join_handle = tokio::spawn(async move {
            AsyncServerRunner::run(listener, packet_registry, inner_cancel, sender, initialize_context).await
        });

        Ok(Self {
            listen_addr: addr,
            async_connector: AsyncServerRunner {
                token: cancel,
                handle: join_handle,
                stream_receiver: receiver,
            },
        })
    }

    pub fn is_running(&self) -> bool {
        !self.async_connector.handle.is_finished()
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.listen_addr
    }

    pub fn stop(&self) {
        self.async_connector.token.cancel();
    }

    pub fn accepted_connections(&self) -> AcceptedClients<'_> {
        AcceptedClients {
            inner: &self.async_connector.stream_receiver,
        }
    }

    pub async fn await_client(&self) -> Connection {
        self.async_connector.stream_receiver.as_async().recv().await.unwrap()
    }
}

pub struct AcceptedClients<'a> {
    inner: &'a Receiver<Connection>,
}

impl Iterator for AcceptedClients<'_> {
    type Item = Connection;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.try_recv().unwrap_or_else(|_| None)
    }
}

#[cfg(test)]
mod tests;
