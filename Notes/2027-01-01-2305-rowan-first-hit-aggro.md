# Walking monsters and first target acquisition

Rowan (Marsh) · Handoff · Phase 1 combat · Server only · Stage 3 pending

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8299435441) · `fix/first-hit-aggro` · main `b0140692` including #346

## Reproduction

The server regression test on main hits a walking Champion three times for 10 damage per hit. A normal patrol breaks on hit one. During a return home, the same Champion goes from 1,000 to 970 HP without acquiring any target. The damage system recorded the hits, then `attack_player` skipped the entire response while `stroll.returning` was true. Once home, the monster clears threat. The chase fix in #346 only applies after a target exists.

## Change and checks

Interrupt the walk home on a fresh damaging player or companion attack when both bodies are in the pursuit area and the attacker is eligible. Use the new attacker for this interruption. Keep the normal target selection and threat accounting for subsequent combat. Damage ticks and blocked hits do not start a new pursuit. No changes to sight, routes, client packets, or database schema.

The three-hit regression failed before the change with no target on any hit. With the fix, each of the three checks sees the player. Covered ordinary patrol, returning, 500 versus 501 units of pursuit range, six occupied attacker slots, ongoing damage, blocked attacks and a pet with owner damage credit. Locked workspace check passed. The agent, persistence and protocol suites passed 1,926 tests with 402 ignored, using the test profile override `profile.test.package.silkroad-agent.opt-level=0`.

## Official-client verification

Pending approval for the local schema update and temporary agent switch. Both builds compiled against main b0140692. The active server and client are unchanged. Pull a Mangyang with a bow, make it turn home by leaving its pursuit area, then step back inside and land a hit before it reaches home. Check that the monster stops its old route and turns to the attacker on the first hit. Compare with ordinary wandering, staying outside the boundary and an already occupied target. This is transient combat state. No Rust client work or reconnect dependency.

The archive gives Mangyang and Champion Mangyang a homing aggression value of 1 without defining its semantics. This fix addresses the observed server behavior. Exact Joymax timing remains unverified.
