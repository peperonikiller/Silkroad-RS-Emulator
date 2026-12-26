use crate::login::{LoginProvider, LoginResult};
use crate::passcode::PasscodeDecoder;
use crate::patch::PatchInformation;
use crate::{AgentServerManager, NewsCacheAsync, Patcher};
use chrono::{TimeZone, Utc};
use color_eyre::Result;
use silkroad_gateway_protocol::*;
use silkroad_rpc::ReserveResponse;
use skrillax_server::Connection;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::{timeout, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error};

struct LastCredentials {
    first_ping: Option<Instant>,
    username: String,
    password: String,
    shard: u16,
}

pub(crate) struct Client;

/// Names the outcome only. The answer itself holds the session token.
fn reservation_label<E>(result: &std::result::Result<ReserveResponse, E>) -> &'static str {
    match result {
        Ok(ReserveResponse::Success { .. }) => "success",
        Ok(ReserveResponse::Duplicate) => "duplicate",
        Ok(ReserveResponse::Full) => "full",
        Ok(ReserveResponse::NotFound) => "not found",
        Ok(ReserveResponse::Error(_)) => "refused with an error",
        Err(_) => "agent request failed",
    }
}

// Local 1.696 sometimes enters character selection during first-time data
// loading. Both observed crashes were ~10s after 6107. The Rust launcher
// sends 6102 immediately after its bounded (750ms) ping. This is a timing
// workaround, never an identity check. Do not restart it on list refresh.
fn loading_delay(elapsed: Duration) -> Duration {
    if elapsed < Duration::from_secs(1) {
        return Duration::ZERO;
    }
    Duration::from_secs(20).saturating_sub(elapsed)
}

