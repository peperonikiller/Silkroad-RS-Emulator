# Battlefield of Infinity

Switch: `battlefield-of-infinity` under `[game.systems]`, on by default. All eight battlefields are open. If none is, the arena manager in the towns shows no entry for them. Copies of the map are described in [dungeon calls](dungeon-calls.md).

## Messages

| ID | Direction | Layout | Evidence | Address |
| --- | --- | --- | --- | --- |
| `705A` | client | u32 NPC, u8 2, u32 gate 228 to 235 | read. The window of menu entry `51` (hexadecimal) ends in the ordinary travel request | `00EF9E10`, `00D49050` |
| `B05A` | server | 1; or 2, u16 code (texts 0D) | read | known before |
| `B045` | server | with menu bit `1F`: u16 battle arena, u16 mask of the battlefields | `01` to `08` solo 75 to 105, `10` to `80` party 75 to 105 | `00DC6520`, `00D24060` |
| `7588` | client | u8 1 begin; or u8 3, u32 NPC return to town | read. No sender of 2 was found | `00D2EC4F`, `00866CB9` |
| `B588` | server | u8 kind, u8 1; or u8 kind, u8 2, u16 code (texts 27) | read | `00E0A760` |
| `3592` | server | u8 not used, u8 kind (hexadecimal), then: `40` nothing "Battle began."; `41` u8 wave "STAGE 1" with a sound; `42` u8 end; `43` and `44` nothing; `45` nothing "You cannot modify party information here."; `46` u8 entries left today | read | `00E0A7D0` |

The end is 1 "Mission Completed" with the town in 3 minutes, 2 "Mission Failed" because the Guardian Stone fell, with the town in 10 seconds, or 3 when nobody began the battle within 5 minutes. `43` removes the skill bar of a transformation, which the server does with `320E`. `44` plays the sound and the effect of a repair on the treasure box (type 1/2/7) that the client keeps at `+5E8` when one appears (`00D3640C`). The server sends neither of them.

The Guardian Stone is `CICMuhanGuardStruct` (type 1/2/6). When it appears (`3015`, `3019`) it has a u32 health before the world ID, and then the same fields as an NPC (`009EADD0`). The client takes the maximum from its own data. `B045` for a selected stone has the health, the menu mask and one more byte (`00DC6F18`), which the server leaves at 0.

Menu bits in `B045` (hexadecimal): `34` adds entry `51` "Battlefield of Infinity" to the manager in the town (NPC 26790). Its list comes from the mask in `B045`, which the client reads only with bit `1F`. The server lists every battlefield with a fight. When the battle arena is off, the first word is 4, a kind without an entry. `35` adds entry `53` "Begin battle" to the manager inside, `36` adds the question of a Morph Stone.

## What the game data says

| Battlefield | Gate | Manager | Level | Players |
| --- | --- | --- | --- | --- |
| `solo-75`, `solo-85`, `solo-95`, `solo-105` | 228, 229, 232, 233 | 40419, 40420, 40423, 40424 | 71-80, 81-90, 91-100, 101-110 | 1 |
| `party-75`, `party-85`, `party-95`, `party-105` | 230, 231, 234, 235 | 40421, 40422, 40425, 40426 | the same four | 1 to 8 |

All use region 27091 with the entrance at 800, 800, 950. The level is the highest one the character ever reached. At most 200 copies of each. 2 entries a day. A party needs shared experience and items, and its leader enters first. Nobody enters the same copy twice.

## What is missing

The data has 101 monsters made for these battlefields, `MOB_MUHAN_AM_CRAB_CLON` (39629, level 21) to `MOB_MUHAN_NIGHTMARE_SERPENT` (39729, level 120). It does not contain:

- which monsters come, how many, where and when
- the time limit
- the place of the Guardian Stone
- the places of the Morph Stones (NPC 40427 to 40442). What they do is in the data, see below
- the rewards. Only the setting `REF_STRUCT_GUARD_REWARD_EXP_RATIO` is there, without what it multiplies. The window of the entrance says "Rewards not released during match" (`UIIT_MSG_MUHAN_JOIN_WINDOW_DESCRIPTION_*`). The text after a victory (`UIIT_MSG_WAVE_CLEAR`) says "Please get the items around the box", so a treasure box (40459, `NPC_MUHAN_TREASUREBOX_SOLO_95`) with items around it belongs to the end. No file says which items

## The reward

The monsters of a battlefield give no EXP and no loot. A victory pays, and only those who are inside when the last monster dies:

