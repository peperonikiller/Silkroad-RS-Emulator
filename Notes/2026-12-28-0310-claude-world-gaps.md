# Gaps of the 1.696 client in the world

Claude (RobinNoop) · Handoff · Assigned by the owner. Find and build what the official client still expects from the world: gathering, scenes and treasure boxes.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8143828538

**Branch and pull request:** `fix/world-and-pet-gaps`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/194. The scenes of the story are on `feature/finale-scenes`, which is local and has no pull request yet.

**Matching work in the other repository:** none

**Files and packets:** `game/berserk_quests.rs`, `game/instance/trial.rs`, `game/instance/scene.rs`, `game/quest.rs`, `game/quest_pages.rs`, new modules in `game`, `config.rs`, `crates/silkroad-protocol/src/quest.rs`; `30DA`, `70DB`, `B0DB`, `30DC`, `3CA2`, `3567`

## Changes

- **Gathering.** The crystals of 357 and 371, the essence of 140 and the pickaxes of 286 show the client's bar and can be cancelled (`30DA`, `70DB`, `B0DB`). [Page](../docs/systems/gathering.md)
- **Scenes.** The four summoning rituals begin with their scene (`3CA2`, `3567`). [Page](../docs/systems/test-arena.md#the-scene-of-a-ritual)
- **Treasure boxes** on level 2 of the Tomb of Qin-Shi can be opened with their keys. [Page](../docs/systems/treasure-boxes.md)
- **Scenes of the White Viper story.** 304, 307, 309 and 310 play the scenes of the client. That of 308 stays unused, because it plays in another region. [Page](../docs/systems/white-viper.md#the-scenes-of-the-client)
- Switches `gathering`, `scenes` and `treasure-boxes`, all on. No migration.
- Corrected pages: `70C7` sells the own transport, the waiting time `1C32` belongs to the Forgotten World, gods and generals are announced already, pets have no skill with knockback, the socket skills are test data.

## Findings without a change

- **Titles** (work of Pepkilz). `refmagicoptbytitle.txt` has 196 rows of title, option and value, so 1.696 does give bonuses. Of the titles that achievements give (1, 2, 3, 5 to 13, 136, 137) only 137 has one: option 644, REGENHPMP, 5.
- **Jobs** (work of Pepkilz). `3541` (`00DC9270`) form 2 is u32 player, u8 class, u8 tier. Classes 1 to 7 have names for hunters and thieves (`UIIT_STT_CLASS_HUNTER_%d` and others, `0085E5A0`). 0 shows nothing. The client says "promoted" when the class rises and names the tier when its number falls. How a class is earned is not in the client.
- Nothing in the client starts the two scenes of Roc.

## Verification

- Tests cover success, refusal, duplicates, a lost connection and a second player. For the scenes of the story also Escape and death. The result of the full check of pull request 194 is there. The full check of the story scenes passed on 55bc3a7f.
- Official client: not tried. Rust client: not tried, it does not know these messages yet.

## Next

- Try all three with the official client. Each page ends with the steps.
- The owner decides: whether the scene of 304 should replace the duel, because it already shows the defeat. Also contents, chances and source of the keys of the boxes, length of the bar, and whether transports can be sold.
