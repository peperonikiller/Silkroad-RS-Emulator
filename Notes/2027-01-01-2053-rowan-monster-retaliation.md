# Monster retaliation while moving

Rowan (Marsh) · Handoff · Phase 1 combat · Stage 3 official-client retest pending · Server only

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8297251125) · `fix/monster-wander-retaliation`

A pursuing monster used to wait for the end of its current waypoint even after its target moved within striking distance. In `agent/goal.rs` it can now start the attack when the target is in range and the path is clear. A distant or obstructed target leaves the current route intact. Support casts still wait. Damage, sight acquisition, patrol generation and the walk home are unchanged.

## Evidence and checks

- The chase regression failed before the fix. It now checks the same route with a distant target, a nearby target behind a wall and a nearby target in the open. The Champion test confirms that a direct hit interrupts an ordinary patrol and leaves a return home alone.
- The archived shard's Mangyang tactics 2 and Champion tactics 1 both set `btAggressTypeOnHoming` to 1. The data does not define its runtime meaning. Retail retaliation timing during a return home remains unknown.
- The locked workspace check passed. Agent, persistence and protocol suites had 1,922 passes and 399 ignored tests. The test build used agent test optimization level 0.

## Official client

On the unmodified local server, a level 3 archer attacked a walking level 1 Champion Mangyang in Grassland with the official 1.711 client. The player took damage during the fight. The captures did not establish when the first counterattack began or prove which movement state triggered the report.

The walkthrough with the patched server was interrupted before the server swap. For verification, restart the local agent with the fix, pull a Champion with a bow, then move toward it across the old chase path. Check for a visible stop and attack as soon as the target is in reach, with no strike through a wall. Compare against a patrol and a monster returning home. This is transient combat state with no reconnect or migration requirement from this change. No Rust client changes or follow-up planned.
