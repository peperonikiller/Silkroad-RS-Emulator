# Companions: pickup pets, transports and attack pets

Switch: `companions` under `[game.systems]`, on by default. Migrations: `20261227000003_companions.sql`, `20261227000006_pet_growth.sql` and `20261227000019_pet_health.sql`. Code: `silkroad-agent/src/game/companions/` and `crates/silkroad-protocol/src/companions.rs`.

Health, death, food, HP kits and revival of attack pets belong to `companions`. A second switch, `pet_extras`, adds the states that a monster's hit can leave on a pet, the cures for them, and kits for transports. It has no effect without `companions`.

A player can summon and dismiss a pickup pet, name it, use its bag, send it to collect drops and extend its time. A player in a job outfit can lead a transport and trade goods with it. That part also needs the `jobs` switch. Attack pets fight monsters, earn experience, eat, take damage and can be revived. Fellow pets are not built. Riding horses are described in [riding-horses.md](../riding-horses.md).

## With the switch off

With `pet_extras` off a hit leaves no state on a pet. Cures and kits for transports are refused.

With `companions` off:

Pet scrolls are refused and no pet request gets an answer. A used scroll still cannot be dropped, sold or traded. Its pet and bag wait in the database.

Horses do not depend on this switch. `game/mounts.rs` answers for them and for their movement. It never answers an order for a pet.

Live 1.696 sessions on the local server created the Grey Wolf and Monkey and saved changes to wolf hunger and XP. Isolated tests cover owner kills with and without a direct pet hit.

## Messages

"Read" means read from the client's own code.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 704C | request | Pet scroll: slot u8, packed item word u32. The low nibble holds flags. Compare the four type fields and echo the entire word. Time extension adds the slot of the scroll, u8 | Read | 00885220 |
| B04C | reply | Existing reply. A count of 1 keeps the scroll | Read | existing |
| 3040 | update | Kind 0, slot u8, flags u16 `8200`, seconds u32, state u8 (1 unused, 2 summoned, 3 dismissed, 4 dead). Flag `0200` announces the seconds and `8000` the state. A pet without a time sends `8000` only | Read | 00DC34C0 |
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
| 30E3 | server | Count u8 followed by that many pairs of item ID u32 and gold per unit u32, little endian | Replaces matching prices in the client cache | 00DC3430, 00CCC3A0 |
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
| 704C | request | Food or HP recovery, slot u8, type u32, pet u32. Revival uses the dead scroll slot u8 instead of the pet ID | Read | 00885220 |
| B070, 3057, 30BF | update | Monster hit, current pet HP, then death at zero HP. The owner receives 30C9 removal and the 3040 dead state | Local sequence using existing messages | See combat and world codecs |

## Automatic pickup in 1.696

The client selects the drop. Its 3013 reader saves the account ID (009F6770 and 009F4FD0). The drop reader keeps the owner ID (00D38280), which the filter compares with the local account (0075BA40). For a reserved pile the server sends the eligible viewer their own ID and everyone else a reserved sentinel. Public piles have no owner. The server checks eligibility again on collection.

00754F9C reads auto pickup (0x80) and public pickup (0x40). New pickup pets start with auto pickup on. Existing masks survive the update. 0075D060 chooses a nearby eligible drop using the category exclusions and 0075D5D0 sends operation 8. Use 7420 kind 2 to change options. Check B420 before showing them as saved.

More about kits, cures and states:

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 704C | request | HP kit (item type 3.3.1.4) or cure (3.3.2.7): slot u8, type u32, pet u32. The client names the selected companion for a kit and the attack pet for a cure, or else the transport | Read | 00885220 |
| B04C | reply | The existing reply. `187A` cannot be used now, `18A4` the pet of the scroll is dead | Read. Which of them the original server uses in each case is inferred from the texts | 00CDE110 |
| 3057 | update | Entity u32, source u16, mask u8. Bit 1: HP u32. Bit 4: states u32, then one level u8 for each set bit of `017FEFC0` (`009E0C60`). Bits 0 to 5, 12 and 23 have no level. The reader also updates the window of a companion | Read | 00DD4E00 |
| 30BF | update | Entity u32, 0, 2. The pet is dead | Read. It works for every known entity | 00DDA3E0 |
| 3040 | update | State 4, dead | Read | 00DC34C0 |

## Rules

