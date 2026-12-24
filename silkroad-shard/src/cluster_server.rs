use crate::state::ShardState;
use silkroad_cluster_proto::transport::{
    read_frame, server_handshake, write_frame, ClusterTransportError,
};
use silkroad_cluster_proto::ClusterFrame;
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

pub async fn run_cluster_server(
    listener: TcpListener,
    state: Arc<ShardState>,
    cancel: CancellationToken,
) {
    info!(addr = %listener.local_addr().unwrap(), "silkroad-shard cluster listener ready");
    loop {
        tokio::select! {
            _ = cancel.cancelled() => {
                info!("silkroad-shard cluster listener shutting down");
                break;
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, peer)) => {
                        let st = state.clone();
                        let c = cancel.clone();
                        tokio::spawn(async move {
                            if let Err(e) = handle_node_connection(stream, peer, st, c).await {
                                debug!(%peer, error = %e, "cluster node connection ended");
                            }
                        });
                    }
                    Err(e) => {
                        error!(error = %e, "failed to accept cluster connection");
                    }
                }
            }
        }
    }
}

async fn handle_node_connection(
    mut stream: TcpStream,
    peer: std::net::SocketAddr,
    state: Arc<ShardState>,
    cancel: CancellationToken,
) -> Result<(), ClusterTransportError> {
    let inspection = state.inner.read().await.inspection_mode;
    let (node_kind, node_id) = server_handshake(
        &mut stream,
        &state.config.cluster_secret,
        state.config.shard_id,
        &state.config.shard_name,
        inspection,
    )
    .await?;

    let (mut reader, mut writer) = stream.into_split();
    let (tx, mut rx) = mpsc::unbounded_channel::<ClusterFrame>();

    let write_task = tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if write_frame(&mut writer, &frame).await.is_err() {
                break;
            }
        }
    });

    info!(%peer, %node_id, ?node_kind, "Authenticated cluster peer");

    loop {
        tokio::select! {
            _ = cancel.cancelled() => break,
            res = read_frame(&mut reader) => {
                let frame = match res {
                    Ok(f) => f,
                    Err(ClusterTransportError::Eof) => break,
                    Err(e) => {
                        warn!(%node_id, error = %e, "cluster read error");
                        break;
                    }
                };
                match frame {
                    ClusterFrame::RegisterNode {
                        node_kind: reg_kind,
                        node_id: reg_id,
                        gs_id,
                        service_addr,
                        assignment,
                    } => {
                        state
                            .register_node(reg_kind, reg_id.clone(), gs_id, service_addr, assignment, tx.clone())
                            .await;
                        let _ = tx.send(ClusterFrame::NodeRegistered {
                            accepted: true,
                            message: format!("registered {reg_id} (gs_id={gs_id})"),
                        });
                    }
                    ClusterFrame::Heartbeat { node_id: hb_id, metrics } => {
                        state.update_heartbeat(&hb_id, metrics).await;
                    }
                    ClusterFrame::AllocateIdBlock { kind, count } => {
                        let (start_inclusive, end_exclusive) = state.allocate_id_block(kind, count);
                        let _ = tx.send(ClusterFrame::IdBlockGranted {
                            kind,
                            start_inclusive,
                            end_exclusive,
                        });
                    }
                    ClusterFrame::PartyMatchRegister { listing } => {
                        let saved = state.register_party_match(listing).await;
                        debug!(match_id = saved.match_id, leader = %saved.leader_name, "PartyMatch registered on shard");
                    }
                    ClusterFrame::PartyMatchDelete { match_id, leader_char_id } => {
                        let _ = state.delete_party_match(match_id, leader_char_id).await;
                    }
                    ClusterFrame::PartyMatchListRequest { request_id, session_id } => {
                        let listings = state.list_party_matches().await;
                        let _ = tx.send(ClusterFrame::PartyMatchListResponse {
                            request_id,
                            session_id,
                            listings,
                        });
                    }
                    ClusterFrame::GoldAlert(alert) => {
                        state.record_gold_alert(alert).await;
                    }
                    ClusterFrame::GlobalNotice { message } => {
                        state.broadcast_notice(message).await;
                    }
                    other => {
                        debug!(%node_id, frame = ?other, "unhandled cluster frame on shard");
                    }
                }
            }
        }
    }

    state.unregister_connection(&tx).await;
    write_task.abort();
    Ok(())
}
