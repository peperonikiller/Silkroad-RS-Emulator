pub mod admin_api;
pub mod cluster_server;
pub mod state;

#[cfg(test)]
mod tests {
    use crate::cluster_server::run_cluster_server;
    use crate::state::{ShardConfig, ShardState};
    use silkroad_cluster_proto::transport::{client_handshake, read_frame, write_frame};
    use silkroad_cluster_proto::{
        resolve_route, ClusterFrame, IdBlockKind, NodeKind, PartyMatchListing, RegionAssignment,
    };
    use tokio::net::{TcpListener, TcpStream};
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn shard_registers_two_gameservers_and_routes_regions_cleanly() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut cfg = ShardConfig::default();
        cfg.cluster_secret = "test-secret".into();
        let state = ShardState::new(cfg);
        let cancel = CancellationToken::new();

        let srv_state = state.clone();
        let srv_cancel = cancel.clone();
        let srv_task = tokio::spawn(async move {
            run_cluster_server(listener, srv_state, srv_cancel).await;
        });

        // Connect GS-1 (Jangan: 25000) and GS-2 (Hotan: 23687)
        let mut gs1 = TcpStream::connect(addr).await.unwrap();
        client_handshake(&mut gs1, "test-secret", NodeKind::GameServer, "gs-jangan", 1)
            .await
            .unwrap();
        write_frame(
            &mut gs1,
            &ClusterFrame::RegisterNode {
                node_kind: NodeKind::GameServer,
                node_id: "gs-1".into(),
                gs_id: 1,
                service_addr: "127.0.0.1:16001".parse().unwrap(),
                assignment: Some(RegionAssignment::Explicit(vec![25000])),
            },
        )
        .await
        .unwrap();

        let mut gs2 = TcpStream::connect(addr).await.unwrap();
        client_handshake(&mut gs2, "test-secret", NodeKind::GameServer, "gs-2", 2)
            .await
            .unwrap();
        write_frame(
            &mut gs2,
            &ClusterFrame::RegisterNode {
                node_kind: NodeKind::GameServer,
                node_id: "gs-2".into(),
                gs_id: 2,
                service_addr: "127.0.0.1:16002".parse().unwrap(),
                assignment: Some(RegionAssignment::Explicit(vec![23687])),
            },
        )
        .await
        .unwrap();

        // Connect Agent and verify RoutingTableSync contains both GS #1 and GS #2
        let mut agent = TcpStream::connect(addr).await.unwrap();
        client_handshake(&mut agent, "test-secret", NodeKind::Agent, "agent-1", 3)
            .await
            .unwrap();
        write_frame(
            &mut agent,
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

        let mut synced_routes = Vec::new();
        for _ in 0..4 {
            match read_frame(&mut agent).await.unwrap() {
                ClusterFrame::RoutingTableSync { routes, .. } => {
                    synced_routes = routes;
                    if synced_routes.len() == 2 {
                        break;
                    }
                },
                ClusterFrame::NodeRegistered { .. } => {},
                _ => {},
            }
        }
        assert_eq!(synced_routes.len(), 2);
        assert_eq!(resolve_route(&synced_routes, 25000).unwrap().gs_id, 1);
        assert_eq!(resolve_route(&synced_routes, 23687).unwrap().gs_id, 2);

        // Verify disjoint ID block allocation across GS-1 and GS-2
        write_frame(
            &mut gs1,
            &ClusterFrame::AllocateIdBlock {
                kind: IdBlockKind::UniqueEntityId,
                count: 1000,
            },
        )
        .await
        .unwrap();
        write_frame(
            &mut gs2,
            &ClusterFrame::AllocateIdBlock {
                kind: IdBlockKind::UniqueEntityId,
                count: 1000,
            },
        )
        .await
        .unwrap();

        let mut b1 = None;
        while b1.is_none() {
            if let ClusterFrame::IdBlockGranted { start_inclusive, end_exclusive, .. } =
                read_frame(&mut gs1).await.unwrap()
            {
                b1 = Some((start_inclusive, end_exclusive));
            }
        }
        let mut b2 = None;
        while b2.is_none() {
            if let ClusterFrame::IdBlockGranted { start_inclusive, end_exclusive, .. } =
                read_frame(&mut gs2).await.unwrap()
            {
                b2 = Some((start_inclusive, end_exclusive));
            }
        }
        assert_eq!(b1.unwrap().1, b2.unwrap().0);

        // Verify PartyMatch cross-GS registry
        state
            .register_party_match(PartyMatchListing {
                match_id: 0,
                party_id: 1,
                leader_char_id: 77,
                leader_name: "Test".into(),
                race: 0,
                party_type: 0,
                purpose: 0,
                min_level: 1,
                max_level: 110,
                title: "Open hunting!".into(),
                member_count: 1,
                max_members: 4,
            })
            .await;
        let matches = state.list_party_matches().await;
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].leader_name, "Test");

        cancel.cancel();
        let _ = srv_task.await;
    }

    #[tokio::test]
    async fn a_late_disconnect_keeps_the_reconnected_node() {
        let state = ShardState::new(ShardConfig::default());
        let (old, _old_frames) = tokio::sync::mpsc::unbounded_channel();
        let (new, _new_frames) = tokio::sync::mpsc::unbounded_channel();
        for tx in [&old, &new] {
            state
                .register_node(
                    NodeKind::GameServer,
                    "gs-1".into(),
                    1,
                    "127.0.0.1:16001".parse().unwrap(),
                    Some(RegionAssignment::All),
                    tx.clone(),
                )
                .await;
        }
        state.unregister_connection(&old).await;
        assert!(state.inner.read().await.nodes.contains_key("gs-1"));
        state.unregister_connection(&new).await;
        assert!(state.inner.read().await.nodes.is_empty());
    }

    #[test]
    fn missing_invalid_or_default_secrets_stop_the_start() {
        let path = std::env::temp_dir().join(format!("silkroad-shard-config-{}.toml", std::process::id()));
        let template = include_str!("../../config-templates/cluster/shard.toml");
        let load = |text: String| {
            std::fs::write(&path, text).unwrap();
            ShardConfig::load(&path)
        };
        let filled = template
            .replace("__CLUSTER_SECRET__", "a1b2c3d4e5f6")
            .replace("__ADMIN_TOKEN__", "f6e5d4c3b2a1");
        assert_eq!(load(filled.clone()).unwrap().cluster_secret, "a1b2c3d4e5f6");
        assert!(load(template.into()).unwrap_err().contains("cluster_secret"));
        let default_token = filled.replace("f6e5d4c3b2a1", "CHANGE_ME_ADMIN_TOKEN");
        assert!(load(default_token).unwrap_err().contains("admin_token"));
        // A broken file must fail without repeating the secret.
        let error = load(filled.replace("a1b2c3d4e5f6\"", "a1b2c3d4e5f6")).unwrap_err();
        assert!(!error.contains("a1b2c3d4e5f6"));
        std::fs::remove_file(&path).unwrap();
        assert!(ShardConfig::load(&path).unwrap_err().contains("Cannot read"));
    }
}
