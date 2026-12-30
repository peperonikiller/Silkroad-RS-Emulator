# Qin-Shi Tomb statues

Each fixed site has one stationary statue. Fifteen minutes after a statue breaks, that site independently rolls a new variant from the six on its floor. Leaving the room has no effect on the timer. Sites and timers live in the agent and reset when it restarts.

| Floor | Sites | Monster IDs |
| --- | ---: | --- |
| B1 | 10 | 14840–14845 |
| B2 | 26 | 14840–14845 |
| B3 | 32 | 14862–14867 |
| B4 | 24 | 14862–14867 |
| B5 and B6 | 0 | — |

The names in ID order are Goon, Tae, Le, Jin, Son and Kam. The client lists six alternatives in npcpos for each site. At two B4 sites one row is slightly offset. Rusty groups rows within one metre in three dimensions on the same floor and uses the most frequent coordinates, with height taken from dungeon navigation.

## Breaking a statue

The player who lands the killing blow triggers a single outcome per statue. Area damage can trigger several at once. Each variant uses its own character and skill data.

* **Blessing** — The second skill gives five minutes of improved hit and parry rates, STR and INT, defense, maximum HP and MP, resistance and physical damage, or healing and magical damage, respectively. Death, a teleport or a map change removes the blessing.
* **Abnormal status** — Apply the first skill’s supported abnormal effects with normal status resistance. The statue does not deal the skill’s direct weapon damage.
* **Ambush** — Three normal monsters of the type in the third skill appear at the site and attack the killer. Surviving guards expire after five minutes.

The fifteen-minute interval follows the server owner's rule. Uniform variant and outcome rolls, group size, guard lifetime and the choice of normal rank are RustyRoad settings. No official server odds are established by the client tables.

## Verification

Run the agent's statue tests and run the ignored `packed_qin_statues` test separately with `SILKROAD_MEDIA_PK2` and `SILKROAD_DATA_PK2` set. Check in the official client with two characters in Military Camp 2. One can do most of the damage and the other can land the last hit. Check the recipient, area attacks, map changes, a return to the room before 15 minutes and a fresh statue at the same point after 15 minutes. Web hunts should ignore the statues unless the target list includes their IDs.

Tried on 30 December with one character on the first level: the statue has a name, takes damage and breaks, an item falls, and the blessing appears with its text and 300 seconds.
