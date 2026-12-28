# Cures for abnormal states

Players end their own abnormal states with items of type 3/3/2. Attack pets have their own cure, see [companions](companions.md). There is no switch. Not yet checked with the official client.

## Items

| Type | Items | Record | Effect |
| --- | --- | --- | --- |
| 3/3/2/6 | Universal Pill, `ITEM_ETC_CURE_ALL_*`, `ITEM_ETC_LEVEL_CURE_ALL_*` | Six equal numbers: 36, 68, 108, 172 or 228 | Ends all of freezing, frostbite, burn, shock, poison and zombie whose strength is not above the number |
| 3/3/2/1 | Purification Pill, `ITEM_ETC_CURE_RANDOM_*`, `ITEM_ETC_LEVEL_CURE_RANDOM_*`, and the quest reward 10531 | State mask `017FAFC0`, level 3, 6, 9 or 12, then 100 | Ends one random state of the mask whose level is not above the number |
| 3/3/2/9 | Abnormal state potions, `ITEM_*_CURE_SUPER_*` | `63, points, 017FAFC0, level, 100, 1, 2000, 2000` | Both effects above |
| 3/3/2/7 | Cures for pets | Six equal numbers | Refused here |
| 3/3/2/8 | `ITEM_*_CURE_SUPERSET_*_BAG` | No numbers | Refused. The text says that it holds 1000 pills, but no record names them |

The mask holds sleep, bind, dull, fear, short sight, bleed, darkness, disease, confusion, decay, weaken, impotent, division, panic, combustion and the Bloody Trap (bit 24). No item ends stun or petrify.

## Read from the client

- The records above, from `Media.pk2`. Skills that cure use the same scale and mask: `curt` with 63 and a strength, `curl` with the mask, 100 and a level.
- The first number of the skill effects `fz`, `fb`, `es`, `bu` and `ps` runs from about 22 to 252 and rises by 2 with each skill level. The other states have levels from 1 to 19.
- Guide text `SRO_MSGTIP_124`: a Purification Pill removes one state at random, and a low pill does not remove a state of a high level. `SRO_MSGTIP_143`: it treats what a Universal Pill cannot.
- `SN_ITEM_ETC_CURE_SUPER_TT_DESC`: all but stun and petrify, one at random. The bag text says that such an item has the effects of a Universal Pill and of a Purification Pill.
- The item tooltip names the six numbers in order: freezing, frostbite, burn, shock, poison, zombie (00C7946E to 00C79819). In the state mask shock comes before burn.
- The tooltip of a Purification Pill (00C78F33) names the three series of states with the level.
- Reuse after a successful B04C (00DAB22D, table 00DAC5C8). Each family has its own timer: Purification Pill 20 s (link 14), Universal Pill 1 s (link 15), abnormal state potion the last two numbers of its record, 2 s for both races (link 33).
- The request is 704C without extra bytes. Only the pet cure adds an ID (00887EC4).
- The automatic cure (006EA7B0) looks at row 3 of the potion block and at link 33. It sends the item through the normal use function (00885220) while a state of the mask `017FAFFF` is on. It does not look at levels. So the server gets an ordinary 704C.

## Curing skills

The skills use the same rule and the same code as the items (`game/cures.rs`).

| Skills | Record | Who |
| --- | --- | --- |
| Force Cure, 41 ranks | `curt 63 36`, `curl 017FAFC0 100 1`, `rcur 2` | The target: self or another player |
| Cure Therapy, 12 ranks | the same three with higher numbers, area 200 | The party around the caster |
| Innocent and Build Up Soul, 13 ranks | the same | The target |
| Integrity and Apostle of Light, 8 ranks | the same, area 300 | The party |
| Cure Melody 12, Cure Music 6 | chance 80, `rcur 1` | The target, the party |
| Socket Stone of Liberation, 15 ranks | `curl 000041C0 20 13`, `nmf`, no `rcur` | The wearer |

Read: `curt` is a mask and a strength, `curl` a mask, a percentage and a level, `rcur` a number of states. An abnormal state potion lists the same numbers in the same order with a count of 1. The texts say "randomly cures 2 bad statuses", and for the bard one state out of power reduction, limit and curse, which are the three series of the `curl` mask.

