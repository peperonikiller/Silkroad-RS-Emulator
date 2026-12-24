# Fortress war

Everything here was read from the official 1.696 client. `u8`, `u16`, `u32` and `u64` are little endian. `ansi` is a u16 byte count and that many bytes. `utf16` is a u16 count of characters and two bytes for each. Order and size of every field below are certain unless the row says something else. The meaning of a field comes from the text or window that uses it.

## Messages

| ID | Direction | Meaning | Handler or writer |
| --- | --- | --- | --- |
| `705D` | Client | Return to the own fortress. u32 fortress | `00D3F980`, sent at `0087B20C` |
| `B05D` | Server | 2, u16 code. Any other first byte ends in an assertion, so a success has no reply. The teleport is the answer | `00DEB1C0` |
| `705E` | Client | Management, see below | `00D3F1E0` |
| `B05E` | Server | u8 kind, u8 result, then a body by kind. Result 2 has a u16 code | `00DA3E40` |
| `385F`, `385E` | Server | Announcements, see below. Both IDs have the same handler | `00DE6FF0` |

### 705E and B05E

A request starts with u32 object ID of the NPC and u8 kind. Every kind except 6 then has u32 fortress. The kinds `0A`, `16` and `17` start differently and are written out. The reply column is the body after result 1.

| Kind | Request after the fortress | Reply | Meaning |
| --- | --- | --- | --- |
| 0 | | u32 fortress, u16 tax rate, u64 tax income | Tax window |
| 1 | u16 new rate | u16 rate | Change the rate |
| 2 | u64 amount | u64 levied | Take tax income |
| 3 | | u8 mask of employed NPCs | Employment list |
| 4 | u8 NPC: 1 battle aide, 2 smith, 4 trainer | u8 mask | Employ |
| 5 | | Two times of five u8 each: month, day, weekday (Sunday 0), hour, minute. First the previous war, then the next one. Then u8: 1 if a guild applied | Schedule |
| 6 | No fortress at all | Four times of four u8: month, day, hour, minute. War start, war end, application start, application end. Then u8 applied. If not 0: u32 fortress, u8 side | Window of the official |
| 7 | u8 side: 0 siege, 1 defence | u32 fortress, u8 side | Apply |
| 8 | | u32 fortress, u8 side | Cancel the application |
| 9 | Never sent | Empty | |
| `0A` | u8 kind, u32 fortress, u32 structure. No NPC in front | u32 fortress, u32 structure | Build a structure |
| `0B` | u32 structure, u8 upgrade | u32 fortress, u32 structure, u8 upgrade | Upgrade |
| `0C` | u32 structure | u32 fortress, u32 structure, u32 HP | Repair |
| `0D`, `11` | | u32 fortress, u8 working. If not 0: u32 item, u16 count, u8 finished, u64 time | Production of smith and trainer |
| `0E`, `12` | u32 item, u16 count | u32 fortress, u32 item, u16 count, u64 time | Start production |
| `0F`, `13` | u32 item | u32 fortress, u32 item | Cancel production |
| `10`, `14` | u32 item, u16 count | u32 fortress, u32 item, u16 count | Collect |
| `15` | u16 | u32 fortress, u32 structure, u16 state | Open or close a gate |
| `16` | u32 object, u8 kind, u32 fortress | Empty | Dismiss a guard |
| `17` | u32 object, u8 kind, u32 fortress | u32 structure | Remove a structure |
| `18` | | u32 fortress, u8 count, count times u32 structure and u32 seconds | Structure times |
| `19` | | u32 fortress, utf16 introduction | Read the introduction |
| `1A` | utf16 introduction | Empty | Save it |
| `1B` | | u8 count, count times u64, ansi, u32, u8 | Shown by `00EB22A0`. The meaning of the fields is open |
| `1C` | u32 buff | Empty | Blessing |
| `1D` | | u8, u8, if the second is 1 another u8, then u8 | Cave of Discipline. Meaning open |
| `1E`, `1F`, `20` | | Empty for `1E`. No success case for the others | Create, enter and leave the cave |

The fortress in kinds 0 to 5 and 7 upward is the one that the player stands in (`009F4CC0`). The client finds it through the world number in the character data. Without it nothing is sent. Kind 6 works in the towns, because the client takes the fortress from the code of the official.

### 385F

u8 kind first.

