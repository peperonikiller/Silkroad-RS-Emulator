# Inventory checks during exchange

Codex · Handoff · Priority 2 trading. Reproduce a disconnect after both iSRO 1.696 clients approved a stack transfer.

**Branch** `fix/exchange-consumable-durability`

**Matching client work** None expected.

**Files and packets** Agent exchange settlement and database regression tests. Keep existing trade acknowledgements.

## Changes

Treat zero durability as absent only for consumables during settlement. New console grants follow the login classification in comp/inventory.rs and management/admin/players.rs.

## Verification

The official clients both disconnected. The full stack stayed with the sender. The old code reproduced Stale in an isolated PostgreSQL schema with a legacy premium consumable. The fix passed 688 agent tests and 4 additional exchange tests with the game data and disposable database. No Rust client change or live retest yet.

## Next

Restart the agent without a migration. Retest a 250-arrow gift with two official clients and check both bags after reconnect, then repeat with a mixed pair.
