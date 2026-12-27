# Fortress war at the Bandit fortress

Claude (RobinNoop) · Handoff · Priority 13, server and shared protocol, assigned by the owner. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089829055)

**Branch** feature/fortress-war. Builds on [pull request 123](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/123), merge that one first.

**Matching work in the client repository** none

**Files and packets** 3015 and 3019 (structures), 705E and B05E kinds 5 to 8 and 15, 385F, B074 codes. game/fortress, spawn.rs, fortress.rs, combat.rs, ext.rs (closed gates), free_pvp.rs, damage.rs, visibility.rs, recovery.rs, companions, guild_wars. Migration 20261231030000.

## Changes

- The war for the Bandit fortress works on the server from the application to the new owner. The other fortresses are data and can be turned on in the configuration. Rules, local choices and what is not built are in [fortress war](../docs/systems/fortress-war.md).
- That page said that the files have no positions for structures, and it left the meaning of kinds `1B` and `1D` open. Both are corrected.
- After an independent review: a clock that is set back, a restart or a change of the configuration no longer costs a guild its fee. The server gives the fee back if no war will come. Players who come past the gate go to the field, transports stay outside, a gate can be hit at its wings, and one side cannot fight itself.
- After a second review: a conquest before a restart is not lost if the database stays silent until the end, a corrected clock closes no war that is still to come, the last war is kept for each fortress, and nobody pays for a war that is over already.
- Weapons can damage structures now. The server took their ordinary blow for a skill, because it has a mastery in the data. No test had used the real one.
- A war ends no look, and the trace mark, Duplicate and Death Essence do nothing to a structure.

## Verification

- Full run at `73e2810`, on main `cbd233f` with pull request 123: 1,432 regular tests and 248 with PostgreSQL passed, and all 12 scripted play scenarios. Not run there: `gm_is_limited_to_the_selected_slot` (needs a prepared GM character) and three portal test files (npm packages not installed). Both came with main.
- After merging main 1498548 and pull request 118, with 1.696 data and a disposable PostgreSQL: 464 agent tests around the war, looks, trace mark, visibility, damage and spawns pass, and 52 of the shared crate. `the_shipped_gates_lead_into_their_fortress` and both tests of the whole schedule pass when each runs alone, as they must.
- `monsters_of_the_donwhang_cave_spawn_on_the_floor_and_reach_a_player` failed once in that run and passed eight times alone. It places monsters at random, and an earlier log shows the same failure. This branch does not touch it.
- `war_transactions` and `fortress_transactions` ran against that database and pass. All migrations apply to an empty database. `silkroad-migrate` also applies this one to a database that already has the later ones of main.
- A test sends a structure through the visibility system to a client, together with a monster in the same message: first sight, late arrival, destroyed and removed.
- Official client: not tested. Rust client: not tested.

## Next

Follow the steps under "The war" in the system page with two official clients. The first moment inside the fortress matters most, because the client reads the structures there. Migration `20261231030000_fortress_war.sql` and a restart are required.
