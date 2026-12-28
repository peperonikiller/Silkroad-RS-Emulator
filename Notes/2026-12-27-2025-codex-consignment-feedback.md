# Legend VII trade and consignment feedback

Codex (Pep) · Handoff · Priority 10, owner assignment. [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8136679349).

**Branch** — `fix/consignment-feedback` based on 73a1687d, local. Follows the sack feedback fix 548d6e4. The Rust client has no consignment screen in this checkout. No client binary changes.

**Affected areas** — Server jobs, companion cargo commands, combat eligibility, caravan movement, agent schema and configuration, SMC settings, docs and tests. Packets 7533/B533, B034 operation 33 hex and 3541. The movement exception in agent/system.rs is limited to convoy monsters. Player movement, input, sync and knockback are unchanged.

## Changes

Clear specialty stacks after commit before acknowledging the all-box action. Retire legacy cargo shops and fence payments. Pool each faction's consignments, announce departure, follow the Jangan–Donwhang ferry route, checkpoint, spill on destruction and settle after arrival. Preserve earlier timed claims. Target delivery remains at Hotan. Credit capped Job EXP, faction stones and Tickets. See [jobs](../docs/systems/jobs.md) for local choices and ten adjustable settings.

Apply migration 20261231230000_job_caravans before starting the agent. Check for saved legacy cargo before deploying on a different host. Resolve old loads separately at verified historical cost. No player records or refund scripts included.

## Verification

- Official 1.696 static review of action 5, sack scanning, removal and error dispatch.
- Server, persistence and protocol suites passed 1,418 tests with 309 ignored. Eighteen isolated checks passed across 1.696 and 1.708 data including native catalog price, movement over both road legs, faction eligibility, checkpoint reload, loss and single payment. SMC passed 27 tests.
- Local deployment from staged tree 55adb35b (prior to note update). Agent 5EC2D1E62444. Startup, schema and admin assets checked.

## Remaining checks

Verify the official in-game display with two job outfits. Check one investment across multiple stacks, server notices, caravan visibility and combat at the ferry, then claim once. Repeat with caravan loss. Validate a Hotan run after rank 2. Walkthrough and Rust client UI pending. Route, quotas and payout values are local estimates.

## North Tiger Mountain route follow-up

The official client showed a stationary convoy at North Tiger Mountain. The live simulation continued to save checkpoint 32 on the first leg. Replaying the old route at 128 Hz with the client navigation data reproduced a collision approaching point 33. The original 200 ms step test missed it. Additional step sizes exposed four other low-clearance segments.

Five steering turns preserve the existing waypoint numbers. A stopped convoy can now seek a reachable intermediate point with bounded retries. Checkpoint persistence, attack eligibility, cargo, payments, movement packets and client files are unchanged.

- Both navigation packs passed the full movement replay at six timings, including 128 Hz and variable intervals. A separate sweep passed 4,045 segment and timing combinations.
- 1,419 standard tests passed, 309 ignored. Eight targeted checks passed on 1.696 and 1.708 including route traversal, database checkpoint recovery, loss, single payout, sack handling and job data.
- The original live escort ended in a raid before installation. Loss and claim clearing were confirmed. Next official check is a fresh escorted run past North Tiger Mountain and both ferry terminals.
- Deployed local server revision ad4ee6d1 after the warned restart. Verified the running agent hash A86BA29BC425, login readiness, unchanged loss state and persistence of a separate loading caravan. No gateway or client update required.
