# Experience scrolls and resurrection scrolls

No switch. The migration `20261230120000_character_boosters.sql` is needed, and a restart of the agent. Nothing on this page has been tested with the official client.

## Items

| Type | Count | What the item data says |
| --- | ---: | --- |
| 3-3-13-21, for example 33967 | 66 | Seconds, kind (1 experience, 2 skill experience, 3 both), percent |
| 3-3-3-10, for example 24641 | 26 | Seconds, `peru`, `psru` or `seru`, percent, 1 = show an icon |
| 3-3-13-14, for example 24196 | 8 | The names of two items of the type above, one for each kind |
| 3-3-13-6, for example 3782 | 23 | HP 100 percent, and how much lost experience comes back |

The other 38 packages (premium, beginner and expert services) and the four berserk scrolls stay refused. They belong to the Item Mall or have an effect that is not built.

## Packets

| Message | From | Layout | Source |
| --- | --- | --- | --- |
| `704C`, `B04C` | both | As for every item. For a resurrection scroll the client sets the high bit of the slot (`00888276`) and writes nothing after the item word, so for bag slot 17 the bytes are `91 31 0C 0D 06`. The low four bits of the second byte are flags | read |
| `3206` | server | u8 0F, u32 item, u32 seconds left. 0 removes the icon | read, `00DCCF90` |
| `325F` | server | u32, u32 item, u32 four letters, u32 value, u32 seconds left | read, `00E04B30` |
| `3261` | server | u32, u32 item, u32 four letters | read, `00E04C40` |

The client reads the first number of `325F` and `3261` and does not use it, so its meaning is unknown. The server sends 0. The window behind the icon multiplies the seconds by 1000 (`00B836B0`). For `3206` its text is "Increase", the percent, the kind and the remaining time (`00B882B0`).

## Rules

- **Effect.** The percentage is added to the experience or skill experience of a kill, for each member of a party with their own scroll. Rewards of quests and commands stay as they are. That only kills count is an **assumption**.
- **Duration.** From the item data. It also runs while the player is offline, like the speed scroll. That is a local choice.
- **Stacking.** One scroll of each kind at a time. A second one is refused with `1894` "The selected item cannot be used together or the skill is already in use." and stays in the bag. The client itself refuses the same `peru` scroll twice (`00887C4C`). The item data has a field "1 if used together with 3-3-3-21", and no item sets it. That this field means the boosters is **inferred**.
- **Level.** The lowest level (`186C`) and, for items such as 41359 "1~49Lv", the highest level (`183E`).
- **Storage.** Bag and effect change in one transaction. After a loading screen or a new login the icon comes back with the time that is left.
- **Resurrection scroll.** Only for the dead (`1887`), not in an arena. While the player is dead the client refuses every other item itself with `1889` (`00C91FBF` to `00C92111`) and sends this one. While the player lives it shows `1887` itself and sends nothing (`00886533`). The agent lets this one item use of a dead player through its input filter. The player rises on the spot with full HP. That MP stays as it is, is an **assumption**. The scrolls of 0, 60 and 100 percent return that part of the [experience that the death took](death.md).

## Check with the official client

1. Use item 24641 at level 1 or higher. An icon with 30 minutes appears. Kill a monster and compare the skill experience with one before.
2. Use a second one. The client says that it cannot be used together, and the number of scrolls stays.
3. Log out and in again, then use a gate. The icon stays and its time goes on.
4. Use 33967. Its icon appears next to the first one and shows 100 percent.
5. Use 3782 while alive. The client says that only the dead can use it. Die, use it, and rise at the same place.

## Event and quest scrolls with a buff

These use the normal `704C` and run as a timed buff with the values of their linked skill. Code: `mall_buff` in `game/inventory.rs`.

| Item | Effect | Minutes |
| --- | --- | --- |
| `5915`, `6099` | hit rate 20, 30 | 120, 60 |
| `6098` | parry rate 30 | 60 |
| `6101`, `24169` | hit and parry rate 30 | 60 |
| `41445`, `41446` | hit rate 100, parry rate 100 | 60 |
| `5942` | 20 percent HP and MP | 180 |
| `6102`, `6103` | 500 HP, 500 MP | 30 |
| `24330`, `24331` | 5 STR, 5 INT | 60 |
| `24621`, `24622` | 3 STR, 3 INT | 30 |
| `24619`, `24620` | 1 percent damage, 1 percent absorption | 30 |

- A scroll is refused with `187A` and kept while another one raises the same value. Which one should win is not known, so this is a local choice.
- Blessings of a Cleric or Bard for STR and INT add to a scroll.
- The repair hammer of quest 265 (`10526`) repairs everything like the hammers of the mall. Its parameter is the same.