impl Client {
    pub(crate) async fn handle_client(
        connection: Connection,
        cancel: CancellationToken,
        news: Arc<Mutex<NewsCacheAsync>>,
        patcher: Arc<Patcher>,
        login_provider: Arc<LoginProvider>,
        agent_servers: AgentServerManager,
    ) -> Result<()> {
        let source = connection.remote_address().ip();
        let mut last_credentials = None;
        let mut first_ping = None;
        loop {
            tokio::select! {
                res = timeout(Duration::from_secs(300), connection.next_async()) => {
                    let Ok(packet) = res else {
                        break;
                    };
                    let packet = packet?;

                    if packet.as_packet::<KeepAlive>().is_some() {
                    } else if let Some(patch) = packet.as_packet::<PatchRequest>() {
                        match patcher.get_patch_information(&patch.module, patch.version) {
                            PatchInformation::UpToDate => {
                                connection.send(PatchResponse::up_to_date())?;
                            },
                            PatchInformation::RequiresUpdate {
                                files,
                                target_version,
                                origin,
                                host,
                            } => {
                                let response = PatchResponse::error(PatchError::Update {
                                    server_ip: origin,
                                    server_port: 443,
                                    current_version: target_version,
                                    patch_files: files,
                                    http_server: host,
                                });
                                connection.send(response)?;
                            },
                            PatchInformation::Outdated => {
                                connection.send(PatchResponse::error(PatchError::InvalidVersion))?;
                            },
                        }
                    } else if let Some(identity) = packet.as_packet::<IdentityInformation>() {
                        debug!(module = ?identity.module_name, local = identity.locality, "Client application identity");
                        connection.send(IdentityInformation::new("GatewayServer".to_string(),0))?;
                    } else if packet.as_packet::<GatewayNoticeRequest>().is_some() {
                        let mut news = news.lock().await;
                            let news = news.get_news().await;
                            let news = news
                                .iter()
                                .map(|news| GatewayNotice {
                                    subject: news.title.clone(),
                                    article: news.body.clone(),
                                    published: news.date.try_into().expect("Should be able to express date time properly"),
                                })
                                .collect();
                            connection.send(GatewayNoticeResponse::new(news))?;
                    } else if let Some(login) = packet.as_packet::<LoginRequest>() {
                        tracing::info!(shard = login.shard_id, "Gateway LoginRequest (0x610A)");
                        last_credentials = None;
                        let mut creds = LastCredentials {
                            first_ping,
                            username: login.username.clone(),
                            password: String::new(),
                            shard: login.shard_id,
                        };

                        match login_provider.try_login(source, &login.username, &login.password).await {
                            LoginResult::Success(id) => {
                                Self::try_reserve_spot(&connection, &agent_servers, id as u32, &creds).await?
                            },
                            LoginResult::MissingPasscode => {
                                creds.password.clone_from(&login.password);
                                last_credentials = Some(creds);
                                connection.send(PasscodeRequiredResponse::passcode_required())?;
                            },
                            LoginResult::InvalidCredentials { max_attempts, current_attempts } => {
                                connection.send(LoginResponse::error(SecurityError::InvalidCredentials {
                                    max_attempts,
                                    current_attempts,
                                }))?;
                            },
                            LoginResult::Unavailable => {
                                connection.send(LoginResponse::error(SecurityError::Inspection))?;
                            },
                            LoginResult::Blocked => {
                                let response = LoginResponse::error(SecurityError::Blocked {
                                    reason: BlockReason::Punishment {
                                        reason: "You have been blocked.".to_string(),
                                        end: Utc.with_ymd_and_hms(2099, 12, 31, 23, 59, 59).unwrap().try_into().unwrap(),
                                    },
                                });
                                connection.send(response)?;
                            },
                        }
                    } else if let Some(input) = packet.as_packet::<SecurityCodeInput>() {
                        let previous = last_credentials.as_ref();
                        if let Some(previous) = previous {
                            let decoded_passcode =
                                match PasscodeDecoder::get().decode_passcode(input.inner_size, &input.data) {
                                    Some(passcode) => passcode,
                                    None => {
                                        // Maybe this should return a more fitting response code?
                                        // Or should the client just be ditched?
                                        connection.send(SecurityCodeResponse::new(PasscodeAccountStatus::Ok, 2, 1))?;
                                        continue;
                                    },
                                };

                            let result = login_provider
                                .try_login_passcode(source, &previous.username, &previous.password, &decoded_passcode)
                                .await;

                            match result {
                                LoginResult::Success(id) => {
                                    connection.send(SecurityCodeResponse::success())?;
                                    Self::try_reserve_spot(&connection, &agent_servers, id as u32, previous).await?;
                                    last_credentials = None;
                                },
                                LoginResult::MissingPasscode => {
                                    error!("Player entered passcode but we somehow didn't use it.");
                                },
                                LoginResult::InvalidCredentials { .. } => {
                                    connection.send(PasscodeRequiredResponse::passcode_invalid())?;
                                },
                                LoginResult::Unavailable => {
                                    connection.send(LoginResponse::error(SecurityError::Inspection))?;
                                },
                                LoginResult::Blocked => {
                                    connection.send(PasscodeRequiredResponse::passcode_blocked())?;
                                },
                            }
                        }
                    } else if packet.as_packet::<ShardListRequest>().is_some() {
                        let servers = agent_servers.servers().await;
                        let shards = servers.into_iter().map(|server| server.into()).collect();
                        let farms = agent_servers.farms().clone();

                        connection.send(ShardListResponse { farms, shards })?;
                    } else if packet.as_packet::<UdpPingServerRequest>().is_some() {
                        // Verified in sro_client.exe v1.696 (0x010070E9): 0xA106 populates the server-list
                        // ping UI map ([this+0x14C]) and starts CUdpPingClient on UDP port 15850 (0x3DEA).
                        tracing::info!("Client requested UDP ping servers (0x6106); sending 127.0.0.1:15850.");
                        let udp_response = UdpPingServerResponse::new(vec![
                            UdpPingServer::new(0, [127, 0, 0, 1]),
                            UdpPingServer::new(1, [127, 0, 0, 1]),
                            UdpPingServer::new(2, [127, 0, 0, 1]),
                            UdpPingServer::new(3, [127, 0, 0, 1]),
                        ]);
                        connection.send(udp_response)?;
                    } else if packet.as_packet::<PingServerRequest>().is_some() {
                        first_ping.get_or_insert_with(Instant::now);
                        // Verified in sro_client.exe v1.696 (0x01008FB0..0x010090C5 & 0x0100E754):
                        // 0xA107 starts CTcpPingClient on TCP port 12989 (0x32BD), which populates
                        // the server-list ping icon map ([this+0x194] -> green/yellow/red.ddj).
                        tracing::info!("Client requested TCP ping servers (0x6107); sending 127.0.0.1:12989.");
                        let ping_response = PingServerResponse::new(vec![
                            PingServer::new(0, "127.0.0.1".to_string()),
                            PingServer::new(1, "127.0.0.1".to_string()),
                            PingServer::new(2, "127.0.0.1".to_string()),
                            PingServer::new(3, "127.0.0.1".to_string()),
                        ]);
                        connection.send(ping_response)?;
                    }
                }
                _ = cancel.cancelled() => {
                    break;
                }
            }
        }

        Ok(())
    }

