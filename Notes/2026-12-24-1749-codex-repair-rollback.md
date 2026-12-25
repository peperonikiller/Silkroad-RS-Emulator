# Paid Repair All rollback

Codex · Handoff · Roadmap priority 1, stage 2. Check both damaged items and gold after a rejected debit.

**Branch and pull request** [test/repair-all-debit-rollback, #43](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/43)

**Matching client work** None required.

**Files and packets** silkroad-agent/src/game/checkout_tests.rs and docs/npc-merchants.md. No wire changes.

## Changes

Force a database failure on a 62 gold Repair All with a worn equipped sword and bag dagger. Check saved values, then retry from the original inventory.

An intervening dagger repair with unchanged gold forces a reload. The stale quote leaves the sword worn and both saved rows and gold unchanged.

## Verification

Workspace check passed. Default server suites passed 833 tests with 106 ignored. Separate checkout, merchant and equipment run passed 46 tests, including the unchanged-balance conflict, rollback, fresh retry and stale write rejection, using isolated PostgreSQL 16 temporary tables and local 1.696 data. Used an offline vendored workspace with the current main checkout test file. Official and Rust live UI and reconnect pending. No migration, restart or client change required.

## Next

Run the repair cutoff fixture. In a disposable official session compare both durability values and gold before repair, after repair and after reconnect.
