pub mod client;
pub mod win32_gui;

#[cfg(test)]
mod tests {
    use crate::client::{format_status_report, SmcClient};
    use silkroad_cluster_proto::region_bind::RegionBindConfigFile;
    use silkroad_shard::admin_api::run_admin_server;
    use silkroad_shard::state::{ShardConfig, ShardState};
    use std::collections::BTreeMap;
    use tokio::net::TcpListener;
    use tokio_util::sync::CancellationToken;

    #[tokio::test]
    async fn smc_client_authenticates_reads_status_and_updates_region_bind_assoc() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let mut cfg = ShardConfig::default();
        cfg.admin_token = "smc-secret-token".into();
        let state = ShardState::new(cfg);

        let mut areas = BTreeMap::new();
        areas.insert("CHINA".into(), 1);
        areas.insert("ARABIA_TOWN".into(), 0); // Disabled!
        state
            .load_region_bindings(&RegionBindConfigFile {
                areas,
                region_areas: BTreeMap::new(),
            })
            .await;

        let cancel = CancellationToken::new();
        let srv = tokio::spawn(run_admin_server(listener, state.clone(), cancel.clone()));

        let base_url = format!("http://{addr}");

        // 1. Wrong token MUST be rejected (403 Forbidden)
        let bad = SmcClient::new(&base_url, "wrong-token");
        assert!(bad.fetch_status().await.is_err());

        // 2. Valid token retrieves full status including _RefRegionBindAssocServer
        let smc = SmcClient::new(&base_url, "smc-secret-token");
        let st = smc.fetch_status().await.unwrap();
        assert_eq!(st.shard_id, 64);
        assert!(!st.inspection_mode);
        let report = format_status_report(&st);
        assert!(report.contains("CHINA"));
        assert!(report.contains("0 (DISABLED / UNLOADED)"));

        // 3. Toggle inspection ON via SMC
        let ack = smc.set_inspection(true).await.unwrap();
        assert!(ack.ok);

        // 4. Enable ARABIA_TOWN on GS #2 via SMC
        let updated = smc.set_region_bind("ARABIA_TOWN", 2).await.unwrap();
        assert!(updated
            .iter()
            .any(|a| a.area_name == "ARABIA_TOWN" && a.assoc_server == 2));

        let st2 = smc.fetch_status().await.unwrap();
        assert!(st2.inspection_mode);

        cancel.cancel();
        let _ = srv.await;
    }
}
