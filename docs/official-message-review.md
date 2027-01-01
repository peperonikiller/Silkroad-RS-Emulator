# Messages that the server does not send

The official 1.696 client has a handler for each message here, and on 27 December 2026 the server sent none of them. It sends `B0BC` since. This page says for each one whether an existing part of the server should send it, so that nobody has to look again. It goes with the [review of the requests](official-request-review.md).

The layouts come from the handler at the given address in the client named in [systems/README.md](systems/README.md#reading-the-client). "Part" means that only the start of the handler was read. Such a message must not be sent before somebody has read the rest: a short message leaves the client with wrong data.

## Built after this review

| ID | What | Page |
| --- | --- | --- |
| `B259` | Guild soldier ability refusals | [Mercenaries](systems/mercenaries.md) |
| `B25A` | Guild troop dismissal | [Companions](systems/companions.md) |
| `B4F8` | Full skill recall refusals | [Skill recall](systems/skill-recall.md) |
| `3592` | Waves, victory and defeat | [Battlefield of Infinity](systems/battlefield-of-infinity.md) |
| `320D`, `320E` | Skill bar of a transformation, and its end | [Transformations](systems/transformations.md) |
| `366D`, `3120`, `3124`, `3611`, `305C`, `330F`, `3426` | News, effects and returned skill points | [News of the server](systems/announcements.md) |
| `30DA`, `B0DB` | Collecting something in the world, and its end | [Gathering](systems/gathering.md) |
| `3CA2`, `3567` | A scene starts and ends | [Test arena](systems/test-arena.md#the-scene-of-a-ritual) |
| `304D` | u32 item on the ground: the owner lock ends (`00DDCEA0`). An item that the client does not know is ignored | Below |
| `3607` | u8 kind: "Survival Arena is in progress" (`00E0D8F0`) | [Survival arena](systems/survival-arena.md) |

`304D` goes to everybody who sees the item. All loot becomes free for everybody after 30 seconds, except quest items. The client's guide (`SRO_GGW_EVE_GETITEM`) says that the priority of the owner disappears as time passes, without a number. The 30 seconds come from [SRO Codex](../Notes/SROCODEX-MECHANICS.md#loot-ownership), which reads other server files.

## The server already does it

| ID | Address | Layout | Instead |
| --- | --- | --- | --- |
| `B024` | `00DD0200` | u32 object, u16 heading. The own character is skipped | A turn goes to everybody in view with `B021` |
| `B061`, `B063` | `00DBD8D0`, `00DB6920` | u8. 1: cannot leave the party in the dungeon. 2: cannot expel | `366A` prints the same two texts |
| `34B1` | `00D9BB10` | See [capture the flag](systems/capture-the-flag.md) | Sent since that event was built |
| `B680` | `00DCAB70` | See [boxes](systems/item-boxes.md) | Sent. The list missed it |
| `3E6E` | `00DBFC00` | Part. u8 kind, member joined, left or expelled | The party messages of [party basics](systems/party-basics.md) |
| `3E70`, `3E71` | `00DB9A50`, `00E00910` | Part. u8 kind, changes of a guild and of an academy | The guild and academy messages that the server sends |
| `385E` | `00DE6FF0` | Part. u8 kind, state of the fortress war | See [fortress war](systems/fortress-war.md) |
| `3070` to `3072`, `30C1` to `30C3`, `30E0` to `30E2`, `3C52` to `3C54` | `00DCC7B0`, `00DD6830`, `00DFE700`, `00DE6E40` | Start, parts and end of a long message | The short form of the same message. It has been enough so far |
| `B04F` | `00DCC500` | u8 not 1, u16 code | Not sent on purpose. The handler has texts only for riding (codes 4, `E406` to `E408`, `E40B`, `E40C`) and none for sitting. The sender `009FA680` waits for nothing, so a refusal without an answer leaves nothing open. A 1 is an error in the client |
| `B0A7` | `00DD4BE0` | u8 not 1, u16 code of error table 19 | Sent with 5 for a transformed player who has a full gauge ("Berserk gage cannot be used under the transformation state."). The table has no text for another reason, so nothing is sent then. The sender `0085A8E0` waits for nothing. A 1 is an error in the client |

## The client does nothing with it

| ID | Address | Evidence |
| --- | --- | --- |
| `3076` | `00DD82C0` | Empty function |
| `30A6` | `00DCCD90` | Stops at an assertion |
| `30EB` | `00DB6EB0` | Reads a u32 and forgets it |
| `30CF` | `00D9E240` | Reads u32 and u8 and forgets them |

## It belongs to something that this server does not have

| ID | Address | What | Missing |
| --- | --- | --- | --- |
| `30CC`, `30CD`, `30CE` | `00DC4AD0`, `00DC4B80`, `00DC4A20` | u16 murder level, u32 seconds of the penalty, u8 murders of the day | The server has no murderers: players fight only when both agree, a decision of the owner. The guide of 1.696 has the chapters about them, but all are empty |
| `3405` | `00D96020` | A block of chat or trade until a time | No such punishment, and the texts are Korean |
| `30E7` | `00DC87A0` | u8. 1: more than 100 m from the transport. 2: more than 30 m from a captured monster | "You cannot move" is a rule that the server does not apply. A captive that cannot follow appears again next to its captor, see [quests](npc-quests.md) |
| `30DC` | `00DD9E30` | u32 unused, u8. 1 starts action `80000020` of the own character | Unknown whether it ends, see [gathering](systems/gathering.md) |
| `315A`, `315D`, `3161` | `00DF9D70`, `00DF9B90`, `00DF9E00` | Possible lent item messages | Only the use of one (`715F`) is known |
| `315C`, `315E`, `B160` | `00DF9A90`, `00DF9B20`, `00DF94A0` | [Stall effect list](systems/item-extras.md) and cancellation reply | The list key is known. Which effects belong remains unverified. |
| `325C`, `325D`, `325E` | `00DF9510`, `00DF9930`, `00DF96F0` | Items with a time in the bag of a pet | No such items in the bag of a pet |
| `B0C0`, `B0C7` | `00DB8990`, `00DD4B60` | Replies to `70C0` and `70C7` | The same |
| `B03F`, `B0F6` | `00DC6230`, `00DB9630` | Replies to `703F` and `70F6` | The same |
| `B121`, `3154` | `00E0A5B0`, `00DBEF30` | Item Mall, results of buying silk | Left for the last phase |
| `B451` | `00DE6DE0` | Storage of a former server | One server never merges |
| `B580`, `B581`, `B583` | `00DFD890`, `00E05C20`, `00DFA040` | Item lock | Not wanted by the owner |
| `3587`, `B586` | `00E08F20`, `00E08C20` | Web pages and surveys | No such pages |
| `B58A` | `00DB97D0` | Reply to `758A`, one status byte and a u16 reason on failure | [Gori appraisal](systems/item-exchange.md) requires a verified payout table and daily limits |
| `B620` | `00E0B260` | u8 1, 2 or 3, after some a u8 level: an item as support for a level | No such support. The rewards are a decision of the owner |
| `34F2`, `3603`, `B4E3` | `00E067C0`, `00DFC5E0`, `00DFC570` | Moon event | Seasonal |
| `34F3`, `34F4` | `00DFB980`, `00DFBE80` | Halloween | Seasonal |
| `34FB`, `B4F9` | `00DFA6B0`, `00DFA4A0` | [Prize draw](systems/prize-draw.md) | Another task |

## Read, but no reason to send it

Nothing in the client says when the former server used these, and no part of this server waits for one.

| ID | Address | What was read |
| --- | --- | --- |
| `3011`, `302D` | `00D9C770`, `00D9B4A0` | u8 |
| `3055` | `00D96490` | Resets the client |
| `3058` | `00D99C40` | HP as a number above an object |
| `30CA` | `00DDC3C0` | u32 object, u8 bits |
| `30D1` | `00DD01E0` | Hands the message on to `01053010`, which was not read |
| `30EF` | `00DC32F0` | u8, u32 |
| `3200` | `00DCCF00` | u32 object, u32 speed of its actions |
| `3209`, `320A`, `320B`, `3530`, `3531`, `3532`, `3563`, `3596` | `00DFC6D0` to `00DF85B0` | Icons of further kinds beside the buffs |
| `320C` | `00DEB610` | Remaining times of such icons |
| `3486` | `00E028E0` | u32 minutes for a clock |
| `3487` | `00E027C0` | u32 minutes that have passed, u32 buff. An icon with a clock of 24 hours. The honor buffs of the academy use the ordinary messages |
| `34BE` | `00DF5690` | u32 packed date |
| `351E` | `00E05120` | u32, u8, u8 |
| `3514`, `3548` | `00DCBE50`, `00DCBCB0` | The window with the rewards of a quest. Both: u32 quest, u8 that is never used, text key. `3514` takes the amounts from the tables of the client. `3548` adds u8 count and rows of a u8 kind (1 gold, 2 EXP, 3 SP EXP, 4 SP: u32, 6 job EXP: u64). With more than one row it uses memory that it has freed, so it must not be sent. OK in this window is the only sender of `7515`. The server can open `3514` for the quests where both show the same amounts, see [the reward window](npc-quests.md#the-reward-window) |
| `354E` | `00DB88D0` | u32 object, u8 0 or 1. A lasting effect on a trade animal: 1 is `SKILL_TRADE_OFFENSIVE`, 0 the shield of hunters (type 1.2.1.6) or thieves (1.2.1.7). Any other object stops the client. Fits the shield of the caravans, which today only a text announces |
| `3546`, `357F` | `00DD7950`, `00DD7E70` | u32 fellow pet, u8 kind, u32 item. Turns the effect of an item on the pet on and off. The wrong item stops the client |
| `356B` | `00DE6D50` | u32 object, u8. `SYSTEM_AGGRO_EFFECT` on a character, on with 1. Nothing says for which monsters |
| `357D` | `00DFB790` | u32 object |
| `3104` | `00DBC490` | u32 player, u32 guild, text name. A new guild name above a player. The player must be in view, or the client stops. Not needed: `30FF` already shows a new guild name to everybody nearby |
| `3156` | `00DA2870` | The function that also reads `B155`, for the start and the end of processing. The server sends `B155`, also when the work is cancelled |
| `3123` | `00E04D50` | The gauge of a limit on playing time (`UIIT_STT_FATIGUE_SYSTEM_*`). No such rule here |
| `3153` | `00DC4C30` | See [companions](systems/companions.md) |
| `3C55` | `00DEB850` | u8 count, names of servers. Storages of merged servers in the menu of an NPC. None here |
| `B030` | `00DE4CC0` | u8, u16 |
| `B0BC` | `00DCE390` | Built for kinds 1 and 4, see [skills](skill-parity.md#numbers-without-a-swing). Kinds 2, 3 and 7 are read, and nothing says when they were used |
| `B0F8` | `00DBCE30` | 1 and the block of a whole guild as in `3101`, or 2 and u16 error. Puts the player into a guild. The server uses `3101` |
| `B423`, `B424` | `00DD9B60`, `00DD99F0` | Skills of a fellow pet. `B423`: u32 pet, u8 1 to 3, with 2 a u16. `B424`: u32 pet and two lists of u8 count and pairs of u32. No request belongs to them |
