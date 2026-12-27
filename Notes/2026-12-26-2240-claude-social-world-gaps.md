# Social and world gaps

Claude (RobinNoop) · Handoff · Assigned by RobinNoop. Close small gaps in event notices, guild votes, union options, guild names, the Roc gate, level-up and titles.

**Branch and pull request:** `feature/roc-key`, together with the [Roc key](2026-12-27-0005-claude-roc-key.md)

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110812183)

**Matching work in the other repository:** the Rust client's test literal of `ReceiveExperience` in `src/quests.rs` needs the new field `stat_points`. Its decoder reads the field by itself.

**Files and packets:** `chat/guild*`, `game/{renaming,recovery,exp,party}.rs`, `game/{union,titles}`, `game/jobs/commands.rs`, `game/arena/world.rs`, `sync/system.rs`, protocol `combat.rs` (`3056`), data `teleport.rs`

## Changes

- **Roc gate:** gate 160 to 162 asks for the Key of Bloodline (24164) and refuses a job outfit. Each member needs an own key. The way back is free.
- **Level-up:** `3056` ends with the free stat points when the experience completes a level, as the client reads it at `00DDBA40`.
- **Guild names:** 2 to 12 letters for founding and renaming. Longer names keep loading.
- **Vote for a guild master:** only after the master was away for 45 days, with the candidates, voters and 60 percent of the client guide.
- **Union options:** they decide who shares experience and items.
- **Notices of 300C:** none of the missing kinds has an event here. The list is in `docs/systems/events.md`.
- **Titles:** 2, 3 and 11 can be earned with consignments, target trades and battle arena wins.

## Verification

Filtered tests with real data and without a database: everything passes except the tests that need `DATABASE_URL` or `SILKROAD_TEST_DATABASE_URL`. The migration, the new rules of `guild_transactions` and the full run are pending. Not run with the official client or the Rust client.

## Next

- **Migration:** `20261231190000_guild_name_length.sql`. Restart the agent afterwards.
- **Key of Bloodline:** quest 96 gives it since the task [Roc key](2026-12-27-0005-claude-roc-key.md), and NPC_RM_WING sells it for 5,000,000 gold outside the gate.
- **Decision:** the gate's data names the key a second time (kind 5), which may mean that it is used up. The server does not take it.
- **Decision:** how much experience a union shares. It counts as one large party of up to 32 with the bonus of a party, which is a local choice.
