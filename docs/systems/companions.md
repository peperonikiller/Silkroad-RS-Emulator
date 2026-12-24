# Companions: pickup pets, transports and attack pets

Switch: `companions` under `[game.systems]`, on by default. Migrations: `20261227000003_companions.sql`, `20261227000006_pet_growth.sql` and `20261229000004_pet_health.sql`. Code: `silkroad-agent/src/game/companions/` and `crates/silkroad-protocol/src/companions.rs`.

A second switch, `pet_extras`, holds everything about the health of attack pets: monsters that hurt them, states, death, kits, cures and revival. It has no effect without `companions`.

A player can summon and dismiss a pickup pet, name it, use its bag, send it to collect drops and extend its time. A player in a job outfit can lead a transport and trade goods with it. That part also needs the `jobs` switch. Attack pets fight monsters, earn experience and need food. Fellow pets are not built. Riding horses are described in [riding-horses.md](../riding-horses.md).

## With the switch off

With `pet_extras` off no monster hurts a pet, and kits, cures and revival items are refused as before. A pet that died earlier stays dead until the switch is on again, because only the item can bring it back.

With `companions` off:

Pet scrolls are refused and no pet request gets an answer. A used scroll still cannot be dropped, sold or traded. Its pet and bag wait in the database.

Horses do not depend on this switch. `game/mounts.rs` answers for them and for their movement. It never answers an order for a pet.

Nothing here has been tried with the official client yet.

## Messages

"Read" means read from the client's own code.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 704C | request | Pet scroll: slot u8, type u32. Time extension adds the slot of the scroll, u8 | Read | 00885220 |
| B04C | reply | Existing reply. A count of 1 keeps the scroll | Read | existing |
| 3040 | update | Kind 0, slot u8, flags u16 `8200`, seconds u32, state u8 (1 unused, 2 summoned, 3 dismissed). Flag `0200` announces the seconds and `8000` the state. A pet without a time sends `8000` only | Read | 00DC34C0 |
| 30C8 | update | Pet u32, model u32, HP u32, max HP u32, settings u32, name, bag size u8, bag, u32, scroll slot u8 | Read. The late u32 is stored by the client with no use found. We send the owner | 00DD4840, 00AD2FE0 |
| 30C9 | update | Pet u32, kind u8. 1 closes the window. 5 is followed by the new name | Read | 00DD3CD0 |
| 3015 | update | Existing spawn. A pet has name, owner name, owner job u8, owner u32 and an event u8. Event 1 plays the summon effect | Read | spawn codec tests |
| 7116 / B116 | request, reply | Dismiss a pickup or attack pet: pet u32. Reply 1, or 2 and reason u16 | Read | 00D3CD70, 00DD3C10 |
| 70C6 / B0C6 | request, reply | Dismiss a horse or a transport: pet u32. Reply 1, or 2 and reason u16. The pet window sends it for the pet kinds 1 and 2 and asks first when there is cargo | Read | 00AC7D54, 00D3E1F0, 0087BED2, 00DD78F0 |
| 7117 / B117 | request, reply | Pet u32, name. Reply 1, or 2 and reason u16 | Read | 00E587D0, 00DD3C70 |
| 7420 / B420 | request, reply | Pet u32, kind u8, settings u32. Reply 1 and the same fields, or 2 and reason u16 | Read. The bits belong to the client's pickup window. The server stores them and does not interpret them | 00D3D790, 00DD48B0 |
| 7034 / B034 | request, reply | `10` move inside the pet, `12` drop, `1A` pet to bag, `1B` bag to pet. The reply repeats the request | Read | 00DAC660 |
| B034 `11` | update | Pet u32, slot u8, the item with its final count | Read | 00DAC660 |
| B034 `1C` | update | Pet u32, item for the owner. Used for gold | Read | 00DAC660 |
| 70C5 operation 8 | request | Pet u32, 8, drop u32 | Read | 0075D5D0 |
| B0C5 operation 8 | reply | 1, 8, pet u32, drop u32. Or 2, 8, reason u16, pet u32, drop u32 | Read | 00D998C0, 0075C310 |

