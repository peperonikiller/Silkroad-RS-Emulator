# Preserve saved equipment condition on a stale drop

Codex · Handoff · Roadmap priority 1, stages 1–3. Distinguish broken equipment from fully repaired equipment before committing a public bag drop.

**Branch and pull request** `fix/drop-durability-check` · [Draft #86](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/86) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8081641795)

**Matching client work** None. Server only.

**Files and packets** Silkroad-RS-Emulator, silkroad-agent/src/game/public_drop.rs, inventory.rs tests and docs/inventory-travel-1696.md. Player ground drops 7034/07. Separate from pickup in #59.

## Changes

The public drop DELETE now compares the nullable equipment durability with `IS NOT DISTINCT FROM`. Full (`NULL`) and broken (`0`) must match exactly. Consumables still accept `NULL` and legacy zero. A mismatch keeps the saved item and uses the existing rejection path, which publishes no drop.

## Verification

On `5744592`, official iSRO 1.696 showed a disposable +2 Sagittarius Long Sword at 0/47 in slot 39. With the bag open, I set only its test row to full durability (`NULL`) to simulate an intervening repair. Confirming the drop removed that row and spawned a chest. Picking it up saved the sword at 0/47 again. This reproduces a stale snapshot under controlled conditions. It does not establish that ordinary gameplay can cause the mismatch.

On `0e5746b`, the same stale drop returned “User is busy.” No chest appeared and the saved row remained full. The bag still showed the old condition until reconnect. After a fresh 1.696 launch, the original +2 sword showed 47/47 and the matching control +2 sword showed 0/47. Both matching broken and matching full weapons dropped and were picked up with their original condition. With the opposite mismatch (full in memory, broken in the test database), the drop also returned busy and kept the broken row. A fresh launch showed 0/47 again in slot 39. Gold remained 9,832 throughout.

`public_drop_database` reproduced the failure on the original query and passed after the fix against migrated PostgreSQL. Five focused cases passed including interrupted and duplicate requests. `cargo check --locked --workspace` passed. Locked library and binary suites for agent, protocol, agent-persistence, data and game-base had 956 passed, 129 ignored and no failures. Existing warnings remain.

## Next

Restart the agent after deployment. No migration, packet change or matching client revision is required. Rust client testing is outside this server-only task. The live check covered the dropping character and same-character pickup. Cross-player pickup remains a separate check.
