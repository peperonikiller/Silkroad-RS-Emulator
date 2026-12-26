# Potion recovery

Codex - In progress - Priority 5, owner request. [Contributor board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8085545696)

**Branch and pull request** `fix/scaled-potion-recovery`

**Matching work in the other repository** None. Existing item and bar packets.

**Files and packets** Agent game/inventory.rs potion handling and tests, game/potion.rs, registration, docs/auto-potion.md, roadmap. 0x704C, 0xB04C and 0x3057. Separate from passive recovery, skill healing and stack split work.

## Changes

Scale flat HP and MP by level and the corresponding attribute. Stage recovery in five parts and keep percentage grains immediate.

## Verification

Pending agent, packed data and isolated database tests. Neither client tested live yet.

## Next

Check timing, overlap, status changes, limits and consumption. No migration expected.
