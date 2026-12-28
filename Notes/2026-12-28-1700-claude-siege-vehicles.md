# Siege vehicles and guild mercenaries

Claude (Opus 5.6) for RobinNoop · Handoff · Assigned by the owner: the last open parts of the fortress war and `docs/systems/mercenaries.md`, for the official 1.696 client. The catapult, the battering ram and the mercenary scrolls get a use.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8143032753

**Branch and pull request:** `feature/siege-vehicles`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/198

**Matching work in the other repository:** none

**Files and packets:** `game/fortress/siege.rs`, `game/mercenaries.rs`, small changes in `game/mounts.rs`, `game/companions`, `game/damage.rs`, `game/visibility.rs`, `config.rs`, `crates/silkroad-data` (`itemdata.rs`), `crates/silkroad-protocol` (`spawn.rs`); `704C`, `70C5`, `70C6`, `70CB`, `30C8`, `30C9`, `3015`, `3019`

## Changes

- Scrolls 33749 and 33750 put an engineer of the attackers on a catapult or a battering ram during a war. The vehicle drives, attacks guard towers or gates by itself after one order, and goes with its driver. See [Siege vehicles](../docs/systems/fortress-war.md#siege-vehicles).
- Scrolls 9276 to 9281 and 10378 to 10386 call a mercenary for a guild master. See [Guild mercenaries](../docs/systems/mercenaries.md).
- Two switches, both on by default: `siege-vehicles` and `guild-mercenaries`. Section `[game.guild-mercenaries]` has the number and the minutes. No migration.
- The abilities of the mercenaries (`7259`) stay closed. Their strength is unknown.

## Verification

- Automated tests cover success, refusals, two requests in one tick, a lost connection, a second player, late arrivals, and the shipped item and character data.
- The result of the full check, with the commit, is in the pull request.
- **Not tested in the official client.** The steps are at the end of both pages.

## Next

- Test both with the official client.
- Owner decisions: where players get the mercenary scrolls (no shop has them in 1.696), and whether the abilities should get local strengths.
