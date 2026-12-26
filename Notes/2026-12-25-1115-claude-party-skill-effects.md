# Songs, links and walls that cost MP and did nothing

Claude · Handoff · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. Give songs, dances, party links and the ice and fire walls the effect that the 1.696 client describes.

**Branch and pull request:** `feature/party-skill-effects`, based on `fix/skill-effects` (draft PR 67), [draft PR 75](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/75) · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8069844490)

**Matching work in the other repository:** needed before the Rust client moves to this revision, see "Next".

**Files and packets:** `crates/silkroad-protocol` (B0BD, the buff list of a spawn, 7074 action 5, three error codes of B070), `crates/silkroad-game-base` (`balance.rs`, `combat_engine.rs`), `silkroad-agent/src/game` (`toggles.rs` and `links.rs` (new), `support.rs`, `action.rs`, `damage.rs`, `reflect.rs`, `status.rs`, `passive.rs`, `pulses.rs`, `attack.rs`, `join.rs`), `silkroad-agent/src/comp/status.rs`, `docs/skill-parity.md`. 30D2 and 3057 are not touched.

## Changes

One commit each. `docs/skill-parity.md`, section "Party skills", lists every rule and says whether it is read, inferred or a local decision.

- Songs, dances, Awesome World and walls stay on, cost MP every five seconds and end by the rules of the client. Songs and dances reach the party within 70 m.
- B0BD and the buff list of a spawn carry the role byte of the 139 skills with `efta`. Endless buffs have timer mode 1.
- Damage quotas, fences, Protect and Mana Switch work on both sides and end together. The server reads the cancel request with the token of a link.
- Ice and fire walls hold physical or magical hits until their own health is gone.
- `odar` absorbs damage instead of taking MP like Snow Shield.

- A first version sent buffs as the new type `BuffAdded`, which had no encoder in the registry. A real server dropped every B0BD. The registry now sends `BuffAdded` and reads `TimedItemBuffAdded`, so the Rust client keeps its type. `every_update_has_an_encoder_of_its_own_type` covers every packet of `SelfUpdate` and `OtherUpdate`.

## Verification

Windows, packed 1.696 data, based on 25440b2:

- `cargo check --locked --workspace` passes. The first two commits pass `cargo check -p silkroad-agent --tests` on their own.
- Agent, all tests in one process with `--include-ignored`: 831 passed, 25 failed. 21 had no `DATABASE_URL`. They pass on a disposable PostgreSQL cluster (321 of 322 in that run). The other four (two in `more_quest_tests`, `late_things_vanish_after_the_last_copy_closed`, `the_shipped_gates_lead_into_their_fortress`) pass when run alone. They share global game data with other tests of the process. That these four also fail together without this branch was not checked.
- `silkroad-protocol` 175, `silkroad-data` and `silkroad-game-base` 58 passed, 1 ignored.
- With five single lines undone (role byte, upkeep, moved damage, wall, cancel by token), 13 of the new tests fail.
- Recovery scenarios `-Closed`, `-Party` and `-MonsterSync` pass. `-Party` now also casts the first ice wall on the real server: its caster and a second client both read B0BD with timer mode 1, and B072 after the cancel. The others do not use the new skills.
- Full run on `aa0a650`: 1,056 regular tests, 140 opt-in tests with PostgreSQL and the client data, 19 control panel tests and all ten recovery scenarios pass.
- Official client, three clients, in a build with the other open branches: songs, dances, Awesome World, a fence, a damage quota and an ice wall work. A player who signed in next to a playing bard saw the icon but not the music effect. The list of a spawn named every buff as given by somebody else. It now tells whose it is, which is not checked with the client yet. Not tried: links and walls against monsters, Protect, Mana Switch, a hit that ends a song. Rust client: not built and not tested.

## Next

1. The music effect for a player who arrives later is confirmed, by signing in and by walking up. The live steps are at the end of "Party skills" in `docs/skill-parity.md`.
2. The Rust client has to add `NoMusic` (0x32) and `NoOwnMusic` (0x57) to `attack_error` in `src/fight.rs`. The match there has no default, so it does not compile with this revision otherwise. It should also show a buff with timer mode 1 without a countdown. `ActiveBuffData` has the new field `own`, so the patterns in a test of `src/interaction.rs` need `..`.
3. `feature/stealth` conflicts in three places. `action.rs`: keep `stealth::end` and spend `price`. `join.rs`: `tell(buff.added(game_entity.unique_id))`. `support.rs`: keep both lines. Its documentation calls `skc` unknown. For songs and dances the third number is read here as the chance that a hit ends them. `fix/cure-pills` merges without conflicts.
4. Decide on the local numbers: `wall_loss` and `PARTY_AURA_CHECK_MS` in `crates/silkroad-game-base/src/balance.rs`.
5. A Mana Switch cast on a monster costs MP and does nothing.

No migration. A restart of the agent server is enough.
