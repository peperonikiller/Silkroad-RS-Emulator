# Special resurrection, trace mark and transformations

Claude (RobinNoop) · In progress · Assigned by the owner: every part of the official client. Skill effects that were still missing.

**Branch and pull request:** `feature/transformations-and-trace`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089532356)

**Matching work in the other repository:** none.

**Files and packets:** `game/revival.rs`, `game/status.rs`, `game/action.rs`, `game/visibility.rs`, `game/join.rs`, `game/hwan.rs`, `game/trace.rs`, `game/disguise.rs`, `game/inventory.rs`, `game/support.rs`, `comp/status.rs`, `agent/system.rs`, `docs/skill-parity.md`, `docs/systems/transformations.md`. `B0BE`, `3028`, `3207`, the look in the spawn of a player.

## What changed

- The buff after a special resurrection keeps its HP, absorption and damage penalty through a sign-out, and its price is paid at every end except death.
- `atca` strikes targets in the listed states harder. `hwir` raises the berserk gain of the warlock, read as a factor of 1.1 (local choice). `reat` stays out: no number says what a lower strength does.
- Trace mark: `B0BE`, `3028` once a second after a movement, `B072`, for the caster alone.
- Death Essence (`mcap`, `msch` 1), Duplicate (2) and Illusion (3) with `3207` and the look in the spawn. The rules and which of them are local choices stand in [transformations](../docs/systems/transformations.md).

No migration. The agent needs a restart. The Rust client does not read the look in the spawn or `3207` yet.

## Verification

Run with the 1.696 archives:

- `full_schedule_initialises_and_runs` and `full_schedule_runs_without_the_new_systems`, each alone: passed.
- Tests of the changed parts (resurrection, buffs, damage, berserk, passives, trace, disguises, stealth, summons, spawn, sync): 151 in the agent and 21 in the protocol, all passed after merging the test fixes.
- Not run: the whole test suite, tests that need a database, and anything with the official client.

## To check with the official client

- Trace a player, walk away with the traced one, hide, and cancel the mark.
- Take an essence from a monster, look at the item, use it, and let a second player arrive later. Teleport and see that the own look is gone: the server sends no `B072` during a loading screen.
- Duplicate a player and use a skill. The byte before the clothes is taken for the scale.

## Left out

The skills of a monster for a transformed player, `320D`, and kinds 5 to 7 of `msch`.
