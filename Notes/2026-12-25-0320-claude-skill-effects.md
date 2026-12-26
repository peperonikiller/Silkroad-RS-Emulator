# Skill effects that cost MP and did nothing

Claude · Handoff · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. Give the audited skills the effect that the 1.696 client describes for them.

**Branch and pull request:** `fix/skill-effects`, [draft PR 67](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/67) · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060615194)

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-game-base` (`balance.rs`, `bad_status.rs`, `combat_engine.rs`, `skill.rs`), `silkroad-agent/src/game` (`reflect.rs` (new), `action.rs`, `status.rs`, `passive.rs`, `combat_stats.rs`, `damage.rs`, `inventory.rs`), `silkroad-agent/src/agent` (`system.rs`, `component.rs`, `goal.rs`), `silkroad-agent/src/comp/status.rs`, `docs/skill-parity.md`. The layouts of 303D, 30D0, B0BD and B072 stay as they are. 30D2 and 3057 are not touched. The cure code belongs to `fix/cure-pills`.

## Changes

One commit for each audit item. `docs/skill-parity.md`, section "Effects of skills in combat", lists every parameter with its meaning, read or inferred, and the numbers before and after.

- Curses: each has its own state and icon and uses the points or percent of the skill.
- Frostbite and Dull slow players and monsters (30D0 to everybody in sight).
- STR and INT blessings, the rogue sprint `hst2` and the bow range `ru`.
- The flower buff starts and ends for observers too.
- European attack passives raise the damage of the skills that ask for them.
- Damage on fallen targets, curses on hit and parry rate, returned damage, resistances.

- A curse on an enemy lands with B071 after its cast time. Before, B071 was missing and the caster stayed in the casting pose (found with official clients, skill 8997). The rules are checked again at the release. See "When a curse lands" in `docs/skill-parity.md`.
- An imbue rolls every state on its own chance. Before, only the first one counted.

Not built: slower attacks under Frostbite and Dull, `reat`, `onff`, `reqc`, attack values other than damage.

## Verification

On main `ca9c9a0`, Windows, with the packed 1.696 data:

- `cargo build --locked --bins --examples` and `cargo check --locked -p silkroad-agent --tests` pass.
- Targeted agent tests with `--include-ignored`: 231 passed, 17 failed. All 17 need a database address (`DATABASE_URL`) that was not set.
- `silkroad-game-base`: 22 of 22 selected tests. `silkroad-data`: 7 passed, `audit_skill_coverage` needs `SKILL_AUDIT_ROOT`.
- Before the rebase, all agent tests: 771 passed, 52 failed: 49 without a database, `packed_quest_routes` without a server configuration, and two quest tests that expect that no item data is loaded, which other ignored tests load.
- Recovery scenarios `-Closed` and `-MonsterSync` pass. They do not cast the changed skills.

Full run on `ca9c9a0`: 1,028 regular tests, 132 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed.

Official 1.696 clients on the local server, in a build together with the other open branches: Frostbite on a monster shows its icon and the blue body and slows it (speed 35.75), and the rogue sprint raises the speed from 50 to 74 for 15 seconds, seen by another player. Everything else was not checked there. States on players were left out, because the client of a player closed four times after a fire or ice hit, see the open claim about 30D2 and 3057 on issue 54. Rust client: not tested.

The curse release and the imbue states came after these runs. 77 targeted agent tests pass, with the packed data and the real packet registry. The four tests for the two faults fail with the old code. Full run on `a601c4a`, which has both: 1,029 regular tests, 134 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios passed. With official clients, in a build with the other open branches: 8997, 8543 and 10349 on a player, 8997 and 8543 on a monster. The caster walks at once, one icon each. Walking 0.35 s after the key ends the cast without a state. Ice imbue 91 gives freezing and frostbite, alone and together, seen by three clients. A target that leaves the range during the cast was not tried.

## Next

1. Official client, two characters: cast 8997 on a player and on a monster, walk right after it, cast again, and watch from the second character. Repeat and walk during the cast.
2. Live check with the official client, two characters: a curse and its icon, Frostbite on a player, a blessing in the character window, the flower buff from a second character, a returned hit.
3. Decide on the inferred numbers in `crates/silkroad-game-base/src/balance.rs`.
4. `fix/cure-pills` changes `status.rs`, `bad_status.rs` and `comp/status.rs` too. The branch that merges second has to join them. For the imbue keep the list `imbue_states` and pass the level of the entry to `apply`.
5. `feature/stealth` hides players. Its merge has to add `sight.can_see(caster, target)` to the release check of `Support::Curse` in `action.rs`.
6. B0BD carries one more byte for songs and dances (`efta`, client 00DCDA90). The server does not send it, so the client misreads their timer. Read from code, not fixed here. Fixed in [party skill effects](2026-12-25-1115-claude-party-skill-effects.md).

No migration. A restart of the agent server is enough.