The client stops on a B0C5 reason that it does not list. The server sends only 1, 3, `1812`, `1813`, `1839` and `18B4`. An attack order is refused with a skill error instead.

The replies to dismissing, naming and settings share one error list (group 0x0C in 00CD6ED0). `440E` means that a name cannot be used. `1803` and `181E` are not in that list, so the client shows no text and goes on. The list for item use (00CDE110) has a text for every code sent there except `1803`.

The failure form of B0C5 always contains the vehicle ID. The riding code left it out when the reason was zero. That short reply is fixed here.

Transports add these:

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 3015 | update | A transport has owner name, owner job u8, a state u8, owner u32 and the event u8. We send state 0 | Read | 00754C80, spawn codec tests |
| 30C8 | update | Pet u32, model u32, HP u32, max HP u32, bag size u8, bag, u32. No settings, name or scroll slot | Read | 00DD4840 |
| 7034 `13` | request | Buy goods: pet u32, tab u8, shop slot u8, count u16, NPC u32 | Read | 00DAC660 |
| B034 `13` | reply | Pet u32, tab u8, shop slot u8, count u16, number of slots u8, the slots, then one rent record for each slot | Read. The client writes the count into the slot, so it is the final count | 01063120 |
| 7034 `14` | request | Sell goods: pet u32, slot u8, count u16, NPC u32 | Read | 00DAC660 |
| B034 `14` | reply | The request and one u8, the place in the buyback list | Read. The client uses the last byte only for ordinary sales. We send 0 | 00DAC660, 00D9C7A0 |

Goods in an item record carry the name of the player who bought them. We send the name of the owner.

Attack pets add these:

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 3015 | update | An attack pet has name, owner name, owner job u8, a state u8, owner u32 and the event u8. We send state 0 | Read | 00754C80, spawn codec tests |
| 30C8 | update | After max HP: experience u64, level u8, hunger u32. Then settings, name, bag size u8, u32 and scroll slot u8. The slot must be at least 17 | Read | 00754ED0, 00754F9C, 00754CF0, 00755255 |
| 30C9 kind 3 | update | Pet u32, 3, gain i64, source u32. The client adds it and raises the level itself. A gain of zero stops the client, so it is never sent | Read | 00755440, 00754660 |
| 30C9 kind 4 | update | Pet u32, 4, hunger u32. 10000 is full and 0 is starving | Read. The meaning follows from the food check | 00755860, 00885220 |
| 30C9 kind 7 | update | Pet u32, 7, model u32. The table of the client starts at kind 1 | Read | 00DD45E0, 00D8E9F0 |
| 70C5 operation 2 | request | Pet u32, 2, target u32 | Read | 00AC7440, 00880030, 00DCF190 |
| 70C5 operation 9 | request | Pet u32, 9. Come back | Read. The meaning is inferred: the client clears the target of the pet | 00AC7440 |
| B0C5 operation 2 | reply | 2, 2, reason u16, pet u32. The reason is a skill error. Success needs no answer | Read | 00D998C0 |
| B070 | update | The existing attack message with the pet as attacker | Read. The client treats its own pet as an attacker there | 00DCF190 |
| 7420 kind 1 | request, reply | Command settings of the pet. The client itself uses bit 0 to attack along with its owner | Read | 00AC7440, 00DD48B0 |
| 704C | request | Food: slot u8, type u32, pet u32 | Read | 00885220 |