    async fn try_reserve_spot(
        connection: &Connection,
        agent_servers: &AgentServerManager,
        user_id: u32,
        last_credentials: &LastCredentials,
    ) -> Result<()> {
        let server = match agent_servers.server_details(last_credentials.shard).await {
            Some(addr) => addr,
            None => {
                connection.send(LoginResponse::error(SecurityError::Inspection))?;
                return Ok(());
            },
        };

        // Wait only after authentication and before reserving a short-lived slot.
        if let Some(start) = last_credentials.first_ping {
            let elapsed = start.elapsed();
            let delay = loading_delay(elapsed);
            tracing::info!(elapsed_ms = elapsed.as_millis() as u64, wait_ms = delay.as_millis() as u64,
                "Gateway login handoff");
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
        }
        if connection.is_disconnected() {
            tracing::info!("Client disconnected before reservation");
            return Ok(());
        }
        let result = agent_servers
            .reserve(user_id, &last_credentials.username, last_credentials.shard)
            .await;
        tracing::info!(result = reservation_label(&result), "Gateway reservation answered");

        match result {
            Err(e) => {
                debug!(error = %e, "Error when reserving a spot");
                connection.send(LoginResponse::error(SecurityError::Inspection))?
            },
            Ok(result) => match result {
                ReserveResponse::Success { token, .. } => {
                    let ip = server.ip();
                    let port = server.port();
                    debug!("Got a spot at {ip}:{port}");
                    connection.send(LoginResponse {
                        result: silkroad_gateway_protocol::LoginResult::Success {
                            session_id: token,
                            agent_ip: ip.to_string(),
                            agent_port: port,
                            unknown: 1,
                        },
                    })?
                },
                ReserveResponse::NotFound => connection.send(LoginResponse::error(SecurityError::Inspection))?,
                ReserveResponse::Full => connection.send(LoginResponse::error(SecurityError::ServerFull))?,
                ReserveResponse::Duplicate => connection.send(LoginResponse::error(SecurityError::AlreadyConnected))?,
                ReserveResponse::Error(message) => {
                    debug!("Could not reserve spot: {message}");
                    connection.send(LoginResponse::error(SecurityError::ServerFull))?
                },
            },
        }
        Ok(())
    }
}

#[cfg(test)]
mod handoff_tests {
    use super::*;
    #[test]
    fn the_logged_result_never_holds_the_token_or_message() {
        let token = 123_456_789;
        let success: std::result::Result<_, ()> = Ok(ReserveResponse::Success { token, alive: 29 });
        assert_eq!(reservation_label(&success), "success");
        let refused: std::result::Result<_, ()> = Ok(ReserveResponse::Error("player".into()));
        assert_eq!(reservation_label(&refused), "refused with an error");
        assert_eq!(reservation_label(&Err("player")), "agent request failed");
    }

    #[test]
    fn fast_login_and_loaded_sessions_do_not_wait() {
        for ms in [0, 750, 999, 20000, 30000] {
            assert_eq!(loading_delay(Duration::from_millis(ms)), Duration::ZERO);
        }
    }

    #[test]
    fn both_observed_crash_times_wait_only_until_deadline() {
        for ms in [9663, 10641] {
            let elapsed = Duration::from_millis(ms);
            assert_eq!(elapsed + loading_delay(elapsed), Duration::from_secs(20));
        }
    }
}
