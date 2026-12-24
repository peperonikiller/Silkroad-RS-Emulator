# Fortress war

Switch: `fortress-war` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply, the fortress gates do not appear and nobody pays taxes.

Built: the list of fortresses and owners, the gates, returning to the own fortress, and the taxes with the manager inside. The war is not built, so a fortress gets its owner from the configuration. It needs the migration `20261229000026_fortress.sql`. It has not been tested with the official client or against a database yet.

## What works

| Request | State |
| --- | --- |
| `705D`, `B05D` | Built |
| `385F` kinds 0, 7 and `1A` | Built. The list is sent once after login |
| `705E` kinds 0, 1 and 2 | Built: tax window, tax rate, levy |
| `705E` kinds `19` and `1A` | Built: introduction |
| `705E` kind 3 | Always answers that nobody is employed |
| `705E` kinds 4, 5, `1B`, `1C`, `1D`, `1E` | Refused with a text, because the manager's menu offers them: employment, schedule, blessing, cave |
| `705E` kinds 6 to `18`, `1F`, `20` | Unhandled. Their menu entries are not set, so the client cannot send them |
| Every other push | Not sent |

## Rules

- `[game.fortress.owners]` names the first owner of `jangan`, `hotan`, `constantinople` and `bandit` by guild. It counts only for a fortress without an owner, once at the start. A guild owns one fortress at most.
- A disbanded guild loses its fortress. The tax income stays for the next owner. The rate and the introduction do not.
- The gates in the field lead inside only for the owning guild and its allies without a job outfit. The gates inside lead out for everybody.
- A reverse scroll never leads into a fortress, also not to a party member inside, and no point can be saved there. The scroll does not know guilds, and what the client expects for members is not known. A guild recall starts only in a town, so it cannot lead inside either.
- `705D` brings a member of the owning guild to the first gate inside. It is refused while dead, with a job outfit, with a loaded transport, with a locked bag, while stunned or otherwise unable to act, during a battle or survival arena match, and in the cooldown. A player with an open stall cannot send it.
- A purchase at a taxed shop costs the tax on top, and a sale pays the tax less. The owning guild and its allies pay nothing. The tax is stored in the transaction of the trade.
- The tax is rounded down for one package or one sold piece and then multiplied by the count. The windows of the client do the same for a purchase (`00D65320`, `00D68150`) and a sale (`00CA5490`).
- Buying back an item costs its full price without the tax that was taken at the sale. Otherwise selling and buying back would create tax income out of nothing.
- Only the guild master can use the tax window and the introduction, and only at the manager inside the fortress. Each change checks the owner and the rank again in its transaction.
- The levy moves the gold from the fortress to the master in one transaction. The bag stays locked until the result is known. After a lost answer the player has to log in again.
- Guild and alliance changes in other systems are noticed within ten seconds.
- A new rate reaches an open shop. `385F` kind 7 stores the rate for the open shop of that fortress (`00DE828B`) and draws its page again (`00D307A0`). An open window for the amount or the confirmation was not seen to change. It can show the old price until it is opened again, and the server takes the new one.

## Open owner decision

When a guild disbands, its unlevied tax income stays in the fortress and the next owner can take it. Recommendation: clear the income when a new guild claims the fortress. The behavior stays as it is until the owner decides.

## Local choices

- The rate goes from 0 to 20 percent. The slider of the client also allows negative rates. Those would pay customers with gold that nobody gave, so they are refused with `2815`.
- The introduction has at most 100 characters. The limit of the client is not known.
- Returning has a cooldown of five minutes.
- The tax period is always open.
- Only the smith, armor, potion and accessory shops of Jangan, Hotan and Constantinople collect taxes. Dealers of trade goods, ferries, gates and repairs are not taxed. The client is told a rate of 0 there. The Bandit fortress therefore has no income yet.
- Crest revisions are 0, as in the guild messages.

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

`00DC6520` reads a standard NPC in this order: u64 menu, u16 only with bit `1D`, u8, two u16 only with bit `1F`, a list only for the survival arena manager (`00DC707F`), u8 only for the 16 specialty traders `NPC_*_COMMERCE1` and `2` (`00D98E70`), and for an NPC with a fortress in its reference data (column 56) u16 tax rate. Gate pulleys and dungeon stones (type 1.2.2.1 to 1.2.2.3) are the same class and are read the same way (`00D35640`). Their columns 56 are empty. For all other NPCs the client leaves the tax unread. A teleporter or gate has no byte before its menu. Five of them have one more block there: `STORE_TOMB_GATE_IN`, the two desert gates, `INS_TEMPLE_SETH_TELEPORT` and `STORE_RC_TAHOMET_GATE`. The server never spawns these five. `00D1E3F0` adds `price * rate / 100` to a purchase and takes it from a sale, in single precision and rounded down. Members of the owning guild and its allies pay no positive rate. A negative rate counts for them too.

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

## What the war needs

The next step is the war itself. Registration was left out, because a fee for a war that never starts would be wrong. The menu of the official therefore stays without an entry. No war times or rewards were added to the configuration either, because nothing would read them yet.

1. Positions of the heart, the inner and outer gates, towers, barricades, camps and guards for each fortress. The client files do not have them. They must come from a recording of the official server or from the owner.
2. The spawn data of structures. The reader of their class was not read. A wrong length there breaks every later spawn in the same message.
3. A structure with HP, its states in `385F` kinds `0B` and `0F`, damage only from the enemy sides, and the gates as obstacles for movement on the server.
4. Rules from the owner: how long the heart must be held, when the gates close, where the dead return, and how many people may enter.
5. Then registration with kinds 6, 7 and 8 and one transaction for the fee, a check every tick that asks the general schedule whether the war is open (Sunday 20:00 to 22:00), the sides in `Contests` with `ContestKind::Fortress`, and the new owner in one transaction followed by `385F` kind 8.

`Contests` is ready for the sides. `local_fortress` can store a new owner without a change. `Fortresses` reads it within ten seconds, but clients learn it only through kind 8 or the next login.

## Test with the official client

Before anything else, click an ordinary teleporter in a town. `B045` for teleporters and gates had a 0 byte too many in front of the menu, already on `main`. The client reads that byte only for characters (`00DC6520`). The menu must show its normal entries. The Rust client reads `B045` through the shared crate and needs the same server revision.

1. Apply the migration. Put the name of a guild under `[game.fortress.owners]` as `jangan` and start the agent.
2. Log in as a member. The fortress window should name the guild and its master, and the other three should have no owner.
3. Use the command to return to the fortress. After the loading screen, use it again. The client should show that it is too early.
4. Leave through a gate inside and enter again in the field. A player of another guild must be refused with a text.
5. As the master, talk to the manager and set the rate to 10 percent. Everybody online should see the news.
6. As a stranger, buy a potion in Jangan. Compare the gold with the price in the window. Buy ten at once and compare again. Sell something and buy it back.
7. As a member, buy the same potion. It must cost the plain price.
8. As the master, open the tax window, take a part of the income and log in again. Gold and income must fit.
9. Try employment, schedule, blessing and cave. Each must show a text and close normally.
10. Click a gate pulley in a fortress. A window without a function must open and close normally.
11. Talk to other NPCs. Their menus must look as before. For the specialty traders `B045` is one byte longer now.