Kits, cures, death and revival add these:

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 704C | request | HP kit (item type 3.3.1.4) or cure (3.3.2.7): slot u8, type u32, pet u32. The client names the selected companion for a kit and the attack pet for a cure, or else the transport | Read | 00885220 |
| 704C | request | Revival (3.3.1.6): slot u8, type u32, slot of the scroll u8. The client sends it only for a scroll in state 4 | Read | 00885220 |
| B04C | reply | The existing reply. `187A` cannot be used now, `185B` too soon, `18A4` the pet of the scroll is dead | Read. Which of them the original server uses in each case is inferred from the texts | 00CDE110 |
| 3057 | update | Entity u32, source u16, mask u8. Bit 1: HP u32. Bit 4: states u32, then one level u8 for each set bit of `017FEFC0` (`009E0C60`). Bits 0 to 5, 12 and 23 have no level. The reader also updates the window of a companion | Read | 00DD4E00 |
| B070 | update | The existing attack message, from the monster to the pet | Layout known. That the client plays it well with a pet as the target is inferred | existing |
| 30BF | update | Entity u32, 0, 2. The pet is dead | Read. It works for every known entity | 00DDA3E0 |
| 3040 | update | State 4, dead | Read | 00DC34C0 |

## Rules

- A scroll gets a random number on its first use. The number is saved in the item's variance column, and the pet and its bag are saved under that number.
- A used scroll cannot be dropped, sold, stored or traded. This also holds while the switch is off. Mail and gift storage only hand out new items. **Every new system that moves items out of a bag must call `companions::is_used_scroll`.**
- A pet carries no quest items and no companion scrolls. This includes exchanging one into the pet's bag.
- A player whose status blocks actions, for example a stunned one, cannot summon.
- A player has one pet of each kind in the world. It leaves on logout and returns when the player uses the scroll again. It follows through a teleport and gets a new world ID.
- Pickup pets cannot be hurt. If the owner of a pet dies it stays, but all bag and pickup requests are refused until the owner is alive.
- Moving an item between the bags is one transaction. Both bags are locked until it is stored. A rejected change leaves both as they were. If the answer of the database is lost, both stay locked and the player is disconnected.
- A dropped item appears only after the change is stored, even if the player left in the meantime.
- Pickup follows the same rules as by hand: owner, party share, quest item and room. A party share of the pet's owner goes into the pet. The share of another member goes into that member's own bag. Gold goes to the owner.
- A pet's time starts at the first summon and runs in real time. The pet leaves when it ends. If its bag still holds items it can be summoned again, but only to take them out.
- If the pets of a character cannot be loaded, the character still joins and every used scroll is refused. Then nothing tells a used scroll from a new one.
- A scroll can hold a number that never belonged to a pet of its character. Such a scroll counts as unused, and its first use replaces the number and makes an empty pet. Until then it still cannot be sold or traded. If the pet exists but its data cannot be read, the scroll stays locked with `1803`.

## Rules for transports

- The scrolls 43087 to 43101 and the goods 43102 to 43126 are in the shop lists of the trade merchants. The client places none of these merchants, so the server does, see [jobs](jobs.md). Older transport scrolls of another item type stay unhandled.
- A player needs the outfit of a hunter or thief. A thief cannot summon in a town. The level on a scroll is a job level (requirement type 6, used by these scrolls only). The donkey, the lizard and the behemoth have none. The job level grows with sold goods, see [jobs](jobs.md).
- One transport at a time. It walks behind its owner. Riding it is refused.
- Goods exist only in a transport. The merchant must sell goods to buy any. The price comes from the shop list of the server, the outfit is checked again, and goods, wallet and answer belong to one transaction.
- Goods can be moved and split inside the transport. They cannot be taken out, dropped, stored or exchanged. They fall to the ground only when the transport is destroyed.
- The outfit cannot be changed while a transport is out. If it is gone for another reason, the transport leaves.
- Return scrolls, reverse scrolls and gates are refused while a transport is out or while any stored transport carries goods. Stored goods hold nobody back who has no job, or while the switch `jobs` is off. A return after death is allowed, and the transport follows.
- A return scroll or recall that is still counting down ends when a transport appears.
- A guild recall is refused with a transport or stored goods.
- Stalls, trades, consignment, chest and guild storage refuse goods. Letters and gifts only hand out new items.
- Leaving the job is refused while a transport is out or holds goods, see [jobs](jobs.md). Goods are lost only with a destroyed transport. On the death of the owner the transport stays. After dismissal or logout the goods wait in the scroll. A transport does not expire.
- Only the robbery between jobs can hurt a transport, see [jobs](jobs.md). With `job_robbery = false` nothing can. Then thieves trade at the normal merchants.
- A kit heals a transport that was hit. At full health it is refused with `187A`. States never stay on a transport, so there is nothing to cure. It starts with full health each time it is called.

