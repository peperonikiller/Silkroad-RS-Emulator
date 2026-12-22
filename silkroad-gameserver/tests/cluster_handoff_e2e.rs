use silkroad_cluster_proto::transport::{client_handshake, read_frame, write_frame};
use silkroad_cluster_proto::{
    resolve_route, ClusterFrame, NodeKind, RegionAssignment, TransferTarget,
};
use silkroad_gameserver::cluster_link::{run_agent_ingress, run_shard_link};
use silkroad_gameserver::config::GameServerConfig;
use silkroad_gameserver::tick_engine::WorldTickEngine;
use silkroad_shard::cluster_server::run_cluster_server;
use silkroad_shard::state::{ShardConfig, ShardState};
use std::sync::Arc;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn live_agent_shard_multi_gameserver_routing_and_handoff() {
    let secret = "e2e-joymax-secret";
    let cancel = CancellationToken::new();

    // 1. Start silkroad-shard
    let shard_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let shard_addr = shard_listener.local_addr().unwrap();
    let mut shard_cfg = ShardConfig::default();
    shard_cfg.cluster_secret = secret.into();
    let shard_state = ShardState::new(shard_cfg);
    let shard_task = tokio::spawn(run_cluster_server(
        shard_listener,
        shard_state.clone(),
        cancel.clone(),
    ));

    // 2. Start GameServer #1 (GS ID 1 -> Region 25000) and GameServer #2 (GS ID 2 -> Region 23687)
    let mut gs_tasks = Vec::new();
    for (gs_id, node_id, region) in [(1u16, "gs-1", 25000u16), (2u16, "gs-2", 23687u16)] {
        let ingress = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ingress_addr = ingress.local_addr().unwrap();
        let mut gs_cfg = GameServerConfig::default();
        gs_cfg.gs_id = gs_id;
        gs_cfg.node_id = node_id.into();
        gs_cfg.shard_addr = shard_addr;
        gs_cfg.agent_ingress_addr = ingress_addr;
        gs_cfg.cluster_secret = secret.into();
        gs_cfg.owned_regions = RegionAssignment::Explicit(vec![region]);
        let eng = Arc::new(Mutex::new(WorldTickEngine::new(10, 10)));

        gs_tasks.push(tokio::spawn(run_agent_ingress(
            ingress,
            gs_cfg.clone(),
            eng.clone(),
            cancel.clone(),
        )));
        let gs_cancel = cancel.clone();
        gs_tasks.push(tokio::spawn(async move {
            let _ = run_shard_link(gs_cfg, eng, gs_cancel).await;
        }));
    }

    // 3. Connect Agent to Shard and wait for both GameServers in RoutingTableSync
    let mut agent_shard = TcpStream::connect(shard_addr).await.unwrap();
    client_handshake(&mut agent_shard, secret, NodeKind::Agent, "agent-1", 7)
        .await
        .unwrap();
    write_frame(
        &mut agent_shard,
        &ClusterFrame::RegisterNode {
            node_kind: NodeKind::Agent,
            node_id: "agent-1".into(),
            gs_id: 0,
            service_addr: "127.0.0.1:15884".parse().unwrap(),
            assignment: None,
        },
    )
    .await
    .unwrap();

    let routes = loop {
        if let ClusterFrame::RoutingTableSync { routes, .. } =
            read_frame(&mut agent_shard).await.unwrap()
        {
            if routes.len() == 2 {
                break routes;
            }
        }
    };

    let gs1_route = resolve_route(&routes, 25000).unwrap();
    let gs2_route = resolve_route(&routes, 23687).unwrap();
    assert_eq!(gs1_route.gs_id, 1);
    assert_eq!(gs2_route.gs_id, 2);

    // 4. Agent opens live links to both GS-1 and GS-2, routes 0x7021 Move to GS-1, then hands off to GS-2!
    let mut link_gs1 = TcpStream::connect(gs1_route.gs_ingress_addr).await.unwrap();
    client_handshake(&mut link_gs1, secret, NodeKind::Agent, "agent-1", 11)
        .await
        .unwrap();
    write_frame(
        &mut link_gs1,
        &ClusterFrame::SessionEnterWorld {
            session_id: 500,
            account_id: 1,
            char_id: 77,
            char_name: "Test".into(),
            region_id: 25000,
            is_transfer: false,
        },
    )
    .await
    .unwrap();
    write_frame(
        &mut link_gs1,
        &ClusterFrame::ClientToGame {
            session_id: 500,
            char_id: 77,
            opcode: 0x7021,
            encrypted: false,
            payload: vec![1, 2, 3, 4],
        },
    )
    .await
    .unwrap();

    match read_frame(&mut link_gs1).await.unwrap() {
        ClusterFrame::GameToClient {
            session_id,
            opcode,
            payload,
            ..
        } => {
            assert_eq!(session_id, 500);
            assert_eq!(opcode, 0x7021);
            assert_eq!(payload, vec![1, 2, 3, 4]);
        },
        other => panic!("Expected GameToClient reply, got {other:?}"),
    }

    // Seamless cross-GS handoff to GS-2 (Hotan 23687) — client TCP stays alive on Agent!
    let mut link_gs2 = TcpStream::connect(gs2_route.gs_ingress_addr).await.unwrap();
    client_handshake(&mut link_gs2, secret, NodeKind::Agent, "agent-1", 12)
        .await
        .unwrap();
    write_frame(
        &mut link_gs2,
        &ClusterFrame::TransferSession {
            session_id: 500,
            char_id: 77,
            target: TransferTarget {
                target_gs_node_id: gs2_route.gs_node_id.clone(),
                target_gs_addr: gs2_route.gs_ingress_addr,
                region_id: 23687,
                x: 114.0,
                y: 0.0,
                z: 47.0,
                layer_id: 0,
            },
        },
    )
    .await
    .unwrap();

    match read_frame(&mut link_gs2).await.unwrap() {
        ClusterFrame::TransferAck {
            session_id,
            char_id,
            accepted,
        } => {
            assert_eq!(session_id, 500);
            assert_eq!(char_id, 77);
            assert!(accepted);
        },
        other => panic!("Expected TransferAck, got {other:?}"),
    }

    cancel.cancel();
    shard_task.abort();
    for t in gs_tasks {
        t.abort();
    }
}
