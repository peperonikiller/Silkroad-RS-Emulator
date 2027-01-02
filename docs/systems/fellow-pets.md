# Fellow pets

Switch: `fellow-pets` under `[game.systems]`, on by default. It has no effect without `companions`. Migration: `20261231000100_fellow_pets.sql`. Code: `silkroad-agent/src/game/companions/fellow/` and `crates/silkroad-protocol/src/fellow.rs`.

A fellow pet (companion kind 9) keeps one model while it grows. It has a level, experience, satiety, health, six skills of its own, gear, up to six skill books and combat values. With a saddle it can be ridden. Its scrolls have type 3.2.1.3 and its models are `COS_PET2_...` with type 1.2.3.9, in three lines: aggressive (`ASS`), protective (`PRO`) and enchanting (`ENC`).

With `fellow-pets = false` its scrolls and supplies answer `1803`, its other requests get no answer, and no pet returns after a login. Stored pets stay as they are.

**Tried in the official client so far:** steps 1 to 5 and 7 of the list below in part: the call from a new scroll, the window with its three tabs, the sight of a second player, gear on and off, an attack with the button, experience and a level, the return after a login, the pause after a dismissal, the 20 seconds after combat and a ride on a Mall saddle. The combat values went out as 30CA until 2026-12-27. That is another message, and the client crashed on it when the pet was not in view yet. The rest has not been tried. The layouts come from the disassembly of `sro_client.exe` 1.696. Items, skills and growth come from the tables in Media.pk2. Everything under "Local choices" is a decision of this project.

## Evidence

Addresses are in the 1.696 client.

| Message | Layout | Source |
| --- | --- | --- |
| 30C8 kind 9 | The common start, HP u32, unused u32, experience u64, level u8, satiety u32, skill experience below one point u16, stored skill points u32, 30 switches u32, settings u32, name, slots u8, count u8, items, owner u32, unused u8, scroll slot u8 | 00742620 |
| 3422 | Pet u32, strength u16, intelligence u16, physical attack 2 u32, magical attack 2 u32, six u16 for defense, resistance, hit and evasion, block u16, critical u16, maximum HP u32 | 00DDC490, 007430B0 |
| 30C9 | Kind 2: slots u8, count u8, items. Kind 8: experience i64, skill experience i64, stored points u32, source u32. Kind 9: maximum HP u32 | 00DD3CD0 |
| 7421, B421 | Pet u32, skill u32, on u8. The reply is 1 and the same fields, or 2 and u16 | 00E56D40, 00DD69B0 |
| 7425, B425 | Pet u32, a u32 of unknown meaning, item slot u8, place u8. The reply is 1, or 2 and u16 | 00E5D5B0, 00DD6930 |
| 7427, B427 | Kind 1 is evolution (item slot, scroll slot, choice). Kind 2 is a level transfer (item, source and target slot). The gold in the reply is the new balance. The client takes one item away by itself. For the reply to an evolution see below | 00E5BC10, 00E5EFA0, 00DD62C0 |
| 7547, B547 | NPC u32, pet u32, slot u32. The reply is 1, or 2 and u16 | 00884D20, 00DDA240 |
| 7034 kinds 49 and 50 | Put on: pet u32, bag slot u8, pet slot u8. Take off: pet u32, pet slot u8, bag slot u8 | see `inventory.rs` in the protocol crate |
| 70C5 operation 13 | Skill u32, target u32. An order for one skill | see `mounts.rs` in the protocol crate |
| 704C | Supplies add the world ID of the pet. A revival item adds the slot of the scroll | 00885220 |

- **Health.** Maximum HP is `1.02^(level-1) * (base + (level-1) * growth * 10)`, cut to a whole number (00742DF0). Base, growth, strength, intelligence and maximum satiety are columns of `chargrowdata.txt`.
- **Experience.** The columns for pets in `leveldata.txt` hold the need of each level and the most skill points that a pet can store. The rest carries over after a level. The client stops working on a gain of zero (kind 8 is checked at 00DD4096 to 00DD4106), so none is sent.
- **Slots.** Claw 0, charm 1, saddle 2, scale 3, amulet 4, choker 5, tattoos 6 and 7, books 8 to 13. One place for a book opens at level 30 and then one every 30 levels. Column 58 of an item names the line.
- **Skills.** A model names the first rank of six skills. Bits 0 to 5 of the switches are these, bits 6 to 11 are the books. A rank needs a level of the pet. The `pet2` parameter holds a condition, a value, whom it asks about, and a chance. The help texts in the client explain the conditions. The MP column of a skill is its cost in satiety.
- **Supplies.** `Param5` is 1 for items of fellow pets. The first two requirements are a span of levels of the pet. The client counts 99 percent satiety as full. Its text about half of the values below 30 percent (`UIIT_MSG_COSPETERR_HGP_30LOW`) speaks of the HGP of attack pets.
- **Reply to an evolution.** 00DD62C0 reads kind u8 (00DD62D8), result u8 (00DD62F4), an unused u32 (00DD6359), gold u64 (00DD636B), item slot u8 (00DD637A), scroll slot u8 (00DD6389), scroll u32 (00DD6398) and model u32 (00DD63A7), in this order. The item in the scroll slot takes the first number at offset 0x30 (01065FC0). That is the item number: 01063340 looks the item data up with it. The second goes to 0x34 (01066060), where 30C9 kind 7 also puts the new model of a pet (00DD4787).
- **Evolution.** The potion names one scroll for each line. Item 41199 writes one name with two underscores, and the server reads it as one.

