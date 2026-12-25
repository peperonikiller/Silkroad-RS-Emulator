# Skill effects that cost MP and did nothing

Claude · In progress · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. Give the audited skills the effect that the 1.696 client describes for them.

**Branch and pull request:** `fix/skill-effects`, local only, no pull request

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-game-base` (`balance.rs`, `bad_status.rs`, `combat_engine.rs`, `skill.rs`), `silkroad-agent/src/game` (`reflect.rs` (new), `action.rs`, `status.rs`, `passive.rs`, `combat_stats.rs`, `damage.rs`, `inventory.rs`), `silkroad-agent/src/agent` (`system.rs`, `component.rs`, `goal.rs`), `silkroad-agent/src/comp/status.rs`, `docs/skill-parity.md`. The layouts of 303D, 30D0, B0BD and B072 stay as they are. 30D2 and 3057 are not touched. The cure code belongs to `fix/cure-pills`.

The claim on GitHub issue 1 is missing: this agent may not write there.

## Changes

One commit for each audit item. `docs/skill-parity.md`, section "Effects of skills in combat", lists every parameter with its meaning, read or inferred, and the numbers before and after.

- Curses: each has its own state and icon and uses the points or percent of the skill.
- Frostbite and Dull slow players and monsters (30D0 to everybody in sight).
- STR and INT blessings, the rogue sprint `hst2` and the bow range `ru`.
- The flower buff starts and ends for observers too.
- European attack passives raise the damage of the skills that ask for them.
- Damage on fallen targets, curses on hit and parry rate, returned damage, resistances.

Not built: slower attacks under Frostbite and Dull, `reat`, `onff`, `reqc`, attack values other than damage.

## Verification

On main `ca9c9a0`, Windows, with the packed 1.696 data:

- `cargo build --locked --bins --examples` and `cargo check --locked -p silkroad-agent --tests` pass.
- Targeted agent tests with `--include-ignored`: 231 passed, 17 failed. All 17 need a database address (`DATABASE_URL`) that was not set.
- `silkroad-game-base`: 22 of 22 selected tests. `silkroad-data`: 7 passed, `audit_skill_coverage` needs `SKILL_AUDIT_ROOT`.
- Before the rebase, all agent tests: 771 passed, 52 failed: 49 without a database, `packed_quest_routes` without a server configuration, and two quest tests that expect that no item data is loaded, which other ignored tests load.
- Recovery scenarios `-Closed` and `-MonsterSync` pass. They do not cast the changed skills.

No live check with the official client and none with the Rust client.

## Next

1. Live check with the official client, two characters: a curse and its icon, Frostbite on a monster and on a player, a blessing in the character window, the flower buff from a second character, a returned hit.
2. Decide on the inferred numbers in `crates/silkroad-game-base/src/balance.rs`.
3. `fix/cure-pills` changes `status.rs`, `bad_status.rs` and `comp/status.rs` too. The branch that merges second has to join them.
4. B0BD carries one more byte for songs and dances (`efta`, client 00DCDA90). The server does not send it, so the client misreads their timer. Read from code, not fixed here.

No migration. A restart of the agent server is enough.
