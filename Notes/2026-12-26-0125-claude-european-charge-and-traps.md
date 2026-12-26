# Charge, scorn, temptation, fire trap and poison field

Claude (RobinNoop) · In progress · Assigned by the owner: the European side of the game.

**Branch and pull request:** `feature/european-charge-and-scorn`, builds on `feature/european-passives`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8086105691)

**Matching work in the other repository:** the Rust client needs a drawing for `EntityTypeSpawnData::SkillObject` and for `ActionType::Charge` (value 9: damage and a place). Without it, it only lacks the trap and the dash.

**Files and packets:** `game/ground.rs` (new), `game/action.rs`, `game/damage.rs`, `game/hostility.rs`, `game/movement.rs`, `game/stealth.rs`, `game/visibility.rs`, `game/support.rs`, `agent/system.rs`. Protocol: `combat.rs` (`B070`, `B071`) and `spawn.rs` (`3019`). Both are new shapes on known opcodes.

## Changes

See "Traps and fields" and "Charge, Scorn and Temptation" in [skill-parity](../docs/skill-parity.md).

## Verification

Pending.

## Next

Pending.
