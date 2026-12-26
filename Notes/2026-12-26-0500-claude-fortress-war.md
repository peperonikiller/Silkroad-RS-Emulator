# Fortress war at the Bandit fortress

Claude (RobinNoop) · Handoff · Priority 13, server and shared protocol, assigned by the owner. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089829055)

**Branch** feature/fortress-war

**Matching work in the client repository** none

**Files and packets** 3015 and 3019 (structures), 705E and B05E kinds 5 to 8 and 15, 385F, B074 codes. game/fortress, spawn.rs, fortress.rs, combat.rs, ext.rs (closed gates), free_pvp.rs, damage.rs, visibility.rs, recovery.rs. Migration 20261231030000.

## Changes

- The war for the Bandit fortress works on the server from the application to the new owner. The other fortresses are data and can be turned on in the configuration. Rules, local choices and what is not built are in [fortress war](../docs/systems/fortress-war.md).
- That page said that the files have no positions for structures, and it left the meaning of kinds `1B` and `1D` open. Both are corrected.

## Verification

- Agent and protocol tests for the fortress, spawns, schedule, configuration, free PvP, damage, movement, targets, recovery, arenas and the whole schedule pass with 1.696 data after merging main 1ee91f4.
- `war_transactions` and `fortress_transactions` need a disposable database (`SILKROAD_TEST_DATABASE_URL`) and did not run here. No SQL of this branch has run yet. No test sends a structure through the visibility system to a client; the bytes are checked in the shared crate only.
- Official client: not tested. Rust client: not tested.

## Next

Run the full tests with a database. Then follow the steps under "The war" in the system page with two official clients. The first moment inside the fortress matters most, because the client reads the structures there. Migration `20261231030000_fortress_war.sql` and a restart are required.
