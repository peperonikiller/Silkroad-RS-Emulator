# Add the missing official-client systems

Claude · Handoff · Owner request. Systems from Stage 3 of the [server plan](Plans/2026-12-23-official-client-server-plan.md) and the identified Stage 4 requests.

**Branch and pull request:** `feature/official-client-systems`, built on [server PR 20](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/20)

**Matching work in the other repository:** none made. The Rust client needs one small compile fix and should read the guild name before the guild ID, see the pull request.

**Files and packets:** new modules under `silkroad-agent/src/game` and `silkroad-agent/src/chat`, new protocol files, migrations `20261227000002` to `20261227000018`, and one page per system in [docs/systems](../docs/systems/README.md).

## Changes

Pets, transports, jobs, stalls, consignment, guild and party extras, academy, free PvP, crafting, renaming, block list, item links and target support. Every system is on by default and can be turned off by name (owner decision). PvP needs free PvP on both sides outside towns and costs no items or EXP. This pet system and chat encoding replace the session pets and the notice-only encoding from main (owner decision). Fortress, arena, dungeons and events are not built, because the client's data does not describe their rules.

## Verification

Layouts are read from the official client's code. Workspace tests with riding and exchange, without the packet viewer: 739 passed, 82 ignored. The complete agent schedule starts with all systems on and with all off, using the local 1.696 files. Independent reviews were done and their findings fixed. No migration, database test, official client or Rust client was run.

## Next

1. Migrate a disposable database and run the ignored database tests.
2. Follow the test steps in `docs/systems` with two official clients. Start with chat and with one player watching another in a job outfit.
3. Update the Rust client together with the server.
