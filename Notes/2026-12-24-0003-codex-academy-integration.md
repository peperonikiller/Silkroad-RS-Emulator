# Academy integration

Codex · Handoff · Owner requested integration of open PRs. Priority 11, protocol and paired client verification.

**Branch and pull request:** pr/academy-and-honor on both repositories.

**Matching work in the other repository:** [Server #25](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/25) and [client #23](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/23).

**Files and packets:** Academy store, migration, combat effects and progression, client panel and session. Keep native 7470–747E, 347F and 3C80/3C81 as the authoritative membership protocol.

## Changes

Reconcile the two roster implementations and preserve graduation and Honor features.

## Verification

The Academy roster protocol and 23 agent tests passed, including the isolated PostgreSQL lifecycle. A separate progression save test verified one-time XP settlement. Initial Rust client run passed 307 tests.

## Next

Apply the Academy rewards migration before activation. Check native and Rust membership, guardian approval, graduation and Honor visuals together on a test server. Live mixed-client verification remains open.
