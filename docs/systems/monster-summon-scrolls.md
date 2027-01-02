# Monster Summon Scrolls

Items 3936, 10124, 10148, 32898 and 43789 (type 3.3.15.2) call strong monsters. The bosses of the winter event drop 43789. The code is in `silkroad-agent/src/game/summon_scroll.rs`.

| Rule | How sure |
| --- | --- |
| One monster for each member of the party, one for a player without a party | Text of 10124 and 10148 |
| The monsters leave after five minutes | Text |
| Not in towns | Text |
| Level 30 for 10148 and level 10 for 3936 | Item data. The Korean text of 10124 also says level 10, its data has no limit. The server follows the data |
| A giant of an ordinary monster of the open world. It has the highest level that is not above the level of the player | Local choice. The client data does not name the monsters, the text only says "strong" |
| They pay experience and loot like any other giant | Local choice |
| They appear 4 to 9 metres from the player on open ground | Local choice |
| All members count, also far away ones | Follows the words of the text |
| Refused in towns, in the Temple, the Secret Tomb and in every copy of a map with `187A`, and inside a fortress at war with `18EE` | The towns are in the text. The rest and the codes are local choices, as for the [flowers](flowers.md) |

A refused scroll stays in the bag.

3935 and 3937 ("5 people" and "2 people") have the type of a quest item in the client data and stay closed.
