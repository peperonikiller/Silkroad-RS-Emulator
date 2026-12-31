# Fortress war

Switch: `fortress-war` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply, the fortress gates do not appear, nobody pays taxes and there is no war.

Built: the list of fortresses and owners, the gates, returning to the own fortress, the taxes with the manager inside, and the war for the Bandit fortress: applications, the clock, structures, conquest and the new owner, with kills and battle ranks, camps, barricades and repair kits, and what the owner prepares between two wars: the battle aide, upgrades and repairs of structures, guards, the smith and the blessing. Upgraded towers attack, and flags, summoning tablets and the vibration bomb work in the war. Also the Cave of Discipline. It needs the migrations `20261229000026_fortress.sql`, `20261229000028_owner_rules.sql`, `20261231030000_fortress_war.sql`, `20261231224500_fortress_cave.sql`, `20261231230500_fortress_defences.sql` and `20261231238000_fortress_production.sql`. It has not been tested with the official client yet.

## What works

| Request | State |
| --- | --- |
| `705D`, `B05D` | Built |
| `385F` kinds 0 to 9, `0A` to `12`, `15`, `16`, `1A`, `33`, `34` | Built. The list is sent once after login |
| `705E` kinds 0, 1 and 2 | Built: tax window, tax rate, levy |
| `705E` kinds `19` and `1A` | Built: introduction |
| `705E` kinds 3 and 4, `385F` kind `12` | Built for the battle aide and the smith. The trainer is refused with `2839`, see [Not built](#not-built) |
| `705E` kinds `0D` to `10` | Built: goods of the smith |
| `705E` kind `1C` | Built: blessing |
| `705E` kinds `0B`, `0C` and `18` | Built: upgrade, repair and waiting times at the battle aide |
| `705E` kinds `16` and `17` | Always refused, in a war with `2818` |
| `705E` kind 5 | Built: schedule |
| `705E` kinds 6, 7 and 8 | Built: window of the official, apply, cancel |
| `705E` kind `15` | Built: gate pulley |
| `705E` kind `1B` | Built: history of spent guild points |
| `705E` kinds `1D`, `1E`, `1F`, `20` | Built: [Cave of Discipline](#cave-of-discipline) |
| `704C` with a camp, a barricade, a repair kit, a guard scroll, a flag, a tablet or a vibration bomb | Built, see below |
| `704C` with a scroll for a siege vehicle, `70CB`, `70C6` and `70C5` for the vehicle | Built, see [Siege vehicles](#siege-vehicles) |
| `705E` kinds `0A`, `11` to `14` | Unhandled. Their menu entries are not set, so the client cannot send them |
| Every other push | Not sent |

Not built: summoning scrolls, climbing towers, the trainer, and any reward besides the fortress and its taxes. What is known about them is under [Not built](#not-built).

## The war

`[game.fortress]` in the configuration has `schedule` (Sunday 20:00 to 22:00 without it), `fortresses` (only `bandit` without it) and `application-ends-minutes` (30). The other three fortresses are off by default. A test goes through a war for each of them, and another one checks their gates, pulleys, arrival points and people on the shipped map. Nobody played there.

### Applying

- The official of a fortress that takes part has menu entry `34` (bit `16`). The window shows the next war and the application period. That period begins when the last war is over and ends 30 minutes before the next one.
- Only a guild master applies. The guild needs level 3 and 7 members, must not own a fortress, must not be in a guild war and can apply for one fortress only. At most 15 guilds apply for the Bandit fortress and 30 for each other one.
- Allies of the owner may only defend, everybody else may only attack. An attack costs 2,500,000 gold at the Bandit fortress and 5,000,000 at the others. Defending is free. The texts of the client name a fee for the attack only.
- Fee and application are stored in one transaction. The bag stays locked until the result is known. After a lost answer the player has to log in again and sees what was stored.
- A guild can cancel until its war begins, also after the end of the application period. The fee is not returned then, as the texts of the client say.
- If no war will come for the fortress, because it left the list or the schedule has no more dates, the server cancels by itself and gives the fee back. The gold goes to the guild master as soon as they are online, and the guild sees `0D`.
- An application that reaches the database after the war began is refused with `2814` and costs nothing.
- The other members of the guild who are online see `0C` or `0D`.

### In the war

- The war begins when the database has stored it. Without a database there is no war, and the applications stay.
- The sides are entries in `Contests`. The holder and its allies defend. All other guilds in the war attack. Allied attackers are on one side, all others fight each other too. A guild has a part in the war if it owned the fortress at the beginning, applied to attack, or applied to defend and is still allied with the owner or the holder. Changes of guilds and alliances count within ten seconds.
- Players on one side cannot hurt each other inside, whatever capes they wear and whatever other war their guilds have.
- Opponents can fight inside the fortress without free PvP. They lose no items and no experience, and nobody scores for a guild war that started in the meantime. A job outfit takes a player out of the war.
- At the beginning everybody inside goes to their return point, except the guild that owns the fortress. The others come back through the gates in the field. Whoever was still loading then goes to the first gate in the field, except the owner. So does everybody who logs in inside during the war, on both sides. Otherwise they would come past the gate and its count.
- Through a gate come only guilds in the war (`1C1C`), without a job outfit (`1C1A`), and no more than 200 people at the Bandit fortress, 300 elsewhere. A guild that is not allowed in and is inside anyway, for example after leaving the guild, is sent away after five seconds. Game masters may stay.
- Nobody enters with a transport or with goods in one (`1C10`), and none can be called inside (`1879`), in peace too. If somebody is sent away with a transport anyway, it follows with its goods.
- `705D` is refused during the war with `7C09`. It would be a way around the gates.
- Somebody who dies inside waits 15 seconds, which the client counts itself (`009F8850`). Whoever pressed a button by then gets up at the end of that time, and one press is enough. After three minutes everybody gets up. Both buttons lead to the same place. The guild that holds the fortress gets up at the Gate of Resurrection inside, its allies at the first gate inside. Attackers get up near their own camp, else near one of their alliance, else at the first gate in the field (help row 49, `UIIT_MSG_FORT_REVIVE_TEXT_*` and `UIIT_MSG_FORT_REVIVE_PENALTY_TEXT_*`). Skills and paid scrolls revive at the same place as always and without the wait.
- Structures lose HP only through basic attacks of the attackers (help row 83). Skills are refused, and splash, pets and reflected damage do nothing. Nobody gets experience, items or quest credit for them.
- A kill of an opponent inside is one point (help row 49). Both players see their count of kills and deaths in this war (`11`). The client draws nothing below 45 kills. At 45, 75, 135, 210, 300 and 450 kills a player gets the next battle rank. Everybody inside sees it (`0E`), and the player gets the buff of that rank (skills 20510 to 20515) once, as soon as they are alive. The counts stay after a new login and are forgotten at the next war and after a restart.
- The master, a deputy or the battle administrator of an attacking guild puts up a camp with the command post manual (item 19230), at one of the 8 places of the Bandit fortress that the client offers. Everybody but its own side can destroy it. It has 300,000 HP and shows the name of its guild.
- The defenders put up barricades (item 19231) at 16 places, for which the commander, a deputy and the battle administrator have the right. A barricade has 80,000 HP and stops everybody, on the server too. Attackers can destroy it.
- The commander and the deputies of the defenders repair the heart, a tower or a gate with a repair kit (items 19234, 19609, 19610): 1, 2 or 3 percent of its HP every 3 seconds, four times. All kits share one reuse time of 30 minutes.
- What people put up disappears 5 seconds after it fell, and at a conquest, the end of the war and a restart. The item is spent. After a conquest and at a restart that also means the camp.
- The fortress officials sell these items (`STORE_*_OFFICIAL_TAB1`). They work only inside, only in the war and not with a job outfit. The reuse times come from `itemdata.txt`: 30 minutes for a camp and 30 seconds for a barricade. They are kept for each character and forgotten at the next war and after a restart.
- A [look](transformations.md) goes on in the war, as in a guild war. Name and guild stay visible, so everybody can tell the side. Going through a gate ends the look of a monster and a copy, as every loading screen does. In the look of a monster a player has only the ordinary attack, and that counts at structures. The trace mark, Duplicate and taking a Death Essence do not work on a structure (`3006`), and nothing is paid. The trace mark and Duplicate work on enemies too.
- The heart can be attacked when all towers fell and 180 seconds passed. The client counts these seconds by itself after `0A`. That message has no field for the time that is left, so somebody who comes in later gets none and sees no countdown. Only the list at login has the seconds.
- When the heart falls, the guild with the most damage on it holds the fortress. The damage counts for the guild that a player was in at that moment. If that guild is gone, the next one follows. Everybody sees kind 8. All structures stand again, also if no guild is left that could hold it, and everybody inside gets the new list. Everybody who does not defend goes to the gate in the field, and for five minutes only defenders come in (`1C1E`).
- The same can happen again until the end. The owner keeps the taxes and the manager until then, but cannot change anything during the war (`2818`).
- A closed gate stops players on the server. An open or destroyed one does not. The master, the deputies and the battle administrator of the holder open and close it at the pulley. Attackers have to destroy it.
- At the end the structures disappear. The last holder becomes the owner in one transaction, with a rate of 0, no introduction and no taxes of the old owner. A heart that fell in the last second still counts. The applications of this war are deleted. Everybody but the owner and its allies goes to their return point.
- A fortress without an owner has no defenders at first. The seal works as usual. If nobody destroys the heart, it stays without an owner.

### Between two wars

The structures and the guards stand only in a war, as the owner decided. Until then they are rows in the database, and the windows of the client show them.

- The master of the owning guild employs the battle aide at the manager. It costs 30,000 gold of the master and 3,000 points of the guild. These numbers are in the window of the client itself (`00D1DB84`, `00D21F2A`). `employment-gold` and `employment-points` under `[game.fortress]` change what the server takes, but the window keeps showing its own.
- The aide stays until the fortress has another owner. Before that the aide has neither a shop nor the entry for the structures. The shop has the guard scrolls: 200,000 gold for a guard that stays and 240,000 for one that patrols.
- The master and the battle administrator upgrade and repair structures. The window of the client offers it to the same two (`00B0E4D3`, `00B0E4ED`). The price of an upgrade is 10,000, 20,000 and 30,000 gold of that person with 1,000, 2,000 and 3,000 guild points. The person needs the level of the next form. After reaching the second level a structure waits 7 days. A guard tower becomes a tower of lightning, blaze, freezing or dark.
- Only a whole structure can be upgraded. A repair costs one gold for each missing point of health and no guild points. That is what the window works out (`00B0D7A0`).
- Two people who order at the same time cannot pay twice. Each order names what its sender saw, and the second one is refused with `2839`.
- The master and the battle administrator assign guards with the scrolls, inside the fortress and only between two wars. The guard stands where the client put the mark. 15 guards fit into the Bandit fortress and 30 into the others.
- Everything that is bought is stored in one transaction with the gold, the points or the scroll. All of it is refused from the beginning of the war until the owner is stored.
- In the war the guards take their posts. They attack everybody in the war who does not defend, and only those can hurt them. Allies of the owner are safe, also from each other's area effects. Whoever comes later sees them like everybody else, with the name of their guild.
- A guard gives no experience, items, berserk points or quest credit. It does not come back in the same war, also not after a restart. A restart brings back those that are left, with full health.
- The guards leave at the end of the war, and at once if another guild takes the fortress or their guild disbands. The next war needs new ones.
- The upgrades stay with the owner. If somebody takes the fortress, its structures have their first form again, and nobody is employed.
- At the end of the war the structures of the owner keep their damage. They start the next war like that unless somebody repairs them. A destroyed one starts destroyed.

### Interruptions

- `local_fortress_applicant` has the applications and `local_fortress_war` the war that runs, with the guild that holds the fortress. An application belongs to a war from the moment that war begins, and only the end of that war deletes it. After a restart in the war it goes on: the same holder, the structures as they were at the beginning and the damage forgotten. If the server is down at the end, that damage is forgotten too. Whoever logs in inside goes to the gate in the field. Nobody pays again.
- If the server was down at the end, the next start stores the owner. If it was down for a whole war, or the switch was off, the applications count for the next one.
- If the clock is set back by up to an hour, the war goes on and lasts that much longer. That also covers the hour that repeats at the end of summer time. A restart in that hour ends the war: a guild that had taken the fortress owns it, and otherwise the war begins again at its time with the same applications. If the clock goes back farther than an hour before the beginning, the war is taken back: the structures disappear, a conquest is forgotten, the applications stay, and the war begins again at its time. The same happens if the server restarts after such a correction.
- If the server restarts in a war and the database does not answer again until the end, the war does not go on. A guild that had taken the fortress before the restart owns it, and its applications are used up. If nobody had taken it, the war counts as not decided: the owner stays and the applications count for the next war, also if people had fought. The server cannot tell whether they had.
- `local_fortress_war_over` has the beginning of the last war that is over, for each fortress. A war that ended does not begin again when its hour comes twice, not even after a restart. If a clock that ran ahead already brought the next war, that one is skipped when its real time comes: guilds apply for the war after it, the windows show that one, and nothing is announced for the skipped one. Without another war in the schedule the fees go back.
- If the fortress left the list or the schedule changed in the middle of a war, the next start ends that war. A guild that had taken the fortress owns it. Otherwise the applications stay.
- A guild that disbands loses its application and the fee. If it held the fortress, nobody holds it, and without another conquest it has no owner after the war.
- A database that does not answer is asked again every five seconds. Until the owner is stored, nobody can apply.
- A player who logs out inside is there again after the login. If the war is over and the fortress belongs to somebody else, the server sends the player away.

## Rules

- `[game.fortress.owners]` names the first owner of `jangan`, `hotan`, `constantinople` and `bandit` by guild. It counts only for a fortress without an owner, once at the start, and not for a guild that applied for a war. A guild owns one fortress at most. One that got another fortress in the meantime cannot take a second one.
- A disbanded guild loses its fortress. Taxes that it did not collect are cleared in the same transaction, as the owner decided. A trade that is being stored at that moment is cleared too or pays nobody. The next owner also starts without a rate and an introduction.
- Without a war the gates in the field lead inside only for the owning guild and its allies without a job outfit. The gates inside lead out for everybody.
- A reverse scroll never leads into a fortress, also not to a party member inside, and no point can be saved there. The scroll does not know guilds, and what the client expects for members is not known. A guild recall starts only in a town, so it cannot lead inside either. Both can bring somebody out, also in a war. So can a return scroll. The client has texts that forbid it in a war (`18EB`, `18EE`), which are not used.
- `705D` brings a member of the owning guild to the first gate inside. It is refused while dead, with a job outfit, with a loaded transport, with a locked bag, while stunned or otherwise unable to act, during a battle or survival arena match, and in the cooldown. A player with an open stall cannot send it.
- A purchase at a taxed shop costs the tax on top, and a sale pays the tax less. The owning guild and its allies pay nothing. The tax is stored in the transaction of the trade.
- The tax is rounded down for one package or one sold piece and then multiplied by the count. The windows of the client do the same for a purchase (`00D65320`, `00D68150`) and a sale (`00CA5490`).
- Buying back an item costs its full price without the tax that was taken at the sale. Otherwise selling and buying back would create tax income out of nothing.
- Only the guild master can use the tax window and the introduction, and only at the manager inside the fortress. Each change checks the owner and the rank again in its transaction.
- The levy moves the gold from the fortress to the master in one transaction. The bag stays locked until the result is known. After a lost answer the player has to log in again.
- Guild and alliance changes in other systems are noticed within ten seconds.
- A new rate reaches an open shop. `385F` kind 7 stores the rate for the open shop of that fortress (`00DE828B`) and draws its page again (`00D307A0`). An open window for the amount or the confirmation was not seen to change. It can show the old price until it is opened again, and the server takes the new one.

## What the last part added

**Towers.** A guard tower of the second to fourth form attacks. The skill of its character row says how: every 5 seconds it takes 5, 8 or 11 percent of the health (`pdm2`) from the nearest people within 250 units, 18 or 24 of them, and brings its state: shock, burn, frostbite or poison. From the third form on (freezing: the fourth) a second one comes with it: decay, weaken, freezing or combustion. It hits whoever fights in this war and does not defend, never in a town. It stops when it falls, while the heart changes hands, and with the war. The client has no picture for these skills. So everybody around sees the health and the states of the victims, but no shot.

**Smith.** The guild master employs the smith like the aide. In peace everybody of the owning guild can look at the goods. The master and the production administrator (role 8) start, stop and collect. `silkroad-agent/data/fortress-goods-1696.tsv` has the goods of each fortress from `siegefortressitemforge.txt`: gold, guild points, minutes and the size of a stack. One kind of goods is made at a time, one stack at most. Price and time count for each piece, and an administrator pays and waits 15 percent less, as the client calculates (`00B0B2C0`). Gold and points are taken in one transaction with the order. Stopping gives nothing back, as the text says. Collecting takes the goods out of the database in the transaction that puts them into the bag, so they come once. A full bag takes nothing. A restart changes nothing, and a new owner finds neither goods nor smith.

**Blessing.** The master pays gold and guild points at the manager for one of the rows of `refsiegeblessbuff.txt`. Members of the guild and its allies who are online, alive and not in an arena get the skill 32093 to 32098. Whoever comes later goes without.

**Flags.** A flag stands for 5 minutes, has 17,000 HP and can be destroyed by the other sides. Everybody of the side of its guild within 200 or 250 units, up to 24 people, has the effect of its skill: more damage, less damage taken, or 5 percent HP and MP every 5 seconds.

**Tablets.** The commander calls a fortress monster of the own level. It fights for the side of its guild, gives no experience and no loot, and leaves with the war. For the client six of the ten kinds are `CICGuard` (1.2.4.3) and four are ordinary monsters (1.2.1.1: Tai-Sui, Senior General, Mujigi and Battle Golem), so the server uses the spawn layout that fits. Mujigi of level 140 (22162) is the one row of its kind with 1.2.4.3.

**Vibration bomb.** Thrown at a foe up to 150 units away. It hits up to eight foes within 20 units of the target, knocks each back with 50 percent and stuns for 3 seconds. It takes no health.

## Local choices

- That the price of goods counts for each piece is inferred. The client counts the time that way.
- Each blessing of a fortress can be bought again after an hour. The hour is the reuse time of the skill and the client has the text `284A`, but what it counts for is not known. A restart forgets it.
- A blessing cannot be bought in a war, like everything else at the manager.
- A summoned monster stays 10 minutes. The text only says "temporarily". Its level is that of the commander, because the tablet names level 1 and the files have a row for each level.
- A flag and a monster stand where the person stands, at most 125 units away as column 94 of the item says with room for the way. A bomb flies 175 units.
- All flags share one reuse time of 5 minutes, and all tablets one of 20 minutes, by the groups in column 125.
- When a guild changes its side, its flags and monsters go. After a restart in the war they are gone too, and the time until the next one is forgotten.

- The aide is employed once and not for a time. No text or file names a time.
- The battle administrator may pay for upgrades and guards with their own gold. The guild points come from the guild.
- Damage stays until the next war. The client has a price for repairs, so something must be left to repair, but no text says when.
- A guard has the level of the person who assigns it, up to 140. The scroll names a guard of level 1, and the files have one for each level.
- A post is at most 220 units away from the person.
- A guard that stays goes 8 units from its post, and one that patrols 500, as in column 94 of the character data. The first one attacks whoever is in reach of its weapon, the other one sees 200 units far.
- A guard that lost its enemy goes back to its post and [heals there like a monster](monster-skills.md#healing-after-a-fight).
- Temptation does not work on guards.
- A guard cannot be dismissed. In the war the client has a text against it, and in peace nobody sees the guards.

- The official server never told how much a basic attack takes from a structure. It is normal damage against the defence of the structure. The files say 0 for that, so the general rule for a level 1 target is used. The heart and the gates of the Bandit fortress have 464,000 HP.
- Of two guilds with equal damage, the one that had it first holds the fortress.
- After a conquest all structures are restored, and the towers have to fall again. No text says it.
- "Near" a camp is 90 to 150 units, at a random free place. The place in front of the Gate of Resurrection is 100 units from it, on the side of the heart. If nothing is free there, the first gate inside is used.
- A player whose guild has no part in the war gets up in the field.
- A guild can have one standing camp. No text or file has a number.
- Only defenders use barricades and kits. The text of the barricade says that it keeps the foes out of the castle, and the kit names only structures of the defenders. A structure takes one kit at a time, and none if it is whole.
- A pulse of a kit is read from the parameters of the skills 20507 to 20509 (`dura` 12000, `puls` 3000, `heal`). Nobody has seen the effect of one.
- Kills count only between opponents of the war, only inside. Killing the same player again counts again.
- Everybody inside leaves at the beginning, except the owner. Nobody is told to wait.
- The application period and its end 30 minutes before the war.
- Defending is free, and allies of the owner cannot attack.
- A guild in a guild war, and one that comes after the last place is taken, get the general text `2839`. A full fortress says `1C1C`. The client has no text of its own for these.
- The pulley moves the gate that is nearest to it. No table joins them.
- The distance to a gate is measured to the nearest point of its model, so it can be hit at its wings. 
- The health of a structure reaches the client like that of a monster: in the spawn, in the answer to a click and as damage in `B070`. Neither gets a `3057` with its health.
- An hour is the limit for a clock that is set back.
- The war ends no look. A cape, an arena and a job outfit do, but no text of the client names the fortress war.
- Gates and barricades stop players on the server while they stand and are closed, and 116 other places always do, in peace and with nothing on them too: 34 places for camps, 4 hearts, 11 towers and 67 defensive positions. The client asks column 4 of `eventzonedata.txt` when somebody steps onto a marked zone (`00D8A400`): kind 1 lets nobody in at any time. It does not ask for the state there, so a destroyed tower or heart stays closed. Whoever is on such a place can leave it. The same function has another rule for somebody with a team in the battle arena or in Capture the Flag (`+8FA` and `+8F9`), which does not concern a fortress. On 28 December 2026 a client stopped at the empty place 172 and the server ran on for 69 seconds.
- The squares come from the marked triangles in the walking mesh of the client. A model of its own, like a tower of Jangan, has a mark called `event` at the place of the structure. A larger model has marks with the name of the place, like `structure_pos_bj_fort_stone_01_r180`. The client looks for the row by the number of the object or else by this name without `_r180` (`010C1650`, `010BF990`). The 68th defensive position, 107 of Jangan, has no place in `objectstring.ifo` and no mark, so nothing is closed there. All marks are rectangles but one: position 147 of Bandit is slightly skewed, and the table is up to half a unit (5 cm) off at one side.
- Only the floor with the marks is closed. The server takes 50 units up and down for it. The small defensive positions lie on walls about 100 units or more above the way below.
- Barricades have rows and places of their own. Nothing is built on a defensive position.
- Camps, hearts and towers are hit at the nearest point of their square, like a gate. Repair kits and siege vehicles measure to it too.
- Local choice: a teleport skill, a charge or a push never ends inside a closed place. The skill or the push is refused as at a wall. Whether the client checks that is not known.
- The place and size of closed gates come from the walking mesh of their models.
- The rate goes from 0 to 20 percent. The slider of the client also allows negative rates. Those would pay customers with gold that nobody gave, so they are refused with `2815`.
- The introduction has at most 100 characters. The limit of the client is not known.
- Returning has a cooldown of five minutes.
- The tax period is always open.
- Only the smith, armor, potion and accessory shops of Jangan, Hotan and Constantinople collect taxes. Dealers of trade goods, ferries, gates and repairs are not taxed. The client is told a rate of 0 there. The Bandit fortress therefore has no income yet.
- Crest revisions are 0, as in the guild messages.
- The list at login names the fortress that the own guild applied for only if the guild was loaded by then. The window of the official always has it.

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
| 8 | u8 side | u32 fortress, u8 side | Cancel the application |
| 9 | Never sent | Empty | |
| `0A` | u8 kind, u32 fortress, u32 structure. No NPC in front | u32 fortress, u32 structure | Build a structure |
| `0B` | u32 structure, u8 branch of a guard tower: 0 lightning, 1 blaze, 2 freezing, 3 dark | u32 fortress, u32 structure, u8 branch. The client draws the first branch whatever this says, so the server sends `385F 0F` after it | Upgrade |
| `0C` | u32 structure | u32 fortress, u32 structure, u32 HP | Repair |
| `0D`, `11` | | u32 fortress, u8 working. If not 0: u32 item, u16 count, u8 finished, u64 seconds left | Production of smith and trainer |
| `0E`, `12` | u32 item, u16 count | u32 fortress, u32 item, u16 count, u64 seconds left | Start production |
| `0F`, `13` | u32 item | u32 fortress, u32 item | Cancel production |
| `10`, `14` | u32 item, u16 count | u32 fortress, u32 item, u16 count | Collect |
| `15` | u16 state: 2 open, 0 closed | u32 fortress, u32 structure, u16 state | Open or close a gate |
| `16` | u32 guard instead of the NPC, u8 kind, u32 fortress | Empty | Dismiss a guard |
| `17` | u32 structure object instead of the NPC, u8 kind, u32 fortress | u32 structure | Remove a structure |
| `18` | | u32 fortress, u8 count, count times u32 structure and u32 minutes until the next upgrade (`00DA4AE6`). The window shows the health and forms of the last `385F 0F`, so that goes first | Structure times |
| `19` | | u32 fortress, utf16 introduction | Read the introduction |
| `1A` | utf16 introduction | Empty | Save it |
| `1B` | | u8 count, count times u64 time, ansi member, u32 points, u8 purpose: 0 blessing, 1 structures, 2 employment, 3 guards, 4 production, 5 guild growth, 6 guild items, 7 cave, 8 other | History of spent guild points (`00EB22A0`) |
| `1C` | u32 buff | Empty | Blessing |
| `1D` | | u8 number of caves created, u8 created. If that is 1: u8 people inside. Then u8, 0 asks for the cost | Cave of Discipline |
| `1E`, `1F`, `20` | | Empty for `1E`. No success case for the others | Create, enter and leave the cave. `20` carries the number of the last manager window in place of the fortress, so the server ignores it |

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
| `0B` | u32 fortress, u32 object, u32 structure, u16 state. For a camp (type 5) also ansi guild (`00DE8E69`) | Structure state. State 1 means destroyed, 2 open |
| `0C` | u32 fortress, u8 side | The own guild applied |
| `0D` | u32 fortress, u8 side | The own guild cancelled |
| `0E` | u8 own. If 0: ansi name, u8 rank. Otherwise u8 rank (`00DE99E7`) | Battle rank, 1 to 6 |
| `0F` | u32 fortress, u8 count. Each: u32 structure, u32 reference, u32 HP, u16 state, u8 and if not 0 ansi name | All structures |
| `10` | u32 fortress, u8 count, count times u32 guild | Guilds in the war |
| `11` | u32 dropped by the client, u32 kills, u32 times the player was killed (`00DE9F77`, `UIIT_STT_FORT_PK_NUM_01` and `_02`) | Kill counter. The client finds the rank by itself, and it clears the counter at the end of the war |
| `12` | u32 fortress, u8 mask | Employed NPCs changed |
| `13` | | Reward went to the master |
| `14` | u8 | 0 shows a text |
| `15`, `16` | | Cave created or closed |
| `1A` | u32 fortress, utf16 introduction | Introduction changed |
| `31`, `32` | | Tax period begins or ends |
| `33`, `34` | | Application period begins or ends |

Fields whose meaning is only inferred: the two countdowns in kind 0 (from `00900750` and `00901200` with `UIIT_MSG_FORT_ETC_ENTER_COUNTDOWN` and `UIIT_MSG_FORT_ATTACK_FORT_STONE_COUNTDOWN`). The u64 in `0D`, `0E`, `11` and `12` is the number of seconds that are left: the window works out the whole time, takes the number away from it (`00B0B2C0`), counts up once a second (`00B09F50`) and is finished when both are equal.

### Menu entries

`B045` sends bits, and `00D27880` turns each bit into an entry with another number. The entries are read at `00D20DE0` and `00D2F7E0`. All numbers are hexadecimal. Earlier versions of this server sent the numbers of the entries as bits, which opens other menus: bit `33` is the equipment exchange.

| Bit in `B045` | Entry | NPC |
| --- | --- | --- |
| `17` | `32` | Battle aide |
| `15` | `33` | Manager: tax, employment, blessing, cave, introduction, schedule |
| `16` | `34` | Official: application window |
| `1D` | `35` | Gate pulley. A u16 with the state of its gate follows the bits, 2 open and 0 closed (`00DC6EC1`, the same field as in `B05E 15`, `00DA4A89`) |
| `18` | `36` | Smith |
| `19` | `37` | Trainer |
| `27` | `42` | Leave the cave |

### Tax in B045

`00DC6520` reads a standard NPC in this order: u64 menu, u16 only with bit `1D`, u8, two u16 only with bit `1F`, a list only for the survival arena manager (`00DC707F`), u8 only for the 16 specialty traders `NPC_*_COMMERCE1` and `2` (`00D98E70`), and for an NPC with a fortress in its reference data (column 56) u16 tax rate. Gate pulleys and dungeon stones (type 1.2.2.1 to 1.2.2.3) are the same class and are read the same way (`00D35640`). Their columns 56 are empty. For all other NPCs the client leaves the tax unread. A teleporter or gate has no byte before its menu. Five of them have one more block there: `STORE_TOMB_GATE_IN`, the two desert gates, `INS_TEMPLE_SETH_TELEPORT` and `STORE_RC_TAHOMET_GATE`. See [caves](caves.md) and [the tomb](pharaoh-tomb.md). `00D1E3F0` adds `price * rate / 100` to a purchase and takes it from a sale, in single precision and rounded down. Members of the owning guild and its allies pay no positive rate. A negative rate counts for them too.

### Codes

`B05E` (category `1C`): `2806` no fortress, `2807` only the guild master, `2808` not possible in this period, `2809` already employed, `280B` no guild, `280C` guild level, `280D` too few members, `280E` guild points, `280F` gold, `2810` already applied, `2811` already owns a fortress, `2812` alliance, `2813` no application, `2814` not the application period, `2815` rate not allowed, `2817` no permission, `2818` not during the war, `2819` to `281D` smith, `281E` to `2826`, `2831` and `2832` structures, `2827`, `2828` and `283C` may not operate, `282C` to `282F` not allowed, `2830` repair money, `2833` and `2834` level, `2835` and `2836` upgrade money, `2837` upgrade too early, `2838` same rate, `2839` wrong state, `283F` introduction too long, `2840` to `284C` blessing and cave.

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

The columns for people, guilds and fee have no names in the file. Their meaning is inferred. World numbers come from `gameworlddata.txt`. Taxed NPCs name their fortress in column 56 of the character data, taxed gates in `teleportbuilding.txt`. The slider of the tax window goes from -20 to 20 percent (`00CE9430`). `siegefortressbattlerank.txt` has six ranks at 45, 75, 135, 210, 300 and 450 points with the skills 20510 to 20515. `siegefortressitemforge.txt` has the production costs. `siegefortressguard.txt` has the guards of each fortress. Positions exist for officials, managers, battle aides, smiths, gate pulleys and also for the heart, the towers and the gates: `eventzonedata.txt` and `objectstring.ifo` have them. `silkroad-agent/data/fortress-structures-1696.tsv` is what the server uses: fortress, structure, kind, reference, region, x, y, z, angle, yaw, and for a gate, barricade or camp the least and greatest x and z of its model. Rows of camps and barricades are the empty places. The angle is worked out from the reader at `00D3658C`.

### Structures

A structure (type 1.2.5) in `3015` and `3019` has u32 reference, u32 HP, u32 structure (the row of `eventzonedata.txt`), u16 state and then the same bytes as every character: u32 object, position, movement and state (`009CDAF0`, `009DF1F0`). A camp (1.2.5.5) has u32 guild and, if that is not 0, ansi name behind them, in front of the spawn event of `3015` (`009CDCF3`, `009CDD5F`). The shared crate has tests with the exact bytes, also for what follows a structure in the same message.

A click on one is answered like a click on a transport: object and HP. Refused attacks use category `30`: `303F` only attackers, `3040` the towers still stand, `3041` only during the war, `3046` the seal is not broken yet.

A structure also has a still copy in the map of the client. It is hidden while the object is in view and shown again when the object leaves (`009CE590`), so a structure that seems to be there is no proof that its message arrived.

### Pulleys

A gate pulley (type 1.2.2.1) and a dungeon stone (1.2.2.3) are `CICNPC` in the client like every other type 1.2.2 (`00D35640`) and have the bytes of an ordinary NPC. Until 28 December 2026 the server refused to write them, which lost the whole `3019` with everything else that came into view at that moment.

### Guards

A guard, a flag or a tablet monster (type 1.2.4, all `CICGuard` by the class table at `00D357E9`) in `3015` and `3019` has the bytes of every character and behind them u32 guild and ansi guild name, in front of the spawn event of `3015`. The shared crate has tests with the exact bytes. A click on one is answered like a click on a structure. The client class `CICGuard` is no monster, so the additional u32 of monsters is missing.

`siegefortressguard.txt` allows the Chinese guards at Jangan and the Bandit fortress, the Persian ones at Hotan and the European ones at Constantinople. `silkroad-agent/data/fortress-upgrades-1696.tsv` is what the server uses for the structures: reference, health, level, gold and points for the next form, minutes of waiting and the next forms.

### Items in 704C

The part behind the item word, and the parameters of the item in `itemdata.txt`.

| Item | Type | Behind the item | Writer |
| --- | --- | --- | --- |
| Camp, barricade | 3.3.3.8 | u32 fortress, u32 structure | `00888955` |
| Repair kit | 3.3.1.10 | u32 object | `00888B06` |
| Guard scroll, flag | 3.3.3.7, 3.3.3.9 | u32 fortress, u16 region, f32 x, y, z | `008884A7` |
| Tablet | 3.3.3.6 | u32 fortress, u16 region, f32 x, y, z | `008887B7` |
| Vibration bomb | 3.3.6.2 | u32 object | `00888AAE` |
| Summoning scroll | 3.3.3.11 | Nothing | `00888A7A` |
| Siege vehicle | 3.3.3.2, the type of riding scrolls | Nothing | `00885220` |

The table of sub-types is at `00888FF0` with the addresses at `00888FDC`.

The client marks the free places by itself. It takes them from its own files (`009139F3`, `00913960`), so the server sends no empty places. Column 119 names the structure or the skill, 120 is 1 for inside only, 122 is 1 for only in a war and 2 for never in one, 124 is the reuse time in milliseconds and 126 the roles (1 commander, 2 deputy, 4 battle, 8 production, 16 training, 32 engineer; `00C83DFA` to `00C843BA`).

Refusals in `B04C`: `18E0` wrong place, `18E1` only inside, `18E2` only in the war, `18E3` only attackers, `18E4` only defenders, `18E6` no right, `18E8` no more structures, `18E9` job uniform, `18EA` cannot be used, `18EC` wrong target, `18EF` too many, `18F1` already built, `18F2` not in the war, `181E` busy.

### Cave of Discipline

`refsiegedungeon.txt` has the same row for the four fortresses: 2 caves, 600,000 gold and 3,000 guild points. The cave is region 8011, world 61: 30 players, 8 copies, an exit (33344) and monsters from level 60 to 105. Its rows in `gameworldconfigdata.txt` forbid PvP, job outfits, riding, transports and stalls inside, and warn 10, 5 and 1 minutes before the end. `B05E` refuses with `280E` guild points, `280F` gold, `2843` no more caves, `2844` a cave exists, `2845` creation failed, `2847` no cave, `2848` may not enter, `2849` full.

- **Create.** The master, at the manager inside the own fortress. The cave costs nothing by itself. Every member of the guild who is online hears of it.
- **Enter.** Members of the guild that owns the fortress. The first visit of each member to a cave costs 600,000 gold of the player and 3,000 points of the guild, both or none. Whoever paid can leave and come back until the cave closes. The history of guild points names the visit as "cave".
- **Inside.** 48 places of strong monsters, which return after 20 to 40 seconds, and 37 of uniques, which return after 5 to 10 minutes (packed spawn data). `CONTROL_NOTIFY_SPAWN_UNIQUE_MONSTER_MSG` is on, so the people inside read which unique appears. One unique stands at each of its places. The exit and return scrolls lead out. A player who signs out inside stands in the same cave again if it is still open, otherwise in the fortress.
- **End.** After 120 minutes, when the guild loses the fortress, or when a war for it begins. Whoever leaves the guild inside is sent out after 5 seconds. After a restart of the server all caves are closed, and those who paid have to pay again.

Local choices, because the client has only the numbers and texts:

| Choice | Value | Where |
| --- | --- | --- |
| The 2 caves count per UTC day, like the visits to other dungeons | | `local_fortress_cave` |
| Time that a cave stays open. The client's list has the warnings but no end | 120 minutes | `[game.dungeons.cave-of-discipline]` |
| Only the master creates, every member may enter, allies may not | | `fortress/cave.rs` |
| Each member pays at the first visit. The client asks "0 asks for the cost" for each character, so the fee is **inferred** to be personal | | `fortress/cave.rs` |
| No cave during a war | | `fortress/cave.rs` |

## Siege vehicles

Switch: `siege-vehicles` under `[game.systems]`, on by default. It has no effect without `fortress-war`. While it is off, the scrolls are refused and stay in the bag. No migration.

An engineer of the attackers uses a scroll in the war and sits on the vehicle at once. The recipes 133 and 134 make the scrolls (production scrolls 82559 and 82560, 500,000 gold each at the officials).

| | Catapult | Battering ram |
| --- | --- | --- |
| Scroll, column 119 | 33749, `COS_T_FORTRESS_CATAPULT` | 33750, `COS_T_FORTRESS_BATTERING_RAM` |
| Character, type | 33738, 1.2.3.11 | 33739, 1.2.3.10 |
| Health, running speed | 506,494 and 50 | 886,365 and 40 |
| Skill, range, pause | 32903, 400, 6 seconds | 32904, 40, 3 seconds |
| Damage in the skill | 6777 to 7812, 92 percent | 11295 to 13020, 109 percent |
| Hits | Only guard towers | Only gates |

| Packet | Use | Client address |
| --- | --- | --- |
| `704C` | Slot and item word, nothing behind | `00885220` |
| `30C8` | The window of the vehicle, as for a horse | `00754ED0` |
| `3015`, `3019` | The vehicle, as a horse: nothing behind the bytes of every character | `009D27D0`, `009D1E90`, `009D17B0` |
| `70CB`, `B0CB` | Get on and off | `00AC7440`, `00D47EC0` |
| `70C6` | Send the vehicle away | `00AC7440` |
| `70C5` with order 1 | Drive | |
| `70C5` with order 2 and u32 target | Attack. The client sends it for a click on a structure while the player sits on a vehicle with a skill | `00880030` |
| `B070` | The shot, with the vehicle as the attacker | |
| `B0C5` with order 2 | Refusal: `3006` wrong target, `3007` too far, `303F` own structure, `3041` not in the war | |

The server checks in this order: alive and not busy (`181E`), no monster form (`18C3`), no job uniform (`18E9`), no other mount (`185C`), inside a fortress (`18E1`), war (`18E2`), guild takes part (`18F2`), attackers (`18E3`), role 32 (`18E6`), level 75 (`1810`). Only then it takes the scroll.

After an order to attack the vehicle drives into range once, stands and shoots until the target falls, the driver gives another order or the driver cannot act. Its damage counts for the driver and for their guild, like a blow of their own. The vehicle disappears for everybody when the driver gets off, dies, travels, signs out, loses the role, or when the fortress falls to their side or the war ends.

**Nobody can hit a vehicle.** The client does not allow it: a click on a character with a rider goes to the rider (`0087F8D0`, `009DC690`), and `009D1500` refuses the types 10 and 11 as targets. So enemies attack the driver. The health in the window never changes.

Local choices:

| Choice | Value |
| --- | --- |
| Damage | The numbers of the skill, without the defence of the structure |
| Getting off | Ends the vehicle, like a horse. The scroll is used up |
| Out of range | It drives there in a straight line and gives up after 2 seconds of standing (`3007`) |
| Spare range | 20, plus the size of the structure |
| Passengers | None. The role text allows three engineers for a guild. No layout for a second person on a vehicle was found |

## Not built

- Summoning scrolls (24762 to 24765). They work only outside a war, and the text says "Summoned monster will decreace attack range of target". Nothing says whom the monster attacks in peace. With experience and loot of a unique each, at a price of guild points, this is a decision about the economy. The smith makes them, but using one is refused.
- The trainer. The client offers the goods of type 3.3.3.2 there (`0090BA50`), and the shipped table has none. Then the client leaves the trainer out of the employment window (`00D22290` to `00D22314`). So nobody can reach the requests `11` to `14` with these files.
- Climbing an upgraded tower. The client lets players do it from the second form on.
- Contribution scrolls (33209 to 33213) and the skills of the hearts (25042 to 25045) and of the command post (20526).
- A fifth level of the structures. `siegestructupgradedata.txt` names it, but the character data does not have it.

## Test with the official client

Before anything else, click an ordinary teleporter in a town. `B045` for teleporters and gates had a 0 byte too many in front of the menu, already on `main`. The client reads that byte only for characters (`00DC6520`). The menu must show its normal entries. The Rust client reads `B045` through the shared crate and needs the same server revision.

1. Apply the migrations. Put the name of a guild under `[game.fortress.owners]` as `jangan` and start the agent.
2. Log in as a member. The fortress window should name the guild and its master, and the other three should have no owner.
3. Use the command to return to the fortress. After the loading screen, use it again. The client should show that it is too early.
4. Leave through a gate inside and enter again in the field. A player of another guild must be refused with a text.
5. As the master, talk to the manager and set the rate to 10 percent. Everybody online should see the news.
6. As a stranger, buy a potion in Jangan. Compare the gold with the price in the window. Buy ten at once and compare again. Sell something and buy it back.
7. As a member, buy the same potion. It must cost the plain price.
8. As the master, open the tax window, take a part of the income and log in again. Gold and income must fit.
9. The manager, the officials, the smith and the pulleys must show their own menus now. Try the trainer. He must show a text and close normally.
10. As the master, open the window of the cave. It must show that 2 are left. Create one, and look again: 1 left, 0 people. Enter: the client asks for 600,000 gold and 3,000 guild points. Compare gold, points and the history of guild points. Fight, leave through the NPC at the end of the cave and enter again without paying. A second member pays too and stands in the same cave. Sign out inside and in again. A stranger and a member without the gold must be refused with a text.
11. Employ the smith and open his window. Order one kind of goods, look at the time that is left, log in again and look again. Collect a part when it is finished, then the rest. Fill the bag and try to collect.
12. Buy a blessing at the manager with an ally next to you and a stranger. Only the ally and you have the icon. Buy the same one again: a text.
13. Click a gate pulley in the Bandit fortress. Without a war it must say that this is not possible. At another fortress a window without a function must open and close normally.
14. Talk to other NPCs. Their menus must look as before. For the specialty traders `B045` is one byte longer now.

### The war

Two guilds of level 3 with seven members each, and two clients. For the test let the war begin soon, for example:

```toml
[game.fortress]
schedule = [{ from = "15:00", to = "16:00" }]
application-ends-minutes = 5
```

1. As the master of a guild without a fortress, talk to the clerk of the Bandit fortress in Jangan. The window must show these times. Apply for the attack. 2,500,000 gold must go, and a member online sees a message. Apply again: a text. Log in again: gold and application must fit.
2. Apply with a guild below level 3, as a normal member, and in the last five minutes. Each must show its own text.
3. Stand in the fortress as a guest before 15:00. At 15:00 the message comes, and you land at your return point.
4. Go in through the gate in the field with both guilds. **Watch the first moment inside closely: the client reads the structures here.** The heart, two towers and two gates must stand at their places and look in the right direction, and players and NPCs must appear as usual. If the client closes, note the last message in the log and turn off `fortress-war`.
5. Walk against a closed gate. The client and the server must stop at the same place. As the master of the holder, open it at the pulley. Both clients must see it open.
6. As an attacker, hit the heart, use a skill on a tower, and as a defender hit a tower. Each is refused with a text. Then hit a tower with a basic attack. Its HP must go down for both clients.
7. Attack a player of the other side without a PvP cape. Die, and revive with both buttons. The client counts 15 seconds. Then an attacker without a camp must stand at the gate in the field, the owner at the Gate of Resurrection inside and an ally of the owner at a gate inside, all without a loss of experience.
8. Destroy both towers. The countdown of 180 seconds must appear. Destroy the heart after it. To save time, give the attackers strong weapons.
9. Everybody sees the new holder. The losers stand outside and cannot come in for five minutes. The structures are whole again.
10. Restart the agent now and log in again. The same guild must hold the fortress.
11. Hit a gate at its far left and right end. The character must walk there and hit.
12. Log out inside and in again. You must land at the gate in the field.
13. Wait for the end. The winner owns the fortress in the window, the rate is 0, and a new application is possible.

### Camp, barricade, repair and ranks

1. Buy the manuals and a repair kit from the clerk of the Bandit fortress in Jangan. Use the manual of the command post in peace: a text.
2. In the war, as the master of the attackers, use it near a place that the client marks, and click the mark. **Watch the moment when the camp appears, for both clients.** It must show the name of the guild. If a client closes, note the last message in the log.
3. Log in with another character who then sees the camp in a group of things. Nothing behind it in the list may be missing.
4. Use the manual again at once, as a normal member, and as a defender. Each is refused with a text.
5. Die as an attacker. After 15 seconds you must stand close to the camp, on ground where you can walk.
6. As a defender, destroy the camp. The message must name the guild. The place is free again after a few seconds.
7. As the master of the defenders, put up a barricade. Both clients must stop at it, and nobody may jump back when walking against it. Destroy it as an attacker and walk through.
8. Damage a tower and use a repair kit on it. Its HP must go up four times for both clients.
9. For the ranks, 45 kills are needed. The counter must appear at 45 with the rank, and the buff must show for 10 minutes. Without that many, look only that nothing appears after a kill.
10. As the master of the owner, open the history of guild points at the manager. It must have the same rows as the guild manager in a town.

### Aide, upgrades and guards

1. Before a war, as the master of the owner of the Bandit fortress, click the battle aide inside. There must be no shop and no entry for the structures. The guild needs 3,000 guild points for the next step.
2. Employ the aide at the manager. 30,000 gold and 3,000 points must go, and the aide must have both entries now. Employ again: a text.
3. Open the structures at the aide. **Watch this moment closely.** The window must show two towers, two gates and the heart with their health.
4. Upgrade a tower and choose freezing. The window must show that kind of tower and 7 days until the next upgrade. Gold, points and the history at the manager must fit. As a normal member, the buttons must be missing.
5. Buy a guard scroll of each kind from the aide. Use them inside. The scrolls must go, but no guard appears before the war. Outside the fortress there is a text.
6. Let the war begin. **Watch both clients when the guards appear.** They must show the name of the guild. The upgraded tower must look like the chosen kind.
7. Go near them as an attacker, as a member of the owner and as an ally. Only the attacker is attacked. The one that patrols follows, the other one stays.
8. As a defender, attack a guard: refused. As an attacker, kill one. No experience and no items.
9. Restart the agent in the war. The killed guard stays away, and the other one is back.
10. Damage a gate and let the war end without a conquest. The guards are gone. The aide must show the damage, and a repair must take as much gold as health is missing.

### Towers, flags, tablets and the bomb

1. Upgrade a tower before the war. In the war stand within 250 units of it as an attacker, a defender and an ally. Only the attacker loses health every five seconds and shows the state, for both clients. Destroy the tower: it stops.
2. As the master, use a flag of healing in the war. **Watch both clients when it appears.** It must stand at your place with the name of the guild. Your side gets the icon and health, the others do not. Walk away: the icon goes. Let a foe destroy it.
3. Use a tablet that calls Hang-A, and one that calls Tai-Sui. **Watch this moment closely, because the client reads the two in different ways.** Both must attack only the other sides.
4. Throw a vibration bomb at a group of foes. Up to eight are stunned, and some are knocked back. Look whether the client shows a throw.
5. Try each of them in peace and as a normal member. Each is refused with a text, and nothing is used up. The bomb needs no rank.

### Vehicles

1. Make a siege vehicle: give a member of an attacking guild the role of the engineer and scroll 33749 or 33750. During the war, use the scroll near a gate or a tower. The player should sit on the vehicle, and a second player should see both.
2. Drive by clicking on the ground. Click on a gate with the ram and on a tower with the catapult. The vehicle should drive into range and strike by itself, and the health of the structure should fall for both players. The ram must refuse a tower with a text.
3. Get off. The vehicle should disappear for both players. Repeat with a death, a logout and the end of the war.
