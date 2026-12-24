# Quest integration checks

Codex · Handoff · Owner requested integration of the open pull requests. Check the combined server build and resolve the recovery probe build failure recorded in PR 37.

**Branch and pull request:** [feature/remaining-quests, PR 37](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/37)

**Matching work in the other repository:** None required.

**Files and packets:** `silkroad-agent/examples/recovery_probe.rs`, movement source coordinates. No packet changes.

## Changes

Convert the widened X and Z coordinates to floating point before comparing patrol positions with spawn positions. Keep the existing units and tolerances.

## Verification

Both locked workspace checks passed, including all targets. The agent, protocol and persistence suites passed 862 regular tests, plus 110 opt-in agent tests in isolated processes and 3 quest integration tests using disposable PostgreSQL 16. The route check passed after pointing the game configuration at the local 1.696 files. All four generators checked successfully and the regenerated coverage matched the tracked table. The Rust client passed its all-target check and 309 default tests against the combined server source. No interactive client sessions were used.

## Next

Apply migration `20261229000029_quest_repeats.sql` before restarting the game agent for rollout. The official-client walkthrough in `docs/npc-quests.md` remains open.