- Every elemental state that `curt` is strong enough for ends. Out of the states that `curl` reaches, `rcur` random ones end, each with the chance. This is the rule of the potions, so it is inferred for the skills. Another reading of "cures 2" is two states of both kinds together.
- Without `rcur` every state of the mask has its chance. The text of the stone says that it cures stun, sleep, bondage and slowed condition with a certain probability.
- `nmf` occurs only in the Socket Stone of Liberation. The server takes it as "may be used while stunned or asleep", because the stone would have no use otherwise. This is inferred.
- A pure cure shows no buff icon. The status update 3057 tells everybody nearby what ended.
- A cast without anything to end costs its MP and starts its timer, like any other cast.

Fire Shield (`bgra 63 18 0`) used to end every state, stun included. Its text says that it decreases the power of abnormal states. The amount, 18 to 78, is on the scale of the strength. States that arrive while it runs are weaker by that number, so a weaker pill ends them, see [skills](../skill-parity.md#effects-of-skills-in-combat). It ends nothing that is already there. The resistance in its record (`real`) works too.

The text of Innocent also says that it removes a cursed Bloody Trap. That is bit 24 of its mask, and it works. One monster skill (25049) has the same three tags. Monsters do not cure.

## Strength and damage of burn

`bu` and `ps` (poison) have three numbers in the same order: strength, chance, damage each time. The text of burn says that life falls at fixed intervals, as it does for poison. The client has no label for the numbers, so the order is inferred from the ranges: in both, the first number is on the scale of the cures, the second is a percentage and the third rises with the grade. The server used to take the mean of the first and the third as the damage. Now it is the third.

| Skill | Mastery level | Record | Every 2 s before | Now |
| --- | --- | --- | --- | --- |
| Fire Bolt 8752 | 20 | 60, 20 %, 20 | 40 | 20 |
| Fire Bolt 8767 | 80 | 180, 20 %, 80 | 130 | 80 |
| Fire force 1376 | 19 | 61, 25 %, 15 | 38 | 15 |
| Fire force 3423 | 79 | 192, 25 %, 77 | 134 | 77 |

The interval of 2 seconds and the duration of 10 seconds are local values.

## Inferred

- The first number of an elemental skill effect is the strength that the points are compared with. Both use one scale. Equal strength is enough. The server stores up to 255.
- The random state is chosen among those that the pill is strong enough for.
- An item without an effect is refused and kept. A healthy player reads "The item cannot be used at the moment." (`187A`). While a state is left the code is `1803`, which shows no text, because the automatic cure repeats its request.
- A frozen or sleeping player may use a cure. The automatic cure asks for these states too.

## Server rules

- A use is refused, without loss and without a timer, when nothing would end, when the player is dead, while a return to town is being cast, or before the timer ends. With an open trade, a stall or a pending save it is refused with `181E`.
- The states end in the frame of the use. The status update 3057 then goes to the player and to everybody who sees them.

## Unknown

- The potion text also says that the power of the other states is reduced. No record says by how much, and the guide text says that a state above the level stays. Nothing is reduced.
- The text of quest reward 10531 says that it ends all states except stun and petrify. Its record is that of a Purification Pill of level 9, and the server follows the record.
- The text of disease says that medicine does not help. The mask of the items includes it, and the server follows the mask.
- What the original answers when nothing can be cured.

## Check with the official client

1. Use a Universal Pill and a Purification Pill while healthy. The numbers of both stacks stay and no timer starts.
2. Let a monster burn, poison or freeze the character. Use a small Universal Pill (55), then a stronger one. The icon goes when the pill is strong enough. A second player beside the character sees the effect end too.
3. Get two states of the other kind, for example bleed and dull. A Purification Pill (10368 to 10371) ends one of them and its icon shows a timer of 20 seconds.
4. Put an abnormal state potion (40652 to 40655) in the automatic potion window, third row, and switch it on. It is used by itself when a state begins.
5. Start a return scroll and use a pill. It is refused until the scroll is cancelled.
6. Cast Force Cure on yourself, then on a second player with burn or bleed. The states end for both clients and no icon stays. Cast an area cure in a party.
7. With two states on you, cast Fire Shield. The states stay and its icon appears.
8. Reconnect. The stacks have the numbers seen before.
