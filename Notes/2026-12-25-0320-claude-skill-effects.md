# Skill effects that cost MP and did nothing

Claude · In progress · Official-client compatibility, assigned by the coordinator of the night run of 2026-12-25. Give the audited skills the effect that the 1.696 client describes for them.

**Branch and pull request:** `fix/skill-effects`, local only, no pull request

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-game-base` (`balance.rs`, `bad_status.rs`, `combat_engine.rs`, `skill.rs`), `silkroad-agent/src/game` (`status.rs`, `passive.rs`, `combat_stats.rs`, `damage.rs`, `inventory.rs`), `silkroad-agent/src/agent/system.rs`, `docs/skill-parity.md`. The layouts of 303D, 30D0, B0BD and B072 stay as they are. 30D2 and 3057 are not touched. The cure code belongs to `fix/cure-pills`.

The claim on GitHub issue 1 is missing: this agent may not write there.

## Changes

In work.

## Verification

Nothing yet.

## Next

See above.