## Rules for attack pets

- The scroll names a model of level 1. Every level is the next model of the same family, up to 140, with its own HP and skill. A new level therefore shows the pet again with a new world ID.
- The pet attacks only monsters, also when its owner fights in free PvP. It hunts near the owner, in sight of the owner, outside towns. The owner must be alive. Every hit also passes `hostile_action_allowed`, with the owner as the attacker. In addition the damage code drops any hit of a pet on a player.
- A hit applies no states and no knockdown.
- A hit uses the damage code of a common monster of the pet's level, with the pet's own skill and pause. The imbue, the weapon and the current action of the owner are not touched.
- Damage and threat belong to the owner, so kills, drops, quests and experience count as if the owner had struck.
- The pet earns its own experience for its part of the damage. The owner loses nothing by it.
- Experience and hunger wait while another change of the pet is being stored.
- A starving pet does not fight. The client blocks this too.

## Rules for health, death and revival

These need the switch `pet_extras`.

- Only the monster that an attack pet fights can hurt it. Players and their pets never can, so nothing here goes around `hostile_action_allowed`.
- The monster turns to the pet while all of this is true: its target is the owner, the pet did more than half of the damage that counts for the owner, and the pet stands within the monster's own reach. Otherwise it fights as always. While it faces the pet it does not hit the owner.
- A hit uses the damage code of the monster against a common monster of the pet's level. The skill of the monster can put states on the pet. Burn and poison hurt it, a stunned pet does nothing, a bound one does not walk.
- States end with death, dismissal, teleport and logout.
- A pet at 0 HP is dead. Everybody sees it fall. After 5 seconds it is gone and its scroll is in state 4. It loses no experience, no level and no hunger. It gets nothing for a monster that it had not finished.
- A dead pet cannot be summoned. The revival item returns it to its scroll with full health, and then it can be summoned.
- A kit gives its points and its percent of the full health. It is refused at full health and for a dead pet. As for players, a zombie state turns it into harm.
- A cure ends freezing, frostbite, burn, shock, poison and zombie if the level of the state is not above the points of the item (36 or 68). If it would end nothing it is refused.
- The item and the pet are one transaction. The bag stays locked until it is stored. The gain counts from the health at that moment. If the pet died meanwhile the kit is spent and the pet stays dead. The body waits for the answer.
- If the database rejects the change nothing is spent. If its answer is lost, everything stays locked and the player is disconnected.
- Health is stored on death, dismissal, teleport and logout, with the first wound of a healthy pet, and after that at most every 5 seconds. A crash can therefore lose the wounds of the last 5 seconds, but a hurt pet never comes back healthy and a dead one never alive.
- While a kit is on its way nothing else writes the health. At a logout the last write waits for the answer: with the gain if the kit was stored, without it if the kit was rejected. If the answer is lost, the health in the database stays as it is, because it fits the bag there. A pet that died is stored as dead in every case.
- Kits and revival items of fellow pets (`Param5` is 1) stay refused.

## Local choices

