# Build the remaining official-client systems

Claude · In progress · Owner request. The systems that server PR 23 left out, see the "Not built" parts of [docs/systems](../docs/systems/README.md).

**Branch and pull request:** `feature/remaining-systems`, pull request follows when it is ready

**Matching work in the other repository:** none planned. The Rust client is updated separately.

**Files and packets:** new modules under `silkroad-agent/src/game` and `crates/silkroad-protocol/src`, small edits in `input/system.rs`, `game/mod.rs`, `config.rs`, `schema.rs`, migrations from `20261229000001`.
Job progress and robbery (3541, 7533), pet potions, revival and fellow pets (7421 7425 7427 7547 725A 70C7 70C0 715F), avatar options 34A9, item lock (7580 7583 3585 7581), stall network (7461 7462 7463), titles 7602, 3204, chat kind 18, 7160 7619 758A 758B 7591, guild wars (7110 to 7114), guild roles 70FF, crests (347F 74F8 766C), mercenaries 7259, events, arenas, dungeons and fortress (7574 70ED 74F6 74DF 74E0 74B2 7604 7605 74D3 7588 766A 751A 751C 7519 751D 705D 705E 7450 7451 7586 759D 7679 7680 3567 70DB).

Academy and honour (7478, 7483) belong to [server PR 25](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/25) and are not touched. The Item Mall stays deferred.

## Changes

In progress.

## Verification

In progress.

## Next

Build the systems, review them independently, then open the pull request.
