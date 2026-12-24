# Fortress ownership, gates and taxes

Claude · Handoff · Endgame system, built from the client's code. It lists owners, opens the gates to them and collects shop taxes. The war itself is not built.

**Branch and pull request:** `rs/fortress`, no pull request yet

**Matching work in the other repository:** the Rust client reads `B045` through the shared crate and needs this revision, because the message is one byte longer

**Files and packets:** `silkroad-agent/src/game/fortress`, `crates/silkroad-protocol/src/fortress.rs`, `705D`, `B05D`, `705E`, `B05E`, `385F`, `B045`

## Changes

See [the page](../docs/systems/fortress-war.md). It has every subcommand and layout, the rules, the local choices and what a war needs.

## Verification

- `silkroad-protocol` with `v657`: all tests pass (exit 0).
- `silkroad-agent`: 452 pass and one fails (exit 101). `schema::tests::every_migration_of_these_systems_is_looked_for` only accepts migrations up to number 19. Its range has to grow when the branches are merged.
- `full_schedule` and the test of the shipped gates pass with the local Media archive (exit 0).

The database test is ignored and did not run, because there is no database here. The official client and the Rust client were not tested.

## Next

Apply `20261229000026_fortress.sql`. Name a guild in `[game.fortress.owners]` and restart the agent. Follow the test script on the page. The war needs structure positions that the client files do not have.
