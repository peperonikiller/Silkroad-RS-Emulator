# Paid Repair All rollback

Codex · In progress · Roadmap priority 1, stage 2. Check both damaged items and gold after a rejected debit.

**Branch and pull request** `test/repair-all-debit-rollback`

**Matching client work** None required.

**Files and packets** silkroad-agent/src/game/checkout_tests.rs and docs/npc-merchants.md. No wire changes.

## Changes

Force a database failure on a 62 gold Repair All with a worn equipped sword and bag dagger. Check saved values, then retry from the original inventory.

## Verification

Pending disposable PostgreSQL and local 1.696 item data. Live official and Rust clients pending.

## Next

Run the repair cutoff fixture. In a disposable official session compare both durability values and gold before repair, after repair and after reconnect.
