# Trace mark and transformations

A skill of the European rogue. The code is in `silkroad-agent/src/game/trace.rs`. No official client has shown any of it yet.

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
