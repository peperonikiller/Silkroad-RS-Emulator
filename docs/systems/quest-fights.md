# Fights of a party for a quest

Switch: `quest-fights` under `[game.systems]`, on by default. Five quests lead a party to strong monsters in a copy of a map of its own (`silkroad-agent/src/game/instance/vault.rs`).

| Quest | Level | Way in | Place | Foes, in this order |
| --- | ---: | --- | --- | --- |
| 141 Rahid 6 | 89 | "Meet Shaitan" at Shiphr (5905) | Region 25789, the room of Shaitan | Shaitan (5951) |
| 276 Secret Martial Arts Book 4 | 90 | Fake Head of Hyun (10544) near the statue in the middle of the first tomb level | The same place | Tomb generals 22640 to 22643 |
| 287 Vengeful Heart of Tomb Snake | 95 | Explosive Stone (10561) in the central cave of the third tomb level | The same place | Snake generals 22644 to 22647 |
| 294 Eliminate the Threat | 99 | "Enter through the secret door" at General Sonhyeon (2019) | Fifth tomb level, the place of the northern guardian | 22648 (north), 22649 (south), 22651 (east), 22650 (west) |
| 311 The Blood of the White Viper | 100 | WalYoung (23258) | Fifth tomb level, the place of ShinMoo, see [the end of the White Viper story](white-viper.md) | ShinMoo (22653), SoSo (22652), BeakYung (22654) |

## From the client data

- `gameworlddata.txt`: worlds 10, 16 to 18 and 25 to 27, 100 copies for 8 players each.
- The speeches: only the leader of a party that shares experience and items opens the way. Party members come along if they play the quest or have finished it. Nobody may lead a trade transport. A foe counts for everybody in the fight, also for the dead. The next foe comes when the one before has fallen. The players are warned 10 and 5 minutes before the end.
- The monsters, their words, the items and the rewards. The place of the northern guardian comes from `NpcPos`, that of the statue from the texts and the map.
- `regioncode.txt` calls region 25789 `RN_RM_ROCAPEX_TAHOMET`. `worldmap_instanceinfo.txt` has the same region for quest 141.

No packet is new. The refusals of a giver are pages of the dialogue (30D4), those after the use of an item are quest notices.

## Local choices

All of them are constants in `vault.rs`.

- 20 minutes for Shaitan and 60 for three or four foes. The texts have only the two warnings.
- 3 seconds between two foes. 60 seconds for the loot after the last one, 15 after a defeat.
- Party members come along from up to 750 units away, the range of shared experience. Whoever is dead, trades or wears a job outfit stays behind.
- The fight begins when everybody has loaded the map, at the latest after 30 seconds.
- Everybody returns to where they entered. The dead live again there, as in the [Test Arena](test-arena.md).
- The middle of the room of Shaitan. The data has no position in it.
- Quests 287 and 294 keep what is done after a failed fight. The next one begins with the first foe again, and foes that already count do not count twice. The tablets of 276 change only when all four generals have fallen, and the blood of 311 comes only when all three foes have.
- The head and the stone are not used up. They go away with the quest.
- One fight for a party at a time. A copy closes when nobody is left in it. Whoever loses the connection wakes up outside and has to wait for the next fight.

## The switch

Without `quest-fights` nobody can take these five quests, and 142, 277 and 312 stay locked behind them. The switch also closes the scenes of the [White Viper story](white-viper.md). A quest that was already taken stays in the book and can be given up.

## Test with the official client

1. Two players in a party that shares experience and items, both with quest 276. The leader uses the fake head somewhere else: the notice "in the current location" appears. Near the statue both are teleported.
2. Defeat the four generals. Each says its words. Let one player die: the tablets change for both.
3. Let the other player, who is not the leader, use the head. Try it without a party.
4. Leave in the middle by a scroll. The other one can go on.
5. Repeat it with 294 at General Sonhyeon and with 141 at Shiphr. Look at the places where the players and Shaitan stand.
