# Trace mark and transformations

Skills of the European rogue and the items that belong to them. The code is in `silkroad-agent/src/game/trace.rs` and `silkroad-agent/src/game/disguise.rs`. No official client has shown any of it yet.

## Trace mark (`hntp`)

| Skill | Data |
| --- | --- |
| 7949 to 7952 | One player, for 15 minutes, up to 1000, 1300, 1600 or 2000 m |
| 7953 to 7956 | Two players, for 30 minutes, up to 2500, 3000, 3500 or 4000 m |

The distance, the number and the time come from `lnks 13` and `dura`. The skill itself reaches 15 m.

| Message | Layout | How sure |
| --- | --- | --- |
| `B0BE` | u32 skill, u32 token, u32 object, name | Read (`00DCECA0`) |
| `3028` | u16 region, three f32, u16 angle, u32 object | Read (`00DCC5E0`, `01056410`) |
| `B072` | u8 1, u32 token | Read, as for a buff |

Only the caster gets them. The marked player and everybody else hear nothing, except the cast itself.

| Rule | How sure |
| --- | --- |
| The place is sent once a second, and only if the player has moved | Local choice |
| The mark ends after its time, beyond its distance, at the death of either player, when either signs out, and when the caster cancels it | The time and distance are data, the rest is a local choice |
| It ends when the caster goes through a loading screen. The marked player may pass one: no place is sent meanwhile, and afterwards the distance decides | Local choice |
| A marked player who hides stays marked, but no place is sent as long as the caster cannot see them | Local choice. No text lets the skill find hidden players |
| Marking the same player again starts anew. One mark too many ends the oldest | Local choice |
| The name is the one that everybody sees, so a job alias stays an alias | Local choice |
| It ends when that name changes, so when the marked player puts a job outfit on or off. Otherwise the caster would learn who is behind an alias | Local choice |

## Transformations (`msch`)

| `msch` | Source | Look |
| --- | --- | --- |
| 1 | Death Essence, items 10364 (15 minutes) and 40764 (10 minutes) | The monster in the item |
| 2 | Duplicate, 8006 to 8009, 35913 and 35914 | The player it is used on, up to level 60 to 160 |
| 3 | Illusion, 9452 to 9459 and 36580 to 36582 | The client picks somebody, each viewer another one |
| 4 | The buff of the special resurrection | No change, see [skill-parity](../skill-parity.md) |
| 7 | A Morph Stone on a [battlefield](battlefield-of-infinity.md), 34606 to 34621 (15 minutes) | The monster of the stone |

### Messages

`3207` changes the look: u32 object, u32 model. If the model is a player character, then also u8, u8 count and u32 item for each piece (`00DB8710`, `00A110DF`). It has no time. The client ignores it while a player already looks different (`009D99C5`), and it goes back by itself when `B072` takes the buff away (`00A22884`). It is sent directly after `B0BD`. The spawn of a player carries the same block behind the avatar items, after a flag byte, for everybody who arrives later.

Kind 3 needs only the buff. The client picks the other person where it sets up the effect of a skill (`00A20930`). Both `B0BD` (`00DCDA90`) and the buff list of a spawn (read in `009DF1F0`, set up in `009DCB90`) go through there. So whoever arrives later sees an illusion as well, but another person than before. Read from the code, not seen.

The handler of `3207` does not ask whether the client is still loading. It reaches the functions of movement and posture (`009DF680`), and it is unclear whether these need the windows that a loading client lacks. So the server holds `3207` back from a viewer on a loading screen, as it does with movement, and sends the looks around them once they have loaded.

A Death Essence has the u32 ID of its monster where other items have their count (`0106291B`). The server keeps the ID in the column where equipment has its variance, so it survives trading, storing and signing out.

That the u8 before the clothes is the scale is inferred: it stands in the same place in the spawn.

### Making and using a Death Essence (`mcap`)

The skills 7995 to 7999, 8000 to 8005, 37094 and 37095 and the socket stones 36153 to 36164 take the essence from a dead monster. The data gives the highest level of the monster and the item.

