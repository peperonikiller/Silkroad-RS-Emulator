# Battlefield of Infinity

Switch: `battlefield-of-infinity` under `[game.systems]`, on by default. All eight battlefields are closed until the owner fills in their fights. Then the arena manager in the towns shows no entry for them. Copies of the map are described in [dungeon calls](dungeon-calls.md).

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `705A` | client | u32 NPC, u8 2, u32 gate 228 to 235 | read. The window of menu entry `51` (hexadecimal) ends in the ordinary travel request | `00EF9E10`, `00D49050` |
| `B05A` | server | 1; or 2, u16 code (texts 0D) | read | known before |
| `7588` | client | u8 1 begin; or u8 3, u32 NPC return to town | read. No sender of 2 was found | `00D2EC4F`, `00866CB9` |
| `B588` | server | u8 kind, u8 1; or u8 kind, u8 2, u16 code (texts 27) | read | `00E0A760` |

Menu bits in `B045` (hexadecimal): `34` adds entry `51` "Battlefield of Infinity" to the manager in the town (NPC 26790), `35` adds entry `53` "Begin battle" to the manager inside.

## What the game data says

| Battlefield | Gate | Manager | Level | Players |
| --- | --- | --- | --- | --- |
| `solo-75`, `solo-85`, `solo-95`, `solo-105` | 228, 229, 232, 233 | 40419, 40420, 40423, 40424 | 71-80, 81-90, 91-100, 101-110 | 1 |
| `party-75`, `party-85`, `party-95`, `party-105` | 230, 231, 234, 235 | 40421, 40422, 40425, 40426 | the same four | 1 to 8 |

All use region 27091 with the entrance at 800, 800, 950. The level is the highest one the character ever reached. At most 200 copies of each. 2 entries a day. A party needs shared experience and items, and its leader enters first. Nobody enters the same copy twice. 5 minutes remain after the end.

## What is missing

The data has 89 monsters made for these battlefields, `MOB_MUHAN_AM_CRAB_CLON` (39629) to `MOB_MUHAN_SD_BLOODKHEPRI` (39717). It does not contain:

- which monsters come, how many, where and when
- the time limit
- the place of the Guardian Stone and what happens when it falls
- the effect of the Morph Stones (NPC 40427 to 40442)
- the rewards. Only the setting `REF_STRUCT_GUARD_REWARD_EXP_RATIO` is there (3 for `party-105`), without what it multiplies

Nothing of this is guessed. The Guardian Stone, the Morph Stones and rewards are not built. Monsters give their normal experience and drops.

## Fill in a fight

```toml
[game.dungeons.battlefields.solo-75]
minutes = 60
waves = [
    { seconds = 120, monsters = [{ code = "MOB_...", count = 5, x = 800.0, z = 1000.0 }] },
]
```

The region must be loaded: `MUHAN = 1` in `configs/cluster/region_bind_assoc.toml`, which is now in the shipped file. `x` and `z` are places in region 27091. A wave starts when nothing of the wave before lives, or when its seconds are over. The battle is won when the last wave is dead. A fight with an unknown monster code, a unique monster or a place where nothing can stand stays closed, and the log says why. A misspelled key stops the start.

## Rules

- The entry goes only through the manager in the town. The ordinary travel list never leads to these places, because it would put a player into the empty map of the open world.
- Without a party one player enters. A player in a party cannot enter a battlefield for one.
- Only the leader begins, once. If the leader is not in the copy, any member inside may begin, because nobody enters twice.
- All rules of [dungeon calls](dungeon-calls.md) for entering and leaving apply.

## Local choices

- The day of the entry limit is the UTC day. The limit counts for each battlefield on its own.
- 60 minutes if the fight names no time. At most 180 minutes, 50 waves and 100 monsters in a wave.
- With `dungeon-calls` off, the manager inside offers no exit. A return scroll, a logout or the end of the time leaves the copy.

## Battle Nostrum

Item 39746 (`ITEM_ETC_MUHAN_ALL_SPOTION`, type 3/3/1/13) restores 70% of maximum HP and MP, capped at each maximum. The 1.696 item parameters and the description `SN_ITEM_ETC_ALL_SPOTION_MUHAN_TT_DESC` agree on the amounts and the battlefield restriction.

The agent accepts a normal `704C` only for an admitted, living character in a waiting or fighting copy before its deadline. It uses the existing potion recovery rules, `B04C` stack count and `3057` bar update. Allowing use while waiting and the existing one-second reuse interval for this subtype are local choices pending a live comparison. This change opens no fights.

With a configured test fight, try two doses from town and from inside the battlefield. Starting at 10/100 HP and 90/200 MP, the town attempt should leave both doses intact. One successful use inside should leave 80/100 HP, 200/200 MP and one dose. Retry immediately, then reconnect to check the remaining stack. Compare official iSRO 1.696 with Rust. The automated test `battle_nostrum_only_restores_both_bars_in_the_admitted_copy` needs local Media.

## Unknown

- Which menu entry opens the return box that sends kind 3. The exit of entry 3E does the same.
- Whether the server should announce a wave. No message for it was found.

## Migration

`20261229000023_dungeon_entries.sql` adds `character_dungeon_entries`.

## Test with the official client

1. Start without a fight. The menu of the arena manager looks as before.
2. Fill in `solo-75` with two small waves and restart. The menu has "Battlefield of Infinity". Choose the first battlefield at level 75.
3. Inside, talk to the manager and begin the battle. The first wave appears. Begin again. It is refused with a text.
4. Kill the first wave. The second one comes after a few seconds. Kill it. After 5 minutes the player is back in the town.
5. Enter a second and a third time on the same day. The third time is refused.
6. Try at level 70 and with a cape. Both are refused.
