# Ghost Walk Phantom and Shadow

Codex · Handoff · Owner request, priority 5 combat. Official 1.696 inspection and packet tests complete. Owner confirmed the Phantom dash visually.

**Branch and pull request:** `fix/ghost-walk-dash` includes pet commit `1b343e4` in [PR #28](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/28).

**Matching work in the other repository:** Rust `8eb1a37` already animates B070 without a B023. No change to the wire layout or client build.

**Files and packets:** `silkroad-agent/src/game/action.rs`, `game/action_tests.rs`, `comp/pos.rs`, `sync/{mod,system}.rs`, `docs/official-action-recovery.md`. 7074, B070, B074, B021 and B023.

## Changes

The original agent accepted an area cast and sent the validated endpoint as a skill result. It also marked the position as a correction, forcing an immediate snap. A running caster could send a second stop to observers. The agent now marks a Ghost Walk dash for that frame and leaves its animation to B070. Recorded 1.696 addresses and the separate motion handlers in the combat recovery guide. Real corrections and other teleports retain their original behavior.

## Verification

Workspace check and game agent build with player-exchange and riding-horses passed. 440 regular agent tests and three separate archive-backed tests passed, including all 20 dash ranks with two detached clients, alternating running and idle starts, duplicate casts, cost and a later correction. Existing Rust client tests passed for skill effects, forward aim and crossing sectors. No interactive Rust test. The live agent was replaced while idle. Gateway accepted build 696. Two live Phantom casts (1297) were accepted and the owner confirmed the dash plays now. No migration or player data change required.

## Next

Shadow still needs visual verification on official 1.696 from a stop and during a run. Compare the caster and nearby observer, including travel across a region boundary. Confirm the trail, landing and subsequent movement. No durable skill change to check on reconnect.
