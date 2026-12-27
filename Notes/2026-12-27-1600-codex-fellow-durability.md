# Fellow gear maximum durability

Codex (Marsh) · In progress · Priority 1, stages 1–3. Server only.

**Branch and pull request** `fix/fellow-durability` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8131505985)

**Files** `crates/silkroad-data/src/itemdata.rs`, server durability tests and `docs/npc-merchants.md`. No matching client changes.

## Verification

In official 1.706 at a repair shop, compare identical worn and bagged Scales of Bravery at 70/183 with zero variance. The bag quotes 113. A worn repair charges 30 and saves a full item that returns at 100/183 on reconnect. Check the data and repeat on local PostgreSQL. Rust client outside scope.
