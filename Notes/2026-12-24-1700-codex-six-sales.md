# Six sales and a failed middle buyback

Codex · Handoff · Roadmap priority 1, stage 2. Verify queue eviction, item rolls and atomic wallet updates across failed and retried buybacks.

**Branch and pull request:** `test/six-sales-rollback`, local branch only

**Matching work in the other repository:** None.

**Files and packets:** `silkroad-agent/src/game/checkout_tests.rs`, `docs/npc-merchants.md`. Existing sale and buyback operations only.

## Changes

Run the six dagger sales from the native probe, fail the first middle restore at the wallet update and retry from the original queue. Verify the restored item rolls, wallet and stale commit rejection. Test and guide only.

## Verification

Local 1.696 Media and disposable loopback PostgreSQL. All 43 focused checkout, merchant and equipment tests passed, including the new rollback test. Workspace check passed with warnings. The default agent, protocol and persistence suites passed 833 with 106 ignored. Counts overlap. The two edited files started from server 2ca0c67. The test ran in the older disposable server workspace with local dependencies and offline SQLx metadata.

## Next

Set SILKROAD_MEDIA_PK2 and SILKROAD_TEST_DATABASE_URL for disposable testing. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent six_sales_middle_buyback_rolls_back_and_retries_once -- --ignored`. Compare the six-sales and restored-rolls scenarios in the official and Rust clients. Live logout and reconnect remain pending. No migration, restart or companion change.