| Rule | How sure |
| --- | --- |
| Only a general monster, up to the level of the skill | Read: texts and data |
| One essence for each corpse. Without a free place in the bag, or while a trade window or a stall holds it, the skill is refused (`3049`) and nothing is paid | Local choice |
| If the bag fills or a trade begins during the wind-up, the essence waits and comes as soon as there is room. Signing out loses it | Local choice |
| The skill has no range in the data, so use the existing attack range without a distance bonus. There is no approach to a corpse | Local choice |
| A player in the look of a monster uses no skill (`3030`), only the ordinary attack | Read for the error text. The second family of essences promises the skills of the monster, see below |
| Buffs that raise the damage and imbues rest during that time. What lowers it stays | The first is read (`UIIT_MSG_TRANS_MONSTER_CONFIRMATION`), the second is a local choice |
| An attack skill that is under way when its player uses an essence is dropped, a drawn bow with `B071`. An ordinary blow lands | Local choice |
| Not in a job outfit, a PvP cape or an arena, as for Duplicate (`187A`) | Local choice |
| A monster cannot call a horse (`18C3`) or mount a transport | Local choice, the other side of the next rule |
| Not while berserk, on a mount or under another `msch` buff. The buff of the special resurrection counts, or the essence would spare its price | Local choice. The code `18C3` is read |

### Duplicate and Illusion

| Rule | How sure |
| --- | --- |
| Duplicate: not when one of the two wears a job outfit or a PvP cape (`3039`), nor on a player above the level of the skill (`3035`) | Read: texts and data |
| The same in an arena | Local choice |
| Guild wars and the [fortress war](fortress-war.md) do not matter for any look | Local choice. No text names them |
| Neither of them while berserk (`3031`) | Read |
| Duplicate does not work on somebody who looks like a monster or is under Illusion | Read for monsters, local choice for Illusion: the true look would come out |
| Copying a copy gives the look that is shown and not the one behind it | Local choice |
| Using a skill ends both. An ordinary attack does not | The first is read (text and `skc`), the second a local choice |
| Duplicate has no range in the data, so use the existing attack range without a distance bonus | Local choice |

Name, guild, level and health of the player stay as they are. A copy shows only the model, the scale and the clothes that everybody near has in the spawn anyway.

### The end

| Event | Kinds 1 and 2 | Kind 3 |
| --- | --- | --- |
| Time over, cancelled, death | Ends | Ends |
| Loading screen | Ends (read: texts) | Stays (local choice) |
| Signing out | Ends | Ends |
| Job outfit, PvP cape (at the end of its countdown) or arena | Ends (local choice: the cape is not refused) | Stays (local choice: no text forbids an illusion there) |

No look lets the berserk gauge start.

### Morph Stones (kind 7)

| Message | Layout | How sure |
| --- | --- | --- |
| `759D` client | nothing. The client asks "Transform into [name]?" when `B045` has menu bit `36` (hexadecimal). The name is that of the selected NPC | Read |
| `320D` server | u32 object, u32 model, for a player character also u8 and the clothes as in `3207`; then u8 count, u32 skills | Read (`00DF88A0`). It changes the look, closes the skill windows and fills the bar from the second skill on |
| `320E` server | nothing. The ordinary skill bar comes back | Read (`00DF87C0`) |

The player gets `320D`, everybody else `3207`, and both follow `B0BD`. There is no reply to `759D`, so a refusal is silent.

| Rule | How sure |
| --- | --- |
| The stone `NPC_MUHAN_CHANGE_SOLO_75_A` gives the buff `SKILL_MUHAN_A_75_BUFF01` and the attacks `SKILL_MUHAN_SOLO_A_75_ATTACK01` and `02`. For a party the letters are C and D | Inferred from the names. The texts of the party stones use C and D as well |
| The first skill of `320D` is the ordinary blow, 1 | Local choice. The client reads it and does not use it |
| Nobody learns the two attacks. The server allows them while the buff runs, with their own cooldown of 5 seconds | Data |
| Every other skill is refused with `3030`, as in the form of a Death Essence. The ordinary attack stays | Local choice |
| Not while berserk or in another look | Local choice, as for the essence |
| It ends with its time, with a death, with a loading screen and outside the battlefield. Then `320E` follows, once the client is in the world | Local choice |

## Not built

- The skills of a monster that the second family of essences promises. `320D` could show them, and the data has the skills of each monster. Whether a player may use all of them with the damage of the monster is a decision about balance.
- Kinds 5 and 6 belong to bosses.
- The message for a berserk attempt in another look. The code is known, but not the reply that carries it. The server just does nothing.
