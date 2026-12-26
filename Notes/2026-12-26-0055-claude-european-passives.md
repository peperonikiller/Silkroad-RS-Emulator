# European passives, blood trap and mask of horror

Claude (RobinNoop) · In progress · Assigned by the owner: the European side of the game.

**Branch and pull request:** `feature/european-passives`, builds on [the taunts and heals](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/96). [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085958749)

**Matching work in the other repository:** none. The Rust client can stop drawing the trap icon for a fall, because state bit 24 no longer stands for it.

**Files and packets:** `game/training.rs` (new), `game/hostility.rs`, `game/pulses.rs`, `game/links.rs`, `game/damage.rs`, `game/status.rs`, `game/support.rs`, `game/stealth.rs`, `agent/system.rs`, `agent/goal.rs`, `silkroad-game-base`. Status updates only change their meaning for bits 23 and 24.

## Changes

See "Trained values" and "Bloody Trap, mask of horror and Mana Dry" in [skill-parity](../docs/skill-parity.md).

## Verification

Pending.

## Next

Pending.
