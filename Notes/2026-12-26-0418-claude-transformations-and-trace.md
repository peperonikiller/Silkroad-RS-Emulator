# Special resurrection, trace mark and transformations

Claude (RobinNoop) · Handoff · Assigned by the owner: every part of the official client. Skill effects that were still missing.

**Branch and pull request:** `feature/transformations-and-trace`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8089532356)

**Matching work in the other repository:** none.

**Files and packets:** `game/revival.rs`, `game/status.rs`, `game/action.rs`, `game/visibility.rs`, `game/join.rs`, `game/hwan.rs`, `game/trace.rs`, `game/disguise.rs`, `game/inventory.rs`, `game/support.rs`, `game/mounts.rs`, `sync/system.rs`, `comp/status.rs`, `agent/system.rs`, `docs/skill-parity.md`, `docs/systems/transformations.md`. `B0BE`, `3028`, `3207`, the look in the spawn of a player.

## What changed

- The buff after a special resurrection keeps its HP, absorption and damage penalty through a sign-out, and its price is paid at every end except death.
- `atca` strikes targets in the listed states harder. `hwir` raises the berserk gain of the warlock, read as a factor of 1.1 (local choice). `reat` stays out: no number says what a lower strength does.
- Trace mark: `B0BE`, `3028` once a second after a movement, `B072`, for the caster alone.
- Death Essence (`mcap`, `msch` 1), Duplicate (2) and Illusion (3) with `3207` and the look in the spawn. The rules and which of them are local choices stand in [transformations](../docs/systems/transformations.md).

Changed after an independent review. The first five have a test that failed before, the last one has a test written with it:

- A trace mark ends when the name of its target changes. It used to survive an outfit change and tie the real name to the alias.
- No copy and no essence in an arena, no essence in a job outfit or a PvP cape either. Cape, arena and outfit end both looks. Illusion and guild wars stay as they were.
- A monster cannot call a horse or mount a transport.
- An essence is refused while a trade window or a stall holds the bag. Once paid for, it waits for its place instead of being lost after five seconds.
- An attack skill under way (`PerformingSkill`, for example a drawn bow) is dropped when its player becomes a monster.
- `3207` is held back from a viewer on a loading screen and sent afterwards.

No migration. The agent needs a restart. The Rust client does not read the look in the spawn or `3207` yet.

## Verification

Run with the 1.696 archives:

- `full_schedule_initialises_and_runs` and `full_schedule_runs_without_the_new_systems`, each alone: passed.
- After the review fixes and with main at `1ee91f4`: tests of the changed parts (resurrection, buffs, damage, berserk, passives, trace, disguises, stealth, summons, spawn, sync) and of free PvP, arena, mounts, jobs, raids and attacks. 347 passed in the agent and 27 in the protocol. Seven more in arena, jobs and login need a test database and stopped for lack of one.
- Full run at `53d4d8e`, on main `34b0dc6`: 1,335 regular tests and 222 with PostgreSQL passed, and all 12 scripted play scenarios.
- Not run there: `gm_is_limited_to_the_selected_slot` (needs a prepared GM character) and three portal test files (npm packages not installed). Both came with main.
- Not run: anything with the official client.

## To check with the official client

- Trace a player, walk away with the traced one, hide, and cancel the mark.
- Take an essence from a monster, look at the item, use it, and let a second player arrive later. Teleport and see that the own look is gone: the server sends no `B072` during a loading screen.
- Use an essence while another player is still on the loading screen, before and after their first look at the user. Both have to see the monster afterwards.
- Let a second player arrive while an Illusion is running. By the code of the client they see somebody else too.
- Use an essence while a bow is drawn: the pose has to end.
- Mark a player who then puts on a job outfit: the mark has to disappear from both maps.
- Duplicate a player and use a skill. The byte before the clothes is taken for the scale.

## Left out

The skills of a monster for a transformed player, `320D`, and kinds 5 to 7 of `msch`.