## Guide of the original game

The owner gave a guide from April 2012 (elitepvpers, "The Fellow-Pet System") as the reference on 2027-01-01. It is a player's text, so it gives rules and few numbers.

| Guide | Server |
| --- | --- |
| Three lines, from a scroll or by evolution with a potion. The level stays, the experience starts at 0 | Yes. The client says the same and adds that the name stays |
| A dismissed pet goes back into its scroll. Not in combat and not while the player is dead | Yes, `440D` and `4411` |
| With a cape the pet is dismissed and cannot be called until free PvP is off | Yes, `18B9`. `UIIT_MSG_COSPETERR_UNSUMMON_FREEBATTLE` says so for growth pets, and the client shows it with an attack pet out (00AED4E0), so it holds for both |
| One name, then only after a Naming Scroll | Yes |
| Own experience from hunting, never above the level of the master | Yes |
| From level 10 a death costs experience, never a level | Yes. The amount is a local choice |
| Satiety falls with time and with skills. At 0 no experience | Yes. The pace is a local choice |
| From 70 percent satiety as strong as ten levels higher, up to 30 percent as ten levels lower | Yes, for the combat values and the level in the damage formula. Health stays |
| Water of Life from shops, the enhanced one from monsters | Yes. The chance is a local choice |
| Stones of Resurrection by level, from shops | Yes |
| Unique skills open and grow with the level. Six places for books from monsters and quests | Yes, books from monsters |
| A book only comes out with a Removal Rondo at a stable | No: 1.696 has the window but not the item. A book comes out like gear |
| SP storage and "pick up items" from amulets, berserk from chokers | Yes. The second skill of every amulet in 1.696 takes the stored SP back (`P2SKILL_SPECIAL_SP_GET_A`). None picks up goods |
| Riding needs the saddle of the Item Mall | Yes |

## Rules on the server

- One fellow or attack pet at a time (`18A9`). A pet above the level of its master cannot be called (`18A5`). After a dismissal it rests 30 seconds (`18AC`).
- Every change that touches the bag, gold or skill points of the master commits in one transaction with the pet. Until then nothing changes, and the pet and the bag are locked. A refused request changes nothing.
- A level transfer writes both pets in one transaction. An evolution deletes the attack pet, writes the fellow pet and replaces the scroll in one transaction. The attack pet must rest in its scroll, be alive and not have a higher level than its master. The two pets of a transfer must rest and be alive, and the source must have the higher level.
- Only a saddle from the Item Mall can be ridden, as in the client (00742070 asks for the cash flag, column 7). With the simple saddle of a new pet the mount button does nothing.
- Gear needs the right line, slot and level, and must not be broken. Nobody can change gear while riding.
- A pet attacks monsters outside towns, in sight and near its master, and the players whom its master may attack at that moment. Damage and kills count for the master.
- Skill points on their way to the master are held like those of a guild contribution: a save meanwhile only adds what was gained since. It holds through a loading screen, a disconnect and a commit without an answer.
- A pet in the saddle keeps its skill points (`4417`). If a pet has to disappear for any reason, everybody gets the end of the ride before the pet leaves.
- Nobody mounts it in a dungeon or a copy of a map, as with horses. B0CB has no text for `1879`, so the answer is `E408`, "cannot ride it". On its back the owner is not on a job transport: the distance to the own cart and the ban on picking up goods stay.
- A pet whose row in `character_fellows` is missing counts as damaged. Its scroll stays locked and nothing is overwritten.
- A dead pet leaves the world. Its scroll needs a revival item for fellow pets.
- Level, experience, satiety, health, switches, stored points and gear survive a logout. A pet that was out comes back after a login or teleport, unless its level is above that of its master.

## Rate policy

The normal path uses the packed cooldown and next-skill delay, skill satiety costs, growth rows and level caps. The one-second AI poll is an implementation interval. Combat formulas still use the existing player model where server formulas are unknown. The 30-second rest deadline survives reconnects.

The optional `[game]` setting `fellow-local-rates = true` enables the estimated gear wear below. It is off by default. Hunger over time, evolution and level transfer do not depend on it any more: the guide and the texts of the client describe them. The passive clock counts active time only, retains partial ticks on dismissal and pauses during satiety protection.

