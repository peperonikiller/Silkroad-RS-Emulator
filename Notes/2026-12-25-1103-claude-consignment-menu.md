# Consignment entry in the NPC menu

Claude · Handoff · Playtest fault. The consignment merchant offers the market again, and the own list survives the loading screen. The live check is pending

**Branch and pull request:** `fix/consignment-menu`, not opened yet. Claim: [contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8071070311)

**Matching work in the other repository:** none

**Files and packets:** `game/consignment`, `input/system.rs`, `silkroad-protocol` (one constant and tests), `examples/recovery_probe.rs`, `tools/recovery/Test-Recovery1696.ps1`. Packets B045, 7046, B046 and 750E, no layout change

## Changes

- **Menu entry.** NPC `33343` (Jangan and two other towns) gets menu bit 0x21 while `consignment` is on. The mask was 5 and is now `0x200000005`. The client turns the bit into the entry, sends `7046` with option 0x21 and opens the window on `B046` with the same option. The addresses are in [consignment.md](../docs/systems/consignment.md).
- **Own list.** The client asks for its list (`750E`) once per loading screen, right after `34C6`. The server dropped it for a player who was still loading, travelling or dead. It now waits until the player is ready. Without the list a seller could not see or settle old sales.
- **Requests.** The writers of 7506 to 750D were compared with the server types again: same fields and sizes. The server does not ask for a selected NPC, only for one nearby.

Everything about the client is read from its code. That `34C6` and `750E` arrive in one tick is inferred.

## Verification

- New tests cover the menu of the market NPC and of another NPC, the option with the wrong NPC, out of range and with the market off, a request with the NPC still selected, the waiting list and the exact bytes of B045, 7046 and B046. The three tests that depend on the change fail without it.
- New scenario `Test-Recovery1696.ps1 -Market` (real server, scratch database) passes: `34C6` and `750E` back to back, menu, option, register, new login, take back, search, close. Gold, item and listing are checked in the database. Buying and settling are not part of it.
- `-Closed` passes. Its first run stopped on a timeout of the control panel while other builds were running, before the agent started.
- `cargo check --locked --workspace` passes. Agent 701 passed and 116 skipped by default, protocol 172, persistence 12.
- Official client: pending. Rust client: not run.

## Next

Follow the live test in [consignment.md](../docs/systems/consignment.md), steps 1 to 10. The agent needs a restart. No new migration.
