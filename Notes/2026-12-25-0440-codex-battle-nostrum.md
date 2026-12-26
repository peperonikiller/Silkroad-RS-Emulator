# Battle Nostrum in Battlefield of Infinity

Codex · Handoff · Roadmap priority 1, stage 2. Accept Battle Nostrum only inside a live Battlefield of Infinity copy and restore 70 percent of HP and MP using the existing potion path.

**Branch and pull request** `fix/battle-nostrum` · [Draft #61](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/61) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8063740324)

**Matching client** Rust 448d6b6. No wire changes.

**Files and packets** silkroad-agent/src/game/inventory.rs, game/instance, docs/systems/battlefield-of-infinity.md. Existing 704C, B04C and 3057.

## Changes

Accept Battle Nostrum only inside a live Battlefield of Infinity copy and restore 70 percent of HP and MP using the existing potion path.

## Verification

Server 0612e4d passed the locked workspace check, agent/protocol/persistence suite (881 passed, 117 ignored), and three focused checks including the local Media test. The admitted use failed before the change. Rust 448d6b6 passed eight potion and Hwan tests.

## Live checks pending

Rebuild and restart the agent on a disposable host with an enabled fight. No migration or configuration changes shipped. In official iSRO 1.696, start with two doses of 39746 and 10/100 HP, 90/200 MP. Try in town, then in an admitted copy. Expect rejection in town, then 80/100 HP, 200/200 MP and one dose. Retry immediately and reconnect to check the count. Repeat with Rust. Only the automated fixture has run. Waiting-stage use and one-second reuse are local decisions pending live comparison.
