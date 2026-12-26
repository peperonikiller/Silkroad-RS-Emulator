# Keep the blacksmith avatar window accessible after closing the menu

Codex · Handoff · Roadmap priority 1, stages 1–3. Fix the rejected transition to avatar options.

**Branch and pull request** `fix/smith-avatar-options` · [Draft #73](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/73) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8076095330)

**Related client** `feature/smith-avatar-options` (`6468008`). Merge this server fix first.

**Files and packets** silkroad-agent/src/game/target.rs, tests and docs. Handle 704B before 7046/B046 option 30.

## Changes

Keep the brief, same-merchant handoff for the avatar option menu. No changes to wear or stats.

## Verification

In official iSRO 1.696, select Weapon Trader Balbardo in Constantinople and choose **Grant magic option on avatar item** with a plain Imperial Twelve-Symbol Robe (M) in the bag. Before the fix this gave **Invalid object** twice. After the fix Att Grant opened. Confirming the first STR row added STR +1. A headless Rust session loaded that option, selected the same robe, chose INT +1 and received the committed item. The local database held both options (246 and 247, each value 1) with unchanged gold. On reconnect 1.696 displayed both on the robe.

`cargo check --locked --workspace` and locked agent, protocol and persistence tests passed offline (880 passed, 116 ignored).

## Next

[Server #73](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/73) · [Rust client #46](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/46). Merge the server first and restart the agent. No migration. Rust was exercised headlessly. Rendered Rust input, wearing and stat effects were not tested.
