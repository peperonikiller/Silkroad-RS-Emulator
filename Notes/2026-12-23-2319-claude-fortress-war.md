# Fortress ownership, gates and taxes

Claude · Handoff · Endgame system, built from the client's code. It lists owners, opens the gates to them and collects shop taxes. The war itself is not built.

**Branch and pull request:** `rs/fortress`, no pull request yet

**Matching work in the other repository:** the Rust client reads `B045` through the shared crate and needs this revision, because the message is one byte longer

**Files and packets:** `silkroad-agent/src/game/fortress`, `crates/silkroad-protocol/src/fortress.rs`, `705D`, `B05D`, `705E`, `B05E`, `385F`, `B045`

## Changes

See [the page](../docs/systems/fortress-war.md). It has every subcommand and layout, the rules, the local choices and what a war needs.

## Verification

CHECKS

The database test is ignored and did not run, because there is no database here. The official client and the Rust client were not tested.

## Next

Apply `20261229000026_fortress.sql`. Name a guild in `[game.fortress.owners]` and restart the agent. Follow the test script on the page. The war needs structure positions that the client files do not have.
