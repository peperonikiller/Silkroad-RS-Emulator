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
        let mut authenticated = None;
        loop {
            // Drop the incoming packet and any cleartext credentials before waiting.
            if let Some((account, creds)) = authenticated.take() {
                Self::try_reserve_spot(&connection, &agent_servers, &login_provider, &cancel, account, &creds).await?;
            }
            tokio::select! {
                res = timeout(Duration::from_secs(300), connection.next_async()) => {
                    let Ok(packet) = res else {
                        break;
                    };
                    let packet = packet?;

                    if packet.as_packet::<KeepAlive>().is_some() {
                    } else if let Some(patch) = packet.as_packet::<PatchRequest>() {
                        match patcher.for_peer(source, &patch.module, patch.version) {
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
                            LoginResult::Success(account) => {
                                authenticated = Some((account, creds));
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
                        if let Some(previous) = last_credentials.as_ref() {
                            if input.action != SecurityCodeAction::Enter {
                                connection.send(SecurityCodeResponse::new(PasscodeAccountStatus::Ok, 2, 1))?;
                                continue;
                            }
                            let decoded_passcode =
                                match PasscodeDecoder::get().decode_passcode(input.inner_size, &input.data) {
                                    Some(passcode) => passcode,
                                    None => {
                                        connection.send(SecurityCodeResponse::new(PasscodeAccountStatus::Ok, 2, 1))?;
                                        continue;
                                    },
                                };

                            let result = login_provider
                                .try_login_passcode(source, &previous.username, &previous.password, &decoded_passcode)
                                .await;

                            match result {
                                LoginResult::Success(account) => {
                                    connection.send(SecurityCodeResponse::success())?;
                                    authenticated = Some((account, LastCredentials {
                                        username: previous.username.clone(),
                                        password: String::new(),
                                        shard: previous.shard,
                                        first_ping: previous.first_ping,
                                    }));
                                    last_credentials = None;
                                },
                                LoginResult::MissingPasscode => {
                                    error!("Player entered passcode but we somehow didn't use it.");
                                },
                                LoginResult::InvalidCredentials { current_attempts, .. } => {
                                    connection.send(SecurityCodeResponse::new(PasscodeAccountStatus::Ok, 2, current_attempts.min(255) as u8))?;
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
        provider: &LoginProvider,
        cancel: &CancellationToken,
        account: crate::login::LoginDbResult,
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
            tracing::info!(
                elapsed_ms = elapsed.as_millis() as u64,
                wait_ms = delay.as_millis() as u64,
                "Gateway login handoff"
            );
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
        }
        if connection.is_disconnected() {
            tracing::info!("Client disconnected before reservation");
            return Ok(());
        }
        let shard = last_credentials.shard;
        let ticket = match agent_servers.queues.join(shard, account.id as u32) {
            Ok(ticket) => ticket,
            Err(error) => {
                connection.send(LoginResponse::error(error))?;
                return Ok(());
            },
        };
        let mut announced = false;
        let mut last_input = Instant::now();
        let result = loop {
            if connection.is_disconnected() || cancel.is_cancelled() {
                return Ok(());
            }
            let (full, status) = ticket.status();
            let first = status.current_position == 1;
            if first {
                if (full || announced) && !provider.still_valid(&last_credentials.username, &account).await {
                    connection.send(LoginResponse::error(SecurityError::Inspection))?;
                    return Ok(());
                }
                let result = agent_servers
                    .reserve(account.id as u32, &last_credentials.username, shard)
                    .await;
                if !matches!(result, Ok(ReserveResponse::Full)) {
                    break result;
                }
                ticket.full();
            }
            // Don't show a waiting dialog just because two normal logins overlap.
            let (full, status) = ticket.status();
            if full {
                if !announced {
                    connection.send(LoginResponse::error(SecurityError::loginqueue(
                        status.total_in_queue,
                        status.expected_wait_time,
                    )))?;
                    announced = true;
                } else {
                    connection.send(QueueUpdate {
                        result: 1,
                        status: Some(status),
                    })?;
                }
            }
            // Only the head polls capacity. Its departure wakes its successor
            // immediately, even if several slots became available together.
            let retry = Instant::now() + Duration::from_secs(if first || !full { 1 } else { 5 });
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => return Ok(()),
                    _ = tokio::time::sleep_until(last_input + Duration::from_secs(300)) => return Ok(()),
                    _ = ticket.turn.notified(), if !first => break,
                    _ = tokio::time::sleep_until(retry) => break,
                    packet = connection.next_async() => {
                        let packet = packet?;
                        if let Some(request) = packet.as_packet::<QueueRequest>() {
                            if request.action == 1 {
                                connection.send(QueueResponse { action: 1, result: 1, error: None })?;
                                return Ok(());
                            }
                            connection.send(QueueResponse { action: 2, result: 2, error: Some(1) })?;
                        } else if packet.as_packet::<KeepAlive>().is_some() {
                            last_input = Instant::now();
                        } else if packet.as_packet::<LoginRequest>().is_some() {
                            connection.send(LoginResponse::error(SecurityError::AlreadyConnected))?;
                            return Ok(());
                        }
                    }
                }
            }
        };
        tracing::info!(result = reservation_label(&result), "Gateway reservation answered");

        match result {
            Err(e) => {
                debug!(error = %e, "Error when reserving a spot");
                connection.send(LoginResponse::error(SecurityError::Inspection))?
            },
            Ok(result) => match result {
                ReserveResponse::Success { token, .. } => {
                    ticket.admitted();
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
                ReserveResponse::Full => unreachable!("full reservations stay in the queue"),
                ReserveResponse::Duplicate => connection.send(LoginResponse::error(SecurityError::AlreadyConnected))?,
                ReserveResponse::Error(message) => {
                    debug!("Could not reserve spot: {message}");
                    connection.send(LoginResponse::error(SecurityError::Inspection))?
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