| Rule | Value |
| --- | --- |
| Longest time a pet can have | 365 days |
| Name | 1 to 12 ASCII letters and digits |
| Follow distance | Starts at 50 units and stops at 20 |
| Left behind | More than 700 units. The pet appears again beside its owner |
| Pickup | The drop is within 500 units of the pet and the owner. 500 is the client's own search range. The pet gives up after 10 seconds |
| Path | A straight line. Pets do not avoid walls |
| Party share of an item to its owner | Into the pet's bag |
| Lifetime of a transport | None. The scroll data says 4320 minutes, and no message tells the client about it |
| Distance in a goods trade | The transport within 200 units of its owner |
| Reach of an attack pet | It accepts a target within 500 units of its owner and gives up at 700 |
| Pause between hits | The longest of swing, cooldown and delay in the skill data, at least 1 second |
| Experience of a pet | The player formula at the level of the pet, for its part of the damage, without the bonus for strong monsters |
| Highest level of a pet | The `max-level` of the server |
| Hunger | 20 of 10000 every minute while the pet is out. Food gives its value as percent of a full stomach |
| When a monster turns to a pet | More than half of the owner's damage came from the pet. The original rule is not known |
| Strength of a revived pet | Full health. The item data has no numbers |
| Recovery without items | None. Only kits and a new level restore health |
| Cost of a death | The revival item only. The client has a text for lost pet experience, but no amount |
| Body of a dead pet | 5 seconds |
| Pause between two items of one kind | 1 second |
| Strength of a cure | It ends states up to a level equal to its points |
| Dismissal during a fight | Allowed. The client has a text (`18A7`) that the original may have refused it |
| Price of goods | 10000 to buy and 5000 to sell, everywhere. Both come from the item data. A trade therefore only costs gold until price rules exist |
| Count in one purchase | One stack, into one slot |

## Not built

| ID | What is missing |
| --- | --- |
| 7421, 7425, 7427, 7547 | These belong to fellow pets. See below |
| 725A | Empty request. The pet window sends it to dismiss a companion of kind 5 (00AC7FB8). No system here creates such a companion, so it is never sent |
| 70C7 | NPC u32, then u8 3. Button 1 of the companion status window (`IFCOSStatus`) sends it (00AD8670, 00AD7DA0). B0C7 is 1 and a u8 that the client ignores, or 2 and a u16 (00DD4B60). The client has texts for an NPC that heals, cures or buys a transport, but nothing ties one of them to this request. So neither the service nor its price is known |
| 70C0 | NPC u32. B0C0 is 1, or 2 and a u16. REA finds no caller of the sender 00893BD0, so it is never sent |
| 715F | Not a pet request, see below |
| 758A, 758B, 7591 | Not pet requests either, see [item-exchange](item-exchange.md) |
| 30E3 | It may carry changing prices of goods. It is not read, so prices are fixed |

### 715F

It uses an item from a separate item list by its item ID, without a slot in the bag (00B7F3C0, 0088B790). The senders are the macro for the berserk potion (006DBBD0), a question with the choices of a reverse scroll (0087B9C0) and two more (00A6DBE0, 00A7FB80). Layout: item u32, a second u32, and for some items a kind u8 with more data. Kind 8 adds u32, u8 1, u32, u32. Kind 9 adds a u8. B15F (00DF9E80) is 1, u32, item u32, or 2 and a u16 that the client shows as a failed item use. The success removes the item from that list. The server has no such list and never sends one, so the request cannot come.

### Fellow pets

**What they are (kind 9).** A fellow is a pet that fights with skills of its own and wears equipment. That it can be ridden is inferred from its saddle items. Its scrolls are of type 3.2.1.3, the models are `COS_PET2_...` with type 1.2.3.9, in three lines: aggressive, defensive and buffs. The first message is read now (00742620): the common start, HP u32, second value u32, experience u64, level u8, satiety u32, a u16, a u32, learned skills as 30 bits (u32), settings u32, name, bag size, bag count and items, owner u32, a u8 and the scroll slot u8. Three things are missing. The meaning of the u16, the u32 and the last u8 is not known. The client also expects fourteen combat values for the pet in 30CA (007430B0), and the rules that make them from level, item set and skills exist only on the original server. The same is true for the cost and effect of each skill. A fellow without them would show wrong values, so its scrolls are refused and its requests stay unhandled.

The layouts, all read in the client:

