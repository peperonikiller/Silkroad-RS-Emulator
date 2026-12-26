# European taunts, heals and stances

Claude (RobinNoop) · Handoff · Assigned by the owner: start with the European side of the game. The numbers of many European skills had no effect on the server.

**Branch and pull request:** `feature/european-hate-and-stances`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085050489)

**Matching work in the other repository:** none. No packet and no schema changes.

**Files and packets:** `game/hostility.rs` (new), `game/status.rs`, `game/combat_stats.rs`, `game/action.rs`, `game/support.rs`, `game/pulses.rs`, `game/damage.rs`, `game/movement.rs`, `game/passive.rs`, `agent/system.rs`, `comp/damage.rs`, `comp/status.rs`, `silkroad-data` skill data. No opcodes.

## Changes

See "Hostility and heals" in [skill-parity](../docs/skill-parity.md).

## Verification

- 1,219 regular tests, 192 opt-in tests with the 1.696 archives and a disposable database, 19 launcher tests and the twelve play scenarios with real connections passed on `fb3da6f`. The note is the only change after that.
- New tests: `game/hostility_tests.rs`. They cover shouts, taunts, calmed monsters, areas, the price of stances, heals with the weapon and all ranks in the packed data.
- Not done: nothing European has been played with the official client yet. The local database has only Chinese characters.

## Next

- Play with the official client: a warrior with Provoke and Howling Shout next to a second attacker, a cleric who heals with a weak and a strong staff, a bard with Noise in a field of monsters.
- The passives that change other skills, the Bloody Trap and the mask of horror follow in `feature/european-passives`, which builds on this branch.
- No migration. The server needs a restart.
