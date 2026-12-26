# Charge, scorn, temptation, fire trap and poison field

Claude (RobinNoop) · Handoff · Assigned by the owner: the European side of the game.

**Branch and pull request:** `feature/european-charge-and-scorn`, builds on `feature/european-passives`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8086105691)

**Matching work in the other repository:** the Rust client needs a drawing for `EntityTypeSpawnData::SkillObject` and for `ActionType::Charge` (value 9: damage and a place). Without it, it only lacks the trap and the dash.

**Files and packets:** `game/ground.rs` (new), `game/action.rs`, `game/damage.rs`, `game/hostility.rs`, `game/movement.rs`, `game/stealth.rs`, `game/visibility.rs`, `game/support.rs`, `agent/system.rs`. Protocol: `combat.rs` (`B070`, `B071`) and `spawn.rs` (`3019`). Both are new shapes on known opcodes.

## Changes

See "Traps and fields" and "Charge, Scorn and Temptation" in [skill-parity](../docs/skill-parity.md).

## Verification

- On 38db19b: 1,247 regular tests, 202 opt-in tests with the 1.696 archives and a disposable database, 19 launcher tests and the twelve play scenarios with real connections passed. Only this note changed after that.
- Not yet played with a European character in the official client. The new shapes of `B070`, `B071` and `3019` were read from the client, not seen on screen.

## Next

With two official clients: charge at a monster and at a free PvP opponent, lay a fire trap and a poison field, walk into both, and look at the trap as a stranger, as a party member and with a detection potion.