- the EXP that all monsters of the fight are worth outside, times the reward ratio of the battlefield. A party shares it with the usual party bonus
- the skill EXP in the same way, and twice as much, as the announcement says
- the loot of all monsters on the ground, up to six metres around the stone. Everybody has a heap of gold of the same size, and the other items go around. After 30 seconds they are free for all, as everywhere
- one arena coin (27465) in the item chest, see [the fights](#the-fights)

The coin and the order (nothing before the victory) are from the client and the announcement. The amounts, the spread and what the ratio multiplies are local decisions. The treasure box itself does not appear. Pets grow from every kill, as elsewhere, and berserk points come as usual.

## The Guardian Stone

| Battlefield | Stone | Health | Reward ratio |
| --- | --- | ---: | ---: |
| `solo-75` | 39628 | 2,250,000 | 2 |
| `solo-85` | 40780 | 3,000,000 | 2.6 |
| `solo-95` | 40783 | 6,075,000 | 3.8 |
| `solo-105` | 40784 | 4,500,000 | 4.1 |
| `party-75` | 40781 | 2,625,000 | 1.7 |
| `party-85` | 40782 | 5,250,000 | 1.7 |
| `party-95` | 40785 | 10,125,000 | 2.2 |
| `party-105` | 40786 | 7,875,000 | 3 |

The client says "Protect the Guardian Stone in the middle of the battlefield". The stone stands there from the opening of the copy. Every monster of the battlefield goes for it. `REF_STRUCT_GUARD_MONSTER_AGGRO` is 100,000 in all eight worlds. The server takes it as the hostility that each monster has towards the stone, so a player draws a monster away with 15% more than that. When the player dies or leaves, the monster turns back to the stone. Players and pets cannot hurt the stone, and debuffs do not work on it. When it falls, "Mission Failed" appears and the town follows after 10 seconds.

## Fill in a fight

```toml
[game.dungeons.battlefields.solo-75]
minutes = 60
waves = [
    { seconds = 120, monsters = [{ code = "MOB_...", count = 5, x = 800.0, z = 1000.0 }] },
]
```

The region must be loaded: `MUHAN = 1` in `configs/cluster/region_bind_assoc.toml`, which is now in the shipped file. `x` and `z` are places in region 27091. A wave starts when nothing of the wave before lives, or when its seconds are over. The battle is won when the last wave is dead. A fight with an unknown monster code, a unique monster or a place where nothing can stand stays closed, and the log says why. A misspelled key stops the start.

## The fights

`config-templates/battlefields.toml` has the fights that the server uses. A fight in `agent_server.toml` replaces the one with the same name, and `waves = []` closes it.

An [announcement of 28 February 2012](http://www.silkroadforums.com/viewtopic.php?f=1&t=131047), read as a copy in a forum, has these rules: 20 stages, the strongest monster in the last one, monsters from three levels below the player to five above, two entries for each player, and for the victory EXP, twice the skill EXP, gold and one arena coin. It recommends four players for a party.

The game data has exactly ten monsters for each band of ten levels, one for each level. So each of them comes in two stages. Their numbers, their places and the times are invented.

Each stage has 120 seconds, and a fight 60 minutes. Put `MOB_MUHAN_` in front of the name. The numbers are those of one stage.

| Stages | `-75` | `-85` | `-95` | `-105` | Monsters solo | Monsters party |
| ---: | --- | --- | --- | --- | ---: | ---: |
| 1, 2 | `TK_BONESOLDIER_CLON` | `TQ_TOMBSOLDIER_CLON2` | `TQ_SNAKESLAVE_CLON2` | `SD_WENEG` | 6 | 15 |
| 3, 4 | `RM_ROCKY_CLON` | `RM_ANTELOPE_CLON` | `TQ_SNAKEWOMAN_CLON2` | `SD_KEISAS` | 6 | 15 |
| 5, 6 | `RM_FEATHERMASK` | `TQ_QINSHITOMBSTONE_CLON` | `TQ_SNAKESLAVE_CLON` | `SD_SAND_HYENA` | 6 | 15 |
| 7, 8 | `TK_BONEHUNTER_CLON` | `TQ_TOMBARCHER_CLON2` | `TQ_SNAKEDEMON_CLON2` | `SD_RERET` | 6 | 15 |
| 9, 10 | `RM_GOAT_CLON` | `RM_WINGTRIBESPEAR_CLON` | `TQ_SNAKESLAVE` | `SD_MUMMY_RAGE` | 8 | 20 |
| 11, 12 | `TK_BONEHUNTER` | `TQ_TOMBSTONEGHOST_CLON2` | `TQ_SNAKEDEMON_CLON` | `SD_TELBASTA` | 8 | 20 |
| 13, 14 | `TK_BONEMAGE_CLON` | `RM_WINGTRIBESPEAR` | `TQ_SNAKEMAN_CLON2` | `SD_EVILBUG` | 8 | 20 |
| 15, 16 | `RM_WINGTRIBE_CLON` | `TQ_ROYALSOLDIER_CLON2` | `TQ_SNAKEMAN_CLON` | `SD_BLOODKHEPRI` | 8 | 20 |
| 17, 18 | `TK_BONEGENERAL_CLON` | `TQ_ROYALSOLDIER_CLON` | `TQ_SNAKEMAN` | `SD_AKERU` | 10 | 25 |
| 19, 20 | `RM_WINGTRIBE` | `TQ_TOMBBUGGHOST_CLON2` | `TQ_MANGNYANG` | `SD_SOPEDU` | 10 | 25 |
| All HP of a solo fight | 1.6 million | 2.6 million | 4.2 million | 6.0 million | 152 | 380 |

The names have ten more monsters for levels 111 to 120, but the client has no battlefield for them.

## Morph Stones

A fight may name places for the two stones of its battlefield. Without them there are none.

```toml
[game.dungeons.battlefields.solo-75]
morph-stones = [
    { code = "NPC_MUHAN_CHANGE_SOLO_75_A", x = 780.0, z = 1000.0 },
    { code = "NPC_MUHAN_CHANGE_SOLO_75_B", x = 820.0, z = 1000.0 },
]
```

A yes to the question of a stone turns the player into its monster for 15 minutes. The skill bar then holds the two attacks of this form, and nothing else can be cast. [Transformations](transformations.md) has the messages and rules.

## Rules

- The entry goes only through the manager in the town. The ordinary travel list never leads to these places, because it would put a player into the empty map of the open world.
- Without a party one player enters. A player in a party cannot enter a battlefield for one.
- Only the leader begins, once. If the leader is not in the copy, any member inside may begin, because nobody enters twice.
- Whoever arrives before the battle reads how many entries are left today. Whoever arrives later sees the number of the current wave.
- If nobody begins within 5 minutes of the opening of the copy, the battlefield ends and everybody is back in the town after 10 seconds.
- Everybody inside sees "Battle began." and the number of each wave. After the last wave 3 minutes remain, as the text says.
- Nobody leaves the party inside, and nobody is put out of it. The client has a text for it. A lost connection still ends the membership.
- All rules of [dungeon calls](dungeon-calls.md) for entering and leaving apply.

## Local choices

- The Guardian Stone stands at 730, 960, in the middle of the round picture on the platform. The data names no place.
- The day of the entry limit is the UTC day. The limit counts for each battlefield on its own.
- The announcement turns every player into a monster when the battle begins. Here nobody has to, because the data has Morph Stones for it.
- 60 minutes if the fight names no time. At most 180 minutes, 50 waves and 100 monsters in a wave.
- The 5 minutes to begin count from the opening of the copy, not for each member. After they are over 10 seconds remain. The text only says "shortly".
- When the 60 minutes are over during a battle, everybody goes home with the usual warnings before. No text for a defeat by time was found.
- With `dungeon-calls` off, the manager inside offers no exit. A return scroll, a logout or the end of the time leaves the copy.

## Battle Nostrum

Item 39746 (`ITEM_ETC_MUHAN_ALL_SPOTION`, type 3/3/1/13) restores 70% of maximum HP and MP, capped at each maximum. The 1.696 item parameters and the description `SN_ITEM_ETC_ALL_SPOTION_MUHAN_TT_DESC` agree on the amounts and the battlefield restriction.

The agent accepts a normal `704C` only for an admitted, living character in a waiting or fighting copy before its deadline. It uses the existing potion recovery rules, `B04C` stack count and `3057` bar update. Allowing use while waiting and the existing one-second reuse interval for this subtype are local choices pending a live comparison.

Tried in the official client on 29 December 2026: inside the battlefield one dose filled about 70% of both bars at once, and one item was gone.

With a configured test fight, try two doses from town and from inside the battlefield. Starting at 10/100 HP and 90/200 MP, the town attempt should leave both doses intact. One successful use inside should leave 80/100 HP, 200/200 MP and one dose. Retry immediately, then reconnect to check the remaining stack. Compare official iSRO 1.696 with Rust. The automated test `battle_nostrum_only_restores_both_bars_in_the_admitted_copy` needs local Media.

## Unknown

- Which menu entry opens the return box that sends kind 3. The exit of entry 3E does the same.

## Migration

`20261229000023_dungeon_entries.sql` adds `character_dungeon_entries`.

## Test with the official client

1. Close all eight fights with `waves = []` and restart. The menu of the arena manager has no entry for them.
2. Fill in `solo-75` with two small waves and restart. The menu has "Battlefield of Infinity". Choose the first battlefield at level 75.
3. Inside, the text about the entries that are left appears. Talk to the manager and begin the battle. "Battle began." and "STAGE 1" appear, and then the first wave. Begin again. It is refused with a text.
4. Kill the first wave. "STAGE 2" comes after a few seconds. Kill it. "Mission Completed" appears, and after 3 minutes the player is back in the town.
5. Enter a second and a third time on the same day. The third time is refused.
6. Enter and do not begin. After 5 minutes a text appears and the player is back in the town.
7. Begin and stay away from the monsters. They hit the Guardian Stone in the middle. When it falls, "Mission Failed" appears, and after 10 seconds the player is back in the town.
8. Try at level 70 and with a cape. Both are refused.
