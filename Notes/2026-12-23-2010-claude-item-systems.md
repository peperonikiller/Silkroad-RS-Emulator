# Free PvP, item extras and crafting

Claude · Handoff · Official-client gaps, code complete stage. Adds three systems behind switches that are off by default.

**Branch and pull request:** `wip/sys-items`, merged by the coordinating session

**Matching work in the other repository:** none

**Files and packets:** `game/free_pvp.rs` (`7516`), `game/withdrawal.rs` (`7202`, `7203`), `game/crafting/` (`7534`, `7538`, `3535`), shared edits in `game/checkout.rs`, `persistence/mod.rs`, `game/attack.rs` and the damage paths

## Changes

- [Free PvP](../docs/systems/free-pvp.md), switch `free-pvp`
- [Item and skill extras](../docs/systems/item-extras.md), switch `item-extras`. Item lock, avatar options and five other requests are described there but not handled
- [Crafting](../docs/systems/crafting.md), switch `crafting`
- The checkout transaction can now carry a skill, mastery or recipe change. Periodic and final saves leave skill points and masteries out while such a transaction runs

- Recipe scrolls teach the 24 Ultra Smith recipes. Crafting now has the slots of the client window: one for each degree of element, not two different elements
- Guild point contribution takes the skill points in one transaction. The live balance changes after the commit, and saves leave the points out until the result is known
- Pets and NPCs cannot be hurt by players. Crafting stops when a stall or a purchase holds the bag
- After a review: skill points gained while a transaction runs are saved, players cannot attack themselves, the beginner mark of other players is in its own field, and all effects from players end with the fight

## Verification

- Agent tests: 408 passed, 71 ignored. Protocol tests with `v657`, persistence and data tests: all passed. `cargo check --all-targets` passed with and without the two cargo features.
- With `SILKROAD_MEDIA_PK2`, run one at a time: `full_schedule`, `packed_media_teaches_26_recipes_at_npcs_and_24_with_scrolls` and `packed_player_skills_can_be_taken_back_completely` passed.

No official-client or Rust-client test ran. No database test ran.

## Next

- Apply the migration `20261227000014_crafting.sql` and restart the agent before turning `crafting` on.
- Run the ignored tests with `SILKROAD_TEST_DATABASE_URL`, then the client steps at the end of each page.
