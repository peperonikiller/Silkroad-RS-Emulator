# Potion recovery

Codex - Done - Priority 5, owner request. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085545696)

**Branch and pull request** `fix/scaled-potion-recovery` [PR #95](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/95)

**Matching work in the other repository** None. Existing item and bar packets.

**Files and packets** Agent game/inventory.rs, game/potion.rs, game/potion_tests.rs, game/mod.rs, comp/player.rs, docs/auto-potion.md, README and roadmap. 0x704C, 0xB04C and 0x3057. Separate from passive recovery, skill healing and stack split work.

## Changes

Scale flat HP and MP by level and the corresponding attribute. Stage recovery in five parts and keep percentage grains immediate.

## Verification

- Locked workspace build check passed with warnings.
- Agent, persistence, data and protocol suites on top of 32a9b1c passed 1,108 tests with 189 opt-in tests skipped.
- All 21 focused tests passed with the local 1.696 packs and disposable PostgreSQL schema, including seven skipped by the regular run. They cover all 18 standard recovery rows, both cooldown schedules, exact tick boundaries, changed attributes, stacking, Zombie, death and loading, observer packets and inventory/vital writes.
- Official client data and detached server peers checked. No live official-client timing comparison. Rust client unchanged and not run.

## Next

Deploy the game agent at the next planned update. No migration, client update or matched revision required. Use the [manual comparison](../docs/auto-potion.md#recovery-amounts) to check the community timing and rounding assumptions in game.
