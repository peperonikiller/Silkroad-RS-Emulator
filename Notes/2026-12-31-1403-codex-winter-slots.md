# Winter event and shard settings

Codex (Pep) · Handoff · Owner priority · [Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8264215101)
Server feat/winter-and-shard-slots from 1c28aefe, paired with client feat/rust-addons from b00507c.

Deployed on Rusty. Snow Slave HP, per-hit damage and public tomb spawns, seasonal outdoor snow, native 34F2 mission 30001 progress, shared 1,000 slot default and 10,000 limit, Swarm checks and the opt-in 7F73/BF73 combat feed. Retired both rat variants in native and Rust feeds 1.712. No packs or private configuration tracked.

Tests passed for 1,628 agent cases, 13 panel cases and 6 Swarm cases. Checked the town, schedule and winter integration tests against deployed game data. Confirmed healthy game and web services, 1,000 slots, 94 native patch entries, five matching Rust feed hashes and gateway acceptance of 712.

Remaining parity checks in the official client include field and dungeon coverage beyond the observed B2 sample, the shared goal formula, gauge timing and visual effects. Confirm the Rust HUD in a live fight separately. Server changes included in [PR #314](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/314). The Rust client branch remains separate.
