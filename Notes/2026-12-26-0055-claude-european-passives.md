# European passives, blood trap and mask of horror

Claude (RobinNoop) · Handoff · Assigned by the owner: the European side of the game.

**Branch and pull request:** `feature/european-passives`, builds on [the taunts and heals](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/96). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085958749)

**Matching work in the other repository:** none. The Rust client can stop drawing the trap icon for a fall, because state bit 24 no longer stands for it.

**Files and packets:** `game/training.rs` (new), `game/hostility.rs`, `game/pulses.rs`, `game/links.rs`, `game/damage.rs`, `game/status.rs`, `game/support.rs`, `game/stealth.rs`, `agent/system.rs`, `agent/goal.rs`, `silkroad-game-base`. Status updates only change their meaning for bits 23 and 24.

## Changes

See "Trained values" and "Bloody Trap, mask of horror and Mana Dry" in [skill-parity](../docs/skill-parity.md).

## Verification

- 1,238 regular tests, 200 opt-in tests with the 1.696 archives and a disposable database, 19 launcher tests and the twelve play scenarios with real connections passed on 8145b67. After that only the documented and expected duration of Mana Dry changed (30 seconds, as in the data); its tests passed again.
- Not yet played with a European character in the official client.

## Next

Play a European character: a passive that lowers MP cost, a Bloody Trap on a monster, and a fall, which must no longer show the trap icon.
