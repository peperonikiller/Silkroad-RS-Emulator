# Fellow gear maximum durability

Codex (Marsh) · Handoff · Priority 1, stages 1–3. Server only.

**Branch and pull request** `fix/fellow-durability` · [PR #170](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/170) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8131505985)

**Files** `crates/silkroad-data/src/itemdata.rs`, server durability tests and `docs/npc-merchants.md`. No matching client changes.

## Verification

Use a level 80 owner and an active Fellow at a repair shop. Compare worn and bagged Scales of Bravery at 70/183 with zero variance. In official 1.706 the bag quoted 113 gold. Before the fix a worn repair cost 30 and the saved item returned at 100/183 on reconnect.

The agent now uses observed durability ranges for matching first-degree charms, scales and tattoos. With the local PostgreSQL server and official 1.706, single repair cost 113 per scale. A repeat click on the full worn scale cost nothing. A bagged charm reached 61/61 for 73 and a high-roll tattoo reached 224/224 for 154. After a full reconnect both scale tooltips read 183/183 and the balance was 99,547 from 100,000. All four repairs persisted and the untouched worn charm kept its damage.

The new regression failed before the change and passed afterward. Locked checks passed for 1,460 default tests across data, agent, persistence, game base and protocol, the asset-backed single repair test and the workspace build check.

Rebuild and restart the agent. No new migration. Repeat with target 1.696 before sign-off. Higher degrees need separate measurements. Rust client outside scope.
