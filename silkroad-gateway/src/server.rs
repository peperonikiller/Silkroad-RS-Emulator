use crate::client::Client;
use crate::login::LoginProvider;
use crate::news::NewsCacheAsync;
use crate::patch::Patcher;
use crate::protocol::GatewayPacketRegistryExt;
use crate::AgentServerManager;
use silkroad_gateway_protocol::BasePacketRegistryExt;
use skrillax_server::Server;
use skrillax_stream::handshake::HandshakePacketRegistryExt;
use skrillax_stream::registry::PacketRegistry;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

const TCP_PING_SERVER_PORT: u16 = 0x32BD; // 12989 - CTcpPingClient (0xA107) in sro_client.exe v1.696
const UDP_PING_SERVER_PORT: u16 = 0x3DEA; // 15850 - CUdpPingClient (0xA106) in sro_client.exe v1.696

#[derive(Clone)]
pub(crate) struct GatewayServer {
    news: Arc<Mutex<NewsCacheAsync>>,
    patcher: Arc<Patcher>,
    socket: SocketAddr,
    cancellation: CancellationToken,
    login_provider: Arc<LoginProvider>,
    agent_servers: AgentServerManager,
}

impl GatewayServer {
    pub fn new(
        socket: SocketAddr,
        cancel: CancellationToken,
        news: NewsCacheAsync,
        patcher: Patcher,
        login_provider: LoginProvider,
        agent_servers: AgentServerManager,
    ) -> Self {
        GatewayServer {
            news: Arc::new(Mutex::new(news)),
            cancellation: cancel,
            socket,
            patcher: Arc::new(patcher),
            login_provider: Arc::new(login_provider),
            agent_servers,
        }
    }

    pub async fn run(self, local_test_port: Option<u16>) -> Result<(), io::Error> {
        if let Some(port) = local_test_port {
            // Public traffic may also arrive via a loopback proxy. Never infer
            // the requested handoff from the peer address of the main listener.
            let mut local = self.clone();
            local.socket = SocketAddr::from(([127, 0, 0, 1], port));
            local.agent_servers.use_local_handoff();
            tokio::try_join!(local.listen(false), self.listen(true))?;
            return Ok(());
        }
        self.listen(true).await
    }

    async fn listen(self, primary: bool) -> Result<(), io::Error> {
        let server = Server::new(
            self.socket,
            PacketRegistry::builder()
                .register_gateway_packets()
                .register_active_handshake()
                .register_base_packets()
                .build()
                .expect("Should be able to build registry."),
        )?;
        info!(address = %self.socket, "Server up and accepting clients.");
        if primary {
            let tcp_ping_addr = SocketAddr::new(self.socket.ip(), TCP_PING_SERVER_PORT);
            tokio::spawn(run_tcp_ping_responder(tcp_ping_addr, self.cancellation.child_token()));
            let udp_ping_addr = SocketAddr::new(self.socket.ip(), UDP_PING_SERVER_PORT);
            tokio::spawn(run_udp_ping_responder(udp_ping_addr, self.cancellation.child_token()));
            skrillax_server::management::report_managed_ready();
        }
        while let Some(connection) = tokio::select! {
            connected = server.await_client() => Some(connected),
            _ = self.cancellation.cancelled() => None
        } {
            debug!(
                id = connection.id(),
                socket = ?connection.remote_address(),
                "Accepted client"
            );
            let socket_cancel = self.cancellation.child_token();
            let news = self.news.clone();
            let patcher = self.patcher.clone();
            let login_provider = self.login_provider.clone();
            let agent_servers = self.agent_servers.clone();
            tokio::spawn(Client::handle_client(
                connection,
                socket_cancel,
                news,
                patcher,
                login_provider,
                agent_servers,
            ));
        }
        Ok(())
    }
}

/// Responds to sro_client.exe v1.696 TCP ping probes (0x005E8530 / 0x005E8C30):
/// Client sends 14 bytes: [0x0E, 0x00, 'R', 'E', 'Q', 0x00, seq(4B), ts(4B)]
/// Server replies 14 bytes: [0x0E, 0x00, 'A', 'C', 'K', 0x00, seq(4B), ts(4B)]
async fn run_tcp_ping_responder(addr: SocketAddr, cancel: CancellationToken) {
    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => {
            info!(%addr, "TCP ping responder listening.");
            listener
        },
        Err(err) => {
            warn!(%addr, %err, "Failed to bind TCP ping responder; client ping bar may appear offline.");
            return;
        },
    };
    loop {
        let accepted = tokio::select! {
            res = listener.accept() => res,
            _ = cancel.cancelled() => break,
        };
        let Ok((mut stream, _)) = accepted else { continue };
        tokio::spawn(async move {
            let mut buf = [0u8; 14];
            loop {
                if stream.read_exact(&mut buf).await.is_err() {
                    break;
                }
                if &buf[2..6] == b"REQ\0" {
                    buf[2..6].copy_from_slice(b"ACK\0");
                    if stream.write_all(&buf).await.is_err() {
                        break;
                    }
                } else {
                    break;
                }
            }
        });
    }
}

/// Responds to sro_client.exe v1.696 UDP ping probes (0x005E6060 / 0x005E60B0) on port 15850 (0x3DEA):
/// Client sends 16 bytes: ['R', 'E', 'Q', 0x00, pad(4B), ts_lo(4B), ts_hi(4B)]
/// Server replies 16 bytes: ['A', 'C', 'K', 0x00, pad(4B), ts_lo(4B), ts_hi(4B)]
async fn run_udp_ping_responder(addr: SocketAddr, cancel: CancellationToken) {
    let socket = match UdpSocket::bind(addr).await {
        Ok(socket) => {
            info!(%addr, "UDP ping responder listening.");
            socket
        },
        Err(err) => {
            warn!(%addr, %err, "Failed to bind UDP ping responder; server-list ping bar may appear offline.");
            return;
        },
    };
    let mut buf = [0u8; 64];
    loop {
        let received = tokio::select! {
            res = socket.recv_from(&mut buf) => res,
            _ = cancel.cancelled() => break,
        };
        let Ok((len, peer)) = received else { continue };
        if len >= 16 && &buf[0..4] == b"REQ\0" {
            buf[0..4].copy_from_slice(b"ACK\0");
            let _ = socket.send_to(&buf[..16], peer).await;
        }
    }
}