## Local choices

- Combat values come from strength, intelligence, level and gear with the formulas of a player. A new pet wears the five pieces that its scroll names in columns 121 to 129. That a scroll means its first gear with them is inferred.
- The pet loses the amount of column 8 of `chargrowdata.txt` (300 of 36000) every five minutes. The meaning of that column is not known. At zero satiety it neither fights nor earns.
- It earns from kills of its master and itself, by their share of the damage, with the rates of the server. Its level stops at the level of its master. There it still stores skill points. The window shows them when it opens the next time, because the message for them needs a gain in experience.
- It uses a skill by itself when the switch is on, the condition holds, the chance hits and the skill is ready. Buffs and heals come first, then the attack of the highest rank, then the default attack. It checks buffs once per second. Cast duration and next delay determine the pause.
- `apru` raises the attack of the master in percent. The points of `apau` are added to the attack.
- The protective line takes a part of the damage of its master for a number of hits, as `lkdr` says. Other pets take a direct hit of a monster that they fight, like attack pets.
- **PvP.** With a cape on there is no fellow pet. Heals and attack buffs for the master, and the damage that a protective pet takes, work in guild wars, arenas and the other fights between players. The pet strikes a player exactly when its master may ([free PvP](free-pvp.md)): not in a town, not a member of the own team, not somebody hidden. Its area skills spare the party. When the fight ends, the pet stops at once. It does not attack transports in the job robbery. That the client sends the ordinary order `70C5` with a player as the target was not seen. A pet that dies this way gives nobody experience, loot or a kill.
- An attack of a fellow pet ends the stealth or invisibility of its master, like the master's own attack. Its heals and buffs do not. The attack of an attack pet does not either, as before.
- Only charms, scales and tattoos have durability in the client data. A tattoo loses one point after 100 hits given, a charm or scale after 100 hits taken, like the gear of a player. A smith repairs one worn piece at the price of player gear.
- The five pieces of a new pet are worth nothing at an NPC: their sell price (column 31) is 0. No NPC in the client data sells the scrolls. So a scroll is no source of gold, and the pieces need no mark.
- Evolution and level transfer cost only their item and always succeed. The evolved pet keeps name and level and starts without experience. After a transfer the source has level 1.
- A death by a monster from level 10 costs `death-experience-loss` percent (2) of the need of the level, as for a player, but no more than the pet has. Players do not cost experience. A revival gives full health.
- Enhanced Water of Life drops in the field with 2 percent, one piece, in the tier of the monster ([fellow.ron](../../configs/loot/fellow.ron)). Nothing drops above level 140.
- Stored skill points go to the master through the skill of the amulet. `3426` tells the amount and sets the number in the window to 0. The pet stays where it is.
- Buffs, bad states and cooldowns of a pet are not stored.

## Not built

- **Removing a book (7425).** The client has texts for a "Removal Rondo" that deletes a learned skill for gold, but no such item exists in its data, so every request answers `4418`. Nothing is missing for players: a book can be taken out of its place like gear.
- **Skills of sockets** and the condition `mdie`. The nine skills `P2SKILL_SOCKET_*` (33796 to 33804) are the only ones with it: three raise a dead master, the others help and heal. No item and no pet links to them and their name is "Test Pet 2 Item Skill", so no player can reach them.
- **Knockback and knockdown.** No skill of a pet (33461 to 33920) has a parameter for it in the client data, so there is nothing to build.

## Test in the official client

1. Buy or create a fellow pet scroll and use it. Check the window, its values and the five pieces of gear. A second player should see the pet, also after walking up later.
2. Attack a monster with the button and with a skill from the pet window. Check experience, satiety and the pause of the skill.
3. Switch one skill off and on. Log out and in. The switch must stay.
4. Put on another claw and take it off. Try one above the level of the pet and one of another line.
5. Dismiss the pet and call it at once. The client should show the text about the pause. Try again after 30 seconds.
6. Use a satiety potion and an HP potion. Let the pet die, use the scroll, then the revival item.
7. Mount the pet with its saddle and ride. The second player should see it, also one who comes later. Try to use the recall skill of step 11 while riding: the client should refuse. Try to mount it in a cave or the Forgotten World.
8. Fight until a charm, scale or tattoo loses durability, then repair it at a smith from the window of the pet. For a piece marked **Repair invalid**, expect the same refusal as in the bag (`B547` failure `0003` for worn gear). The piece keeps its wear and magic options and the owner keeps the gold, including at levels where repairs are free.
9. Use an evolution potion on a resting attack pet. Move a level between two resting fellow pets.
10. Put on a PvP cape with a pet out. It must go, and its scroll must be refused until the cape is off.
11. Wear an amulet that stores skill points, kill monsters and use its recall skill. Compare the skill points of the character before and after, also after a login.
