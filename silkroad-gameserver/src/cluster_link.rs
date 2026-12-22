use crate::config::GameServerConfig;
use crate::tick_engine::WorldTickEngine;
use silkroad_cluster_proto::transport::{
    client_handshake, read_frame, server_handshake, write_frame, ClusterTransportError,
};
use silkroad_cluster_proto::{ClusterFrame, IdBlockKind, NodeKind};
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::time::{interval, Duration};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

/// Connect to silkroad-shard, register owned regions, request initial ID blocks, and stream heartbeats.
pub async fn run_shard_link(
    cfg: GameServerConfig,
    engine: Arc<Mutex<WorldTickEngine>>,
    cancel: CancellationToken,
) -> Result<(), ClusterTransportError> {
    let mut stream = TcpStream::connect(cfg.shard_addr).await?;
    let (shard_id, shard_name, inspection) = client_handshake(
        &mut stream,
        &cfg.cluster_secret,
        NodeKind::GameServer,
        &cfg.node_id,
        1,
    )
    .await?;
    info!(
        node_id = %cfg.node_id,
        shard_id,
        %shard_name,
        inspection,
        "Connected to silkroad-shard"
    );

    write_frame(
        &mut stream,
        &ClusterFrame::RegisterNode {
            node_kind: NodeKind::GameServer,
            node_id: cfg.node_id.clone(),
            gs_id: cfg.gs_id,
            service_addr: cfg.agent_ingress_addr,
            assignment: Some(cfg.owned_regions.clone()),
        },
    )
    .await?;

    write_frame(
        &mut stream,
        &ClusterFrame::AllocateIdBlock {
            kind: IdBlockKind::UniqueEntityId,
            count: 10_000,
        },
    )
    .await?;
    write_frame(
        &mut stream,
        &ClusterFrame::AllocateIdBlock {
            kind: IdBlockKind::ItemSerial64,
            count: 10_000,
        },
    )
    .await?;

    let (mut reader, mut writer) = stream.into_split();
    let hb_cancel = cancel.clone();
    let hb_engine = engine.clone();
    let hb_node_id = cfg.node_id.clone();
    let hb_secs = cfg.perf.heartbeat_interval_secs.max(1);
    let hb_task = tokio::spawn(async move {
        let mut hb = interval(Duration::from_secs(hb_secs));
        // Consume the immediate first tick so heartbeats fire after `hb_secs`.
        hb.tick().await;
        loop {
            tokio::select! {
                _ = hb_cancel.cancelled() => break,
                _ = hb.tick() => {
                    let metrics = hb_engine.lock().await.snapshot_metrics();
                    if let Err(e) = write_frame(
                        &mut writer,
                        &ClusterFrame::Heartbeat {
                            node_id: hb_node_id.clone(),
                            metrics,
                        },
                    ).await {
                        warn!(error = %e, "Failed sending heartbeat to shard");
                        break;
                    }
                }
            }
        }
    });

    // Dedicated read loop so `read_frame` (two `read_exact` awaits) is never cancelled mid-frame by heartbeat ticks.
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            res = read_frame(&mut reader) => {
                match res {
                    Ok(ClusterFrame::AssignedRegions { gs_id, area_names, region_ids }) => {
                        info!(gs_id, areas = ?area_names, region_count = region_ids.len(), "Assigned enabled areas from silkroad-shard (_RefRegionBindAssocServer)");
                    }
                    Ok(ClusterFrame::IdBlockGranted { kind, start_inclusive, end_exclusive }) => {
                        info!(?kind, start_inclusive, end_exclusive, "Granted disjoint ID block from shard");
                    }
                    Ok(ClusterFrame::GracefulShutdown { reason }) => {
                        warn!(%reason, "Received GracefulShutdown from shard — stopping GameServer");
                        cancel.cancel();
                        break;
                    }
                    Ok(ClusterFrame::GlobalNotice { message }) => {
                        info!(%message, "Received GlobalNotice from shard");
                    }
                    Ok(other) => {
                        debug!(frame = ?other, "Received shard frame");
                    }
                    Err(ClusterTransportError::Eof) => {
                        warn!("Shard link closed (EOF)");
                        break;
                    }
                    Err(e) => {
                        warn!(error = %e, "Shard link read error");
                        break;
                    }
                }
            }
        }
    }
    hb_task.abort();
    Ok(())
}

/// Listen for routed client gameplay frames forwarded by 1..M silkroad-agent instances.
pub async fn run_agent_ingress(
    listener: TcpListener,
    cfg: GameServerConfig,
    engine: Arc<Mutex<WorldTickEngine>>,
    cancel: CancellationToken,
) {
    info!(
        node_id = %cfg.node_id,
        addr = %listener.local_addr().unwrap(),
        "silkroad-gameserver Agent ingress listener ready"
    );
    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            accepted = listener.accept() => {
                match accepted {
                    Ok((mut stream, peer)) => {
                        let secret = cfg.cluster_secret.clone();
                        let node_id = cfg.node_id.clone();
                        let eng = engine.clone();
                        let c = cancel.clone();
                        tokio::spawn(async move {
                            if let Err(e) = server_handshake(&mut stream, &secret, 0, &node_id, false).await {
                                warn!(%peer, error = %e, "Rejected unauthorized Agent ingress peer");
                                return;
                            }
                            info!(%peer, "Authenticated Agent ingress peer");
                            loop {
                                tokio::select! {
                                    _ = c.cancelled() => break,
                                    frame = read_frame(&mut stream) => {
                                        match frame {
                                            Ok(ClusterFrame::SessionEnterWorld { session_id, char_id, char_name, region_id, .. }) => {
                                                let mut g = eng.lock().await;
                                                g.online_players = g.online_players.saturating_add(1);
                                                info!(session_id, char_id, %char_name, region_id, "Player entered GameServer");
                                            }
                                            Ok(ClusterFrame::SessionLeaveWorld { session_id, char_id, reason }) => {
                                                let mut g = eng.lock().await;
                                                g.online_players = g.online_players.saturating_sub(1);
                                                info!(session_id, char_id, %reason, "Player left GameServer");
                                            }
                                            Ok(ClusterFrame::ClientToGame { session_id, char_id, opcode, encrypted, payload }) => {
                                                debug!(session_id, char_id, opcode = format!("0x{opcode:04X}"), "Received routed gameplay packet");
                                                // Acknowledge routed packet back to Agent -> Client
                                                let _ = write_frame(
                                                    &mut stream,
                                                    &ClusterFrame::GameToClient {
                                                        session_id,
                                                        opcode,
                                                        encrypted,
                                                        payload,
                                                    },
                                                ).await;
                                            }
                                            Ok(ClusterFrame::TransferSession { session_id, char_id, .. }) => {
                                                let _ = write_frame(
                                                    &mut stream,
                                                    &ClusterFrame::TransferAck {
                                                        session_id,
                                                        char_id,
                                                        accepted: true,
                                                    },
                                                ).await;
                                            }
                                            Ok(_) => {}
                                            Err(_) => break,
                                        }
                                    }
                                }
                            }
                        });
                    }
                    Err(e) => error!(error = %e, "Agent ingress accept failed"),
                }
            }
        }
    }
}