- A scroll gets a random number on its first use. The number is saved in the item's variance column, and the pet and its bag are saved under that number.
- A used scroll cannot be dropped, stored or traded. The only [NPC sale](../npc-merchants.md#zero-gold-sales-and-protected-items) allowed is a final sale of a used, dismissed pickup or attack pet with an empty bag while companions are enabled. Mail and gift storage only hand out new items. **Every new system that moves items out of a bag must call `companions::is_used_scroll`.**
- A pet carries no quest items and no companion scrolls. This includes exchanging one into the pet's bag.
- A player whose status blocks actions, for example a stunned one, cannot summon.
- A player has one pet of each kind in the world. It leaves on logout and returns when the player uses the scroll again. It follows through a teleport and gets a new world ID.
- If a pet owner dies, the pet stays. Bag and pickup requests are refused until the owner is alive. Pickup pets cannot be hurt.
- Moving an item between the bags is one transaction. Both bags are locked until it is stored. A rejected change leaves both as they were. If the answer of the database is lost, both stay locked and the player is disconnected.
- A dropped item appears only after the change is stored, even if the player left in the meantime.
- Pickup follows the same rules as by hand: owner, party share, quest item and room. A party share of the pet's owner goes into the pet. The share of another member goes into that member's own bag. Gold goes to the owner.
- A pet's time starts at the first summon and runs in real time. The pet leaves when it ends. If its bag still holds items it can be summoned again, but only to take them out.
- If the pets of a character cannot be loaded, the character still joins and every used scroll is refused. Then nothing tells a used scroll from a new one.
- A scroll can hold a number that never belonged to a pet of its character. Such a scroll counts as unused, and its first use replaces the number and makes an empty pet. Until then it still cannot be sold or traded. If the pet exists but its data cannot be read, the scroll stays locked with `1803`.

## Rules for transports

- The scrolls 43087 to 43101 and the active goods 43102 to 43113 and 43115 to 43126 are in the shop lists of the trade merchants. Use `.jobshops on` in local All chat to map existing NPCs to their legacy specialty catalogs, see [jobs](jobs.md). Older transport scrolls of another item type stay unhandled.
- A player needs the outfit of a hunter or thief. A thief cannot summon in a town. The level on a scroll is a job level (requirement type 6, used by these scrolls only). The donkey, the lizard and the behemoth have none. The job level grows with sold goods, see [jobs](jobs.md).
- One transport at a time. With riding-horses enabled, the owner can board a live transport within 5 m (local rule). It uses its own speed and keeps its world ID, health and cargo. Dismount before releasing it. While unmounted it follows its owner. For an observer crossing the visibility boundary, unlink the rider before either despawn. On re-entry send both spawns before linking the rider. Test both directions with the observer stationary.
- Goods exist only in a transport. The merchant must sell goods to buy any. The price comes from the shop list of the server, the outfit is checked again, and goods, wallet and answer belong to one transaction.
- Goods can be moved and split inside the transport. They cannot be taken out, dropped, stored or exchanged. They fall to the ground only when the transport is destroyed.
- The outfit cannot be changed while a transport is out. If it is gone for another reason, the transport leaves.
- Return scrolls, reverse scrolls and the gates of towns are refused while a transport is out or while any stored transport carries goods. Stored goods hold nobody back who has no job, or while the switch `jobs` is off. A return after death is allowed, and the transport follows. So does a ferry, an airship or a tunnel, see [caves](caves.md#why-a-building-refuses).
- A return scroll or recall that is still counting down ends when a transport appears.
- A guild recall is refused with a transport or stored goods.
- Stalls, trades, consignment, chest and guild storage refuse goods. Letters and gifts only hand out new items.
- Leaving the job is refused while a transport is out or holds goods, see [jobs](jobs.md). Goods are lost only with a destroyed transport. On the death of the owner the transport stays. After dismissal or logout the goods wait in the scroll. A transport does not expire.
- Only the robbery between jobs can hurt a transport, see [jobs](jobs.md). With `job_robbery = false` nothing can. Then thieves trade at the normal merchants.
- With `pet_extras` on a kit heals a transport that was hit. At full health it is refused with `187A`. States never stay on a transport, so there is nothing to cure. It starts with full health each time it is called.

## Specialty prices

REA and Ghidra identified the same x86 1.696 executable (SHA-256 prefix 52118aaf07587785).
The handler at 00DC3430 updates a map by item ID through 00CCC3A0. Lookup at 00CC8DF0
checks for specialty goods and uses the item resale field at +A8 on a miss. The item
parser at 0072D940 reads that field after the purchase price and four cost fields.
The sale dialog at 00CA5490 applies 00D1E3F0 to the unit quote, then multiplies by
the selected count. It subtracts purchase cost times count to display the difference.
For an effective tax rate r the sale adjustment subtracts trunc(float32(price) *
(float32(r) / 100)) per unit. The current fortress catalog assigns zero tax to
these shops. The client never sends an amount of gold with a cargo sale.

### Buying in the 1.696 client

With a trade animal summoned, Ctrl + left-click a specialty good in the shop.
The 00C893D0 path passes shop 0x0F and transport bag 0x7A to 00881020.
In this executable 0087FE90 clears the request field at +0x24. The buy
branch at 00882DE2 leaves it clear, and 008767A8 serializes it before the
shop fields. This is a static trace. Confirm the live request on a retest.

Only for 7034/13, a zero ID selects the sender's visible, intact trade
animal. A nonzero ID must still match the sender's animal. Normal shop,
outfit, distance, stock, payment and capacity checks apply. On success
B034/13 has the animal's actual world ID and the slot's new total. An
ordinary bag purchase cannot load goods. Sales still require an explicit ID.

### Selling in the 1.696 client

Dropping a transport item on the shop triggers UIIT_MSG_COSPETERR_CANT_TRADE_SHOP
locally (00CC5FF0 and 00CC9A70 check slot parent 0x7A). A warning here does
not imply a rejected server request.

For a quick sale, keep both the shop and the transport bag open. Hold Ctrl and
left-click the stack in the transport bag. Expect an immediate full-stack sale.
00C893D0 checks GetKeyState(VK_CONTROL), the open-shop flag (0088C830), slot
parent 0x7A and the open cargo inventory. At 00C8A79B it calls 00881020 with
source 0x7A, slot page * 28 + index, destination 0x0F and the stack count.
That branch requires a transport (kind 2) and emits 7034 operation 0x14.
The quick path does not call the single-item price dialog. Its entry point
00AD1060 calls 00CA5490 but no active caller of 00AD1060 was found.

Transport control 35 is labeled Sell All. 00ACFFB0 requests confirmation and
00AD0660 starts 00AD1D50, which sells one occupied slot at a time and continues
after the reply at 00DB1CCB. The installed resource gives the control a zero-size
rectangle. Visibility in this build is unconfirmed. Avoid using it to preview a price.

### Local estimates

The server chooses the destination from the validated NPC and outfit. After successful
shop dialogue it sends all 28 item quotes, including local goods, to overwrite old
prices. Checkout uses the same table. No dynamic stock, time adjustments or new taxes.
These estimates are local balance choices, pending an official server reference.
Use the [SROCodex trade-run rules](https://srocodex.com/guide/tutorials/trade-run)
for listed routes that have an identifiable origin and destination. Apply the
1.88, 3.02 and 4.53 ratios to the installed 10,000-gold item base, assuming
symmetric routes. The other estimates still use the [Tianlu guide](https://tianlusro.com/learn/trader).
Prices are static. In particular the Samarkand rate also applies to Alexandria goods
on the shared route to Jangan because the item IDs are identical.

Gold per unit, with purchase towns in rows and sale towns in columns.

| From | Jangan | Donwhang | Hotan | Samarkand | Constantinople | Alexandria | Arabia |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Jangan | 5000 | 18800 | 30200 | 45300 | 34400 | 45300 | 32300 |
| Donwhang | 18800 | 5000 | 11600 | 18600 | 31400 | 18600 | 29400 |
| Hotan | 30200 | 11600 | 5000 | 13500 | 27000 | 13500 | 25400 |
| Samarkand | 45300 | 18600 | 13500 | 5000 | 15900 | 5000 | 15000 |
| Constantinople | 34400 | 31400 | 27000 | 15900 | 5000 | 15900 | 14500 |
| Alexandria | 45300 | 18600 | 13500 | 5000 | 15900 | 5000 | 15000 |
| Arabia | 32300 | 29400 | 25400 | 15000 | 14500 | 15000 | 5000 |

Media's refmappingshopgroup.txt links both CA and SD merchant groups to
STORE_SD_SPECIALTY. Both offer items 43115 through 43118. The four nominal
CA items (43114 and 43151 through 43153) have definitions but are absent from
these offers. Either shop buys back its own goods at 5000 with no escort XP.
Paying a route premium between them would allow immediate resale at a profit.

## Rules for attack pets

- The scroll names a model of level 1. Every level is the next model of the same family, up to 140, with its own HP and skill. A new level therefore shows the pet again with a new world ID.
- The pet attacks only monsters, also when its owner fights in free PvP. It hunts near the owner, in sight of the owner, outside towns. The owner must be alive. Every hit also passes `hostile_action_allowed`, with the owner as the attacker. In addition the damage code drops any hit of a pet on a player.
- A hit applies no states and no knockdown.
- A hit uses the damage code of a common monster of the pet's level, with the pet's own skill and pause. The imbue, the weapon and the current action of the owner are not touched.
- Damage and threat belong to the owner, so kills, drops, quests and experience count as if the owner had struck.
- A fed, summoned attack pet earns XP from nearby monster kills even when its owner lands every hit. The server counts actual HP removed by the owner and pet together once, using the existing damage record. Damage by other players reduces that share. The owner keeps their usual reward.
- Experience and hunger wait while another change of the pet is being stored.
- A starving pet does not fight. The client blocks this too.
- Local combat rule. After a fed attack pet hits a monster, an ordinary direct swing aimed at the owner can hit that pet instead while both remain engaged and in range. Damage uses the pet model. Area attacks, PvP and a disengaged pet do not redirect the hit. This does not give the pet an independent monster threat list.
- Food 7553 restores 10 percentage points below 99% satiety. Pet HP potions 2143 and 2144 heal up to the maximum. A supply and its pet change commit together. Fellow supplies (`Param5` is 1) stay refused.
- A legacy null HP value loads at full health. Zero HP persists through reconnects and blocks summoning. Use revival item 7552 or 10387 on the dead attack scroll with no other attack pet out. Local rules restore full HP, keep XP and hunger and leave the pet dismissed. Summon it again to continue.
- The health of an attack pet is one value, `character_pets.hp`. Every wound is queued for the database in the frame that dealt it. While a supply is on its way nothing can hurt the pet. So a logout or a lost session in any moment leaves the right health.
- Every cause of death takes the same way: the pet leaves the world at once and its scroll shows it as dead.

With `pet_extras` on, these are added:

- The skill of the monster can put states on the pet. Burn and poison hurt it, a stunned pet does nothing, a bound one does not walk. The states stand still while a supply is on its way. They end with death, dismissal, teleport and logout.
- A zombie state turns an HP kit into harm, as for players. This can kill the pet.
- A cure ends freezing, frostbite, burn, shock, poison and zombie if the level of the state is not above the points of the item (36 or 68). If it would end nothing it is refused.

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
| Experience of a pet | The player formula at pet level using the combined damage share, without the rarity bonus. The living owner must be within 700 world units. |
| Highest level of a pet | The `max-level` of the server |
| Hunger | 20 of 10000 every minute while the pet is out. Food gives its value as percent of a full stomach |
| Strength of a revived pet | Full health. The item data has no numbers |
| Recovery without items | None. Only kits and a new level restore health |
| Cost of a death | The revival item only. The client has a text for lost pet experience, but no amount |
| Strength of a cure | It ends states up to a level equal to its points |
| Dismissal during a fight | Allowed. The client has a text (`18A7`) that the original may have refused it |
| Price of goods | 10000 to buy. The local server estimates intercity sale prices. Local goods and the thief fence retain 5000 per unit. See [specialty prices](#specialty-prices) |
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
2. With the Grey Wolf out, use the Monkey scroll (7489). Its 1.696 data has the cash flag, unlike the wolf flute (7488). Both should remain visible. Check the pickup window and have a second player confirm both spawns.
3. Name the pet. Change the pickup options and close the window. Dismiss, summon again and check both.
4. Move a stack into the pet, split it there, take it back and drop one item from the pet.
5. Kill monsters alone and in a party with item sharing. Check items, gold and a drop that belongs to someone else.
6. Teleport with the pet out. Log out with items in it, log in and summon it.
7. Try to sell, drop, store and trade the used scroll while it carries an item. All must fail. Empty the bag, dismiss the pet and sell the scroll. Check that no buyback entry appears and the pet stays gone after login.
8. Use the time extension on the scroll while the pet is out and while it is away.

For transports the switch `jobs` must be on too, which is the default:

1. Use `.jobshops on` in All chat after login to test cart sales. Buy a donkey scroll from a trade merchant. Check that the client shows it correctly before a new login. This is the least certain step.
2. Wear a hunter outfit and use the scroll. The transport appears and follows. A second player sees the alias.
3. Buy 5 goods, then 10 of the same kind. The slot shows 15 and the gold is right. Split the stack.
4. Try a return scroll, a town gate and taking off the outfit. All must fail. Then take a ferry with the donkey. Both arrive.
5. Dismiss the transport and try the return scroll again. It must still fail.
6. Walk to another trade merchant, summon and sell. Log in again and compare goods and gold.

For attack pets:

1. Use the flute at level 5 or higher. The window shows level 1, no experience and a full stomach.
2. Select a monster and order an attack. Check the attack and damage numbers, then let the monster retaliate against the engaged wolf. Compare both health bars.
3. Kill a nearby monster before the wolf can attack. Check the pet XP bar, then repeat with a wolf attack. On level-up check the new model and remaining XP. After relogging, summon again to verify persistence.
4. Order the pet back during a fight. Order an attack on another player and in a town. Both must fail.
5. Below 99% satiety, feed it. Heal a wounded wolf. Reconnect and compare HP, level, experience, hunger and supply counts.
6. Let an engaged monster kill the wolf. Check the player is alive and the scroll stays dead after reconnect. Confirm summoning fails. Use a revival item on that scroll, check one item was spent, summon and reconnect. A second revival on the living pet must leave the stack unchanged.
7. With `pet_extras` on, fight a monster that burns or poisons. Check the icon in the pet window, then use a cure (9226).