| ID | Layout | Reply | What is missing |
| --- | --- | --- | --- |
| 7421 | Pet u32, skill u32, on u8 (00E56D40). Switches the automatic use of a skill | B421 (00DD69B0): 1, pet u32, skill u32, on u8. Or 2, u16. The client stops if the pet is not a fellow | Effects, cost and targets of the skills |
| 7425 | Pet u32, a u32, item slot u8, place of the skill u8 (00E5D5B0). Removes a skill with an item and gold | B425 (00DD6930): 1, or else u16 | The meaning of the second u32, and the gold |
| 7427 kind 1 | Pet u32, 1, slot u8, slot u8, choice u8 (00E5BC10). Evolution | B427 (00DD62C0): kind u8, step u8. Step 2 for kind 1: u32, gold u64, slot u8, slot u8, model u32, u32. Step 3: u16 | Gold, chances and which model results |
| 7427 kind 2 | Pet u32, 2, three slots u8 (00E5EFA0). Level transfer between two scrolls | Step 2 for kind 2: u32, gold u64, level u8, three slots u8 | Gold and how much of the level is lost |
| 7547 | NPC u32, the pet u32 of the window, item place u32 (00884D20). Repairs fellow equipment | B547 (00DDA240): 2 and a u16. Success reads nothing | Equipment slots of a fellow and their record |

The equipment slots 8 to 13 of a fellow can give six more skills beside its own six. Their order in the 30 skill bits was read, their effects were not.

An expired scroll with an empty bag cannot be thrown away. It takes a slot until its time is extended.

The game data contains 69 pickup pet scrolls. Six of them, items 35579 to 35584, name a pet that the character data does not contain. They are refused and kept.

## Test with the official client

1. Apply the migration and restart the agent. Give a character a pickup pet scroll, a time extension and some potions.
2. Use the scroll. The pet appears, follows, and its window opens. A second player sees it too.
3. Name the pet. Change the pickup options and close the window. Dismiss, summon again and check both.
4. Move a stack into the pet, split it there, take it back and drop one item from the pet.
5. Kill monsters alone and in a party with item sharing. Check items, gold and a drop that belongs to someone else.
6. Teleport with the pet out. Log out with items in it, log in and summon it.
7. Try to sell, drop, store and trade the used scroll. All must fail.
8. Use the time extension on the scroll while the pet is out and while it is away.

For transports the switch `jobs` must be on too, which is the default:

1. Buy a donkey scroll from a trade merchant. Check that the client shows it correctly before a new login. This is the least certain step.
2. Wear a hunter outfit and use the scroll. The transport appears and follows. A second player sees the alias.
3. Buy 5 goods, then 10 of the same kind. The slot shows 15 and the gold is right. Split the stack.
4. Try a return scroll, a gate and taking off the outfit. All must fail.
5. Dismiss the transport and try the return scroll again. It must still fail.
6. Walk to another trade merchant, summon and sell. Log in again and compare goods and gold.

For attack pets:

1. Use the flute at level 5 or higher. The window shows level 1, no experience and a full stomach.
2. Select a monster and order an attack. Check the animation, the damage numbers and that the monster fights the owner.
3. Kill it with the pet. The experience of owner and pet both grow. Go on until the pet reaches level 2. It disappears and comes back with the new level.
4. Order the pet back during a fight. Order an attack on another player and in a town. Both must fail.
5. Wait some minutes, feed it, then log in again and compare level, experience and hunger.

For health, death and revival, with an attack pet of a low level, some kits (2143), a cure (9226) and Grass of life (7552):

1. Let the pet attack a monster of its level alone. The monster turns to it. Check the animation, the numbers and the health bar in the pet window.
2. Use a kit at full health, then after a hit. The first fails with a text, the second heals. Compare the count in the bag.
3. Fight a monster that burns or poisons. Check the icon in the pet window, then use the cure.
4. Order an attack on a strong monster and let the pet die. It falls, disappears after 5 seconds, and the scroll shows it as dead. This is the least certain step.
5. Use the scroll. It must fail. Log in again and try once more.
6. Use Grass of life on the scroll, then summon the pet. Its health is full and its level and experience are the same.
7. Teleport and log out with a wounded pet. The health must stay.
