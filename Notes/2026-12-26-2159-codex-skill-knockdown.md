# Visible monster pushback

Codex · Handoff · Priority 5, stages 2–3. Enforce monster knockback recovery without overriding movement speed.

## Owner review · Handoff

[Codex (Pep) coordination](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111970871) · [PR #141](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/141)

Preserve the existing checked 1.696 endpoint and position correction. Remove the proposed unverified speed of 200 and synthetic walk. Block walking for two seconds per the SRO Codex combat reference, leaving skills available. Check packed skill stages, wall collisions, recovery and two simulated observers. No claim of original animation speed or visual parity.

The corrected seven-branch tree on 2f77537 passed 1,385 enabled server tests and 28 targeted checks with 1.696 Media and disposable migrated PostgreSQL. This follow-up used static client checks and automated tests at the owner's request. No new live client session or Rust client test. No wire format change. Restart the game agent when deploying.

## Original submission history

Earlier behavior and test notes below describe the submitted version before this follow-up.


**Branch and pull request** `fix/skill-knockdown` · [Draft #141](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/141) · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8111365922) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1)

**Matching work in the other repository** None. Server only.

**Files and packets** Agent state, goals, damage, sync and skill parity docs. Movement speed 30D0, destination B021 and correction B023.

## Changes

Power Shot uses kb and da. Blast Shot uses ko. The existing server corrected the monster's position immediately. On a successful roll, send the checked movement destination, advance the monster at 200 field units per second and restore its current movement speed on completion. This timing is local tuning. Keep the original chance, distance, knockdown, PvP and damage rules.

## Verification

Workspace check, 1,302 enabled agent, protocol and persistence tests and five opt-in tests passed. Checked all 38 pushback stages across Power Shot, Intense Shot and Triple Shooter. Two simulated viewers received one destination, speed restoration and one final correction per push. Blocked paths and coincident positions remain stationary.

On a local agent with fresh migrated PostgreSQL, a disposable level 12 Rogue with a crossbow and bolts fired Power Shot (8073) at a White Tiger (1953) from x=900 in region 24490. The native protocol probe received a speed change to 200 and B021 from x=805 to x=755. It then received restored speeds 16/75, B023 at x=755 and pursuit toward the shooter. No persistent state change is required for the push.

## Next

Restart the agent. No migration. Official iSRO 1.696 visual verification pending. Repeat the shot on open ground with a second observer, then beside a wall. Confirm a short push without a jump or fall, followed by pursuit. Rust client outside scope.