| Kind | Body | Meaning |
| --- | --- | --- |
| 0 | u8 count. Each: u32 fortress, ansi guild, u32 guild ID, ansi guild master, utf16 introduction, u32 guild crest revision, u32 alliance ID, u32 alliance crest revision, u8 and if 1 u32 seconds until entry, u8 and if 1 u32 seconds until the heart may be attacked. After the list u8 state (1 war, 2 application period, 4 tax period) and u32 fortress that the own guild applied for | List at login |
| 1 | | War in 30 minutes |
| 2 | | War begins |
| 3, 4, 5, 9 | | War ends in 30, 20, 10 or 1 minutes |
| 6 | | War ends |
| 7 | u32 fortress, u16 rate | New tax rate |
| 8 | u32 fortress, ansi guild, ansi master, utf16 introduction, u32 guild ID, u32 guild crest, u32 alliance ID, u32 alliance crest | New owner. The client asserts if the fortress was not in the list of kind 0 |
| `0A` | u32 fortress | Seals broken. Starts a countdown of 180 seconds |
| `0B` | u32 fortress, u32 object, u32 structure, u16 state. For a camp (type 5) also ansi guild | Structure state. Bit 1 of the state means destroyed |
| `0C` | u32 fortress, u8 side | The own guild applied |
| `0D` | u32 fortress, u8 side | The own guild cancelled |
| `0E` | u8 own. If 0: ansi name, u8 rank. Otherwise u8 rank | Battle rank |
| `0F` | u32 fortress, u8 count. Each: u32 structure, u32 reference, u32 HP, u16 state, u8 and if not 0 ansi name | All structures |
| `10` | u32 fortress, u8 count, count times u32 guild | Guilds in the war |
| `11` | u32, u32 kills, u32 count to the next rank | Kill counter |
| `12` | u32 fortress, u8 mask | Employed NPCs changed |
| `13` | | Reward went to the master |
| `14` | u8 | 0 shows a text |
| `15`, `16` | | Cave created or closed |
| `1A` | u32 fortress, utf16 introduction | Introduction changed |
| `31`, `32` | | Tax period begins or ends |
| `33`, `34` | | Application period begins or ends |

Fields whose meaning is only inferred: the two countdowns in kind 0 (from `00900750` and `00901200` with `UIIT_MSG_FORT_ETC_ENTER_COUNTDOWN` and `UIIT_MSG_FORT_ATTACK_FORT_STONE_COUNTDOWN`) and the unit of times in the production replies.

### Menu entries

An entry in the NPC menu is a bit in `B045`. Read at `00D20DE0` and `00D2F7E0`.

| Bit | NPC |
| --- | --- |
| `32` | Battle aide |
| `33` | Manager: tax, employment, blessing, cave, introduction, schedule |
| `34` | Official: application window |
| `35` | Gate pulley |
| `36` | Smith |
| `37` | Trainer |
| `42` | Leave the cave |

### Tax in B045

`00DC6520` reads a standard NPC in this order: u64 menu, u16 only with bit `1D`, u8, two u16 only with bit `1F`, u8 count of a list that is empty here, and for an NPC with a fortress in its reference data (column 56) u16 tax rate. The server sent the list count and only one byte of the tax. That is corrected with this work. `00D1E3F0` adds `price * rate / 100` to a purchase and takes it from a sale, in single precision and rounded down. Members of the owning guild and its allies pay no positive rate. A negative rate counts for them too.

### Codes

`B05E` (category `1C`): `2806` no fortress, `2807` only the guild master, `2808` not possible in this period, `2809` already employed, `280B` no guild, `280C` guild level, `280D` too few members, `280E` guild points, `280F` gold, `2810` already applied, `2811` already owns a fortress, `2812` alliance, `2813` no application, `2814` not the application period, `2815` rate not allowed, `2817` and `2818` not during the war, `2819` to `281D` smith, `281E` to `2826`, `2831` and `2832` structures, `2827`, `2828` and `283C` may not operate, `282C` to `282F` not allowed, `2830` repair money, `2833` and `2834` level, `2835` and `2836` upgrade money, `2837` upgrade too early, `2838` same rate, `2839` wrong state, `283F` introduction too long, `2840` to `284C` blessing and cave.

`B05D` (category `1D`): `7C06` job uniform, `7C07` no occupied fortress, `7C08` not yet, `7C09` not allowed.

Gates (`B05A`): `1C1A` job uniform, `1C1C` only owners and applicants during the war, `1C1D` not a member of the owning guild, `1C1E` five minutes after a temporary occupation.

## Client data

Active fortresses in `siegefortress.txt`:

| ID | Fortress | World | Interior in `refregion.txt` | Town gate | People | Guilds | Fee |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Jangan | 2 | `FORT_JA_AREA` | `GATE_CH` | 300 | 30 | 5,000,000 |
| 3 | Hotan | 4 | `FORT_HT_AREA` | `GATE_KT` | 300 | 30 | 5,000,000 |
| 4 | Constantinople | 5 | `FORT_CT_AREA` | `GATE_EU` | 300 | 30 | 5,000,000 |
| 6 | Bandit | 7 | `FORT_BJ_AREA` | `GATE_CH` | 200 | 15 | 2,500,000 |

The columns for people, guilds and fee have no names in the file. Their meaning is inferred. World numbers come from `gameworlddata.txt`. Taxed NPCs name their fortress in column 56 of the character data, taxed gates in `teleportbuilding.txt`. The slider of the tax window goes from -20 to 20 percent (`00CE9430`). `siegefortressbattlerank.txt` has six ranks at 45, 75, 135, 210, 300 and 450 points with the skills 20510 to 20515. `siegefortressitemforge.txt` has the production costs. `siegefortressguard.txt` has the guards of each fortress. Positions exist for officials, managers, battle aides, smiths and gate pulleys. The files have none for the heart, the gates, towers, barricades and guards.
