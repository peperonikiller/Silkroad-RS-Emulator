# Keep the blacksmith avatar window accessible after closing the menu

Codex · In progress · Roadmap priority 1, stages 1–3. Fix the rejected transition to avatar options.

**Branch and pull request** `fix/smith-avatar-options` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8076095330)

**Related client** `feature/smith-avatar-options`. Merge this server fix first.

**Files and packets** silkroad-agent/src/game/target.rs, tests and docs. Handle 704B before 7046/B046 option 30.

## Changes

Keep the brief, same-merchant handoff for the avatar option menu. No changes to wear or stats.

## Verification

Official iSRO 1.696 showed Invalid object twice at Balbardo. The agent rejected option 30 as stale.

## Next

Test with the same blacksmith, add an option and reconnect.
