# News of the server

Switch: `announcements` under `[game.systems]`, on by default. It covers the four messages for everybody. The other three belong to their own systems.

The official 1.696 client has these messages, and no request asks for them. All layouts are read from the client. None was seen live.

## For everybody in the world

| ID | Layout | Text | When the server sends it | Address |
| --- | --- | --- | --- | --- |
| `366D` | u8 0, name, u16 region, u32 item | "[%s] obtained [%s] in [%s]." | Somebody or their pet picks up a rare piece of gear that a monster left | `00DFC880` |
| `366D` | u8 1, u8 box, name, u32 item | "[box] : [name] has obtained [item]" | Somebody opens a box of kind 1 or 3 (`7680`). Kind 4 has no item in this client | `00DFC880` |
| `3120` | u32 item, u16 amount | "[%s][%d]has been won from Magic POP." | A card wins the chosen item | `00DE2EE0` |
| `3611` | name, item code, u16 plus | "[%s] has succeeded in augmenting [%s]'s [+%d] level." | A reinforcement reaches +10 or more | `00DF5280` |
| `3124` | name, item code | "[%s] succeeded in [%s] legend upgrade." | An upgrade gives an item of rarity 8 | `00DF4EB0` |

A name and an item code are byte strings with a u16 length. The news comes after the change is stored, once. A client on a loading screen does not get it.

## For those who see it

| ID | Layout | Effect | When | Address |
| --- | --- | --- | --- | --- |
| `305C` | u32 character, u32 item | The effect of the medicine on somebody else | Somebody takes a cure. A potion shows its effect with `3057` already | `00D9DDB0` |
| `330F` | u32 trap or 0, u32 monster | `SYSTEM_MONSTER_CAPTURE` on the monster | An item of quest 131, 265 or 298 subdues a monster | `00DCCDD0` |

## For one player

`3426` (u32 pet, u32 points, `00DD6AE0`): "[%d]skill point(s) gained." The stored skill points in the window of a fellow pet become 0. The server sends it when the recall skill brings them to the master. See [fellow pets](fellow-pets.md).

## Local choices

- Rare gear is an item with rarity 2 (Seal), 6 (Roc) or 8 (Legend) in `itemdata.txt`. What a player lays down is no news, because two friends could repeat it all day.
- +10 is the lowest level that everybody hears of. The constant is `LOWEST_PLUS`.
- Everybody on the server hears the news. The client does not say who should.

## Messages without a use

- `30CF` (u32, u8, `00D9E240`): the client reads both values and does nothing with them. The texts about the Roc stand next to it, but no path leads there. The server does not send it.
- `3405` (u8 0 chat or 1 trade, u32 packed time, `00D96020`): the notice that a GM has blocked chat or trade until a time. Its two texts are only there in Korean. The server has no such block. Any other first byte stops the client.

## Try it with the official client

1. Win at the Magic POP with one character. A second one reads the news.
2. Reinforce an item from +9 to +10. Both read it. +8 to +9 stays quiet.
3. Take a cure in sight of the second character. It sees the effect.
4. Subdue the monster of quest 131. Everybody near sees the effect before it disappears.
5. Recall the skill points of a fellow pet with its window open. The number goes to 0 and the pet stays.

Tried on 30 December: `305C`. A player used a Universal Pill, and another player saw its green ring.
