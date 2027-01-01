# Jobs

Switches under `[game.systems]`, all on by default:

| Switch | What it turns on | Also needs |
| --- | --- | --- |
| `jobs` | Alias, outfit, promotion, leaving, specialty sack | |
| `job_progress` | Job experience for opposing kills and sold goods, and the answers to investment and target trade | `jobs`, `companions` |
| `job_robbery` | Fights between the sides, hits on transports, goods on the ground, the buyer of stolen goods | `jobs`, `companions` |

Apply `20261227000004_jobs.sql`, `20261229000031_specialty_sack.sql` and `20261231000001_job_trade_runs.sql`. See `silkroad-agent/src/game/jobs/`, `silkroad-agent/src/game/companions/` (`raid.rs`, `cargo.rs`) and `crates/silkroad-protocol/src/jobs.rs`.

A hunter or thief can take an alias, wear the job outfit, be promoted and leave the job. While the outfit is worn, nearby players and party members see `*alias`. The job record retains the unprefixed alias. Selling trade goods gives job experience. Thieves and hunters may fight outside towns, and a destroyed transport drops its goods. See the shipment rules below for investments and target trades.

See the dated task notes for the scope of official-client testing.

## Messages

"Read" means read from the client's own code.

7533 starts with an action u8 and the NPC u32. B533 (00DC89C0) starts with the action u8 and a result u16. A result of 1 is success and anything else is an error code. The client stops on an unknown action.

| Action | Meaning | More in the request | More after a success | Sender | State |
| --- | --- | --- | --- | --- | --- |
| 1 | Leave the job. The client then clears its job | None | None | 00D41510 | Built |
| 2 | Create the alias | Alias, text | Alias, text | 00D413B0 | Built. Refused with 5 if there is an alias |
| 3 | Promotion | None | New rank u8 | 00D412E0 | Built |
| 4 | Open the investment window | None | None | 00D41050 | Matching commerce manager required |
| 5 | Invest | Sack slot u8 | None | 00D41120 | Consign the entire sack in one transaction |
| 6 | Settle the investment | None | None | 00D41210 | Collect matured proceeds |
| 7 | Start a target trade | None | None | 00D415E0 | Seal the loaded sack at a departure manager |
| 8 | Finish a target trade | None | None | 00D416B0 | Finish in Hotan |

Actions 4 to 8 are refused with 9009 without the outfit. With `job_progress = false` they get no answer. The codes are in the client's list 00CDAAB1. Any code outside that list stops the client.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 3013 part | update | Alias, class u8, tier u8, job u8, level u8, experience u64, rank u8. Then PvP state u8, transport flag u8 and more | Read | 00A114E0 |
| 3015 player | update | With a job outfit three more u8 follow the name: job class, job tier and character level. The guild block is absent | Read. Class and tier go through the same setters as in 3013. The level is inferred: the client compares it with its own character level and shows it in the target window | 00A11850, 00A1187C, 00A118C4, 00A13970, 00A13B30, 00A0DE68, 00CE47C0, 00A0D2B0 |
| 3541 | update | Form 1 is level u8 and experience u64. The experience counts from the last level. The client works out the gain itself. Form 2 is player u32, class u8 and tier u8. Form 3 says that a target trade failed. Forms 1 and 3 are sent | Read | 00DC9270 |
| 3015 item | update | Trade goods and quest items carry the name of an owner as text, between the item and the world ID | Read. Quest items on the ground were sent without it before. They now have an empty name | 00D38280, 0075C1F0, 00AF3960 |
| B045 | reply | For a transport: world ID u32, mask u8 = 1, HP u32, menu options u64 = 0. A monster has one more u32 after its HP. A last u16 follows only for objects of a fortress town. The client takes that town from column 56 of the character data and looks it up in `siegefortress.txt`. All 65 transport models have `xxx` there, so nothing follows | Read | 00DC6520, 0072D940 |
| 3057 | update | Health of a transport for everybody who sees it | Read | 00DD4E00 |
| B034 kind 17 | update | Goods that were loaded from the ground: transport u32, slot u8, item with its final count | Read for pets. That a transport takes it the same way is inferred | 0075C310 |

### The player's own spawn data

The client reads the alias first. The old `JobInformation` wrote two u8 before it. The order is corrected. The old struct had 14 bytes for an empty job and 11 bytes after it. The real layout has 15 and 10. Every one of these bytes was zero except the last two, which are `FF`. The sum is 25 in both cases, so a character without a job gets exactly the same bytes as before.

The job is 1 for a hunter and 2 for a thief. `JobType` had other numbers. The numbers come from the outfit check 00A0D2B0 and the character screen.

### A bug that did not depend on the switch

The client reads a player with a hunter or thief outfit differently: three more bytes after the name and no guild block. The server sent the ordinary form. A player who wore such an outfit made the clients around misread the message. Both parts now follow the outfit, with the switch on or off.

## Rules

- The job belongs to the account on one server, as before. Alias, level, experience and rank belong to one character.
- The NPC must be near and must show the job menu for the player's job.
- **Alias.** The first one is free, as the client says. It must be unique and must not be the name of another character. It cannot be taken while the outfit is worn (9008). A second one is refused with 5. The client has the text "Only 1 alias can be created per job", but not in the list of this reply. A change costs a permit, see [renaming](renaming.md). The client also has a change window with a price in gold. Its price was not traced, so it is not built.
- **Promotion.** The job level table says which rank a level needs, and the promotion table says what a rank costs. Both come from the client's data. Gold, items and rank change in one transaction.
- **Leaving.** It costs 10,000,000 gold, as the client's question says. It removes the job and the job data of all characters of the account on that server. It is refused if one of them wears an outfit (9014), if a transport is out (9016) or if a transport of one of them still holds goods (9018).
- **Outfit.** It can only be put on or taken off in a town (`18A2`), outside a party (`18A0`) and not while riding. It needs an alias (`189F`) and the right job (`18A3`). Another outfit cannot replace a worn one (`1846`). After taking it off a player waits ten minutes (`1870`). For 20 seconds after a blow given or taken it cannot be taken off (`1848`, "Cannot unarm for 20 seconds after the end of combat.", `00CDE810`). This is checked at the request and again when the ten seconds of changing are over. No text forbids putting it on after a fight, so that stays possible. The Merchant Pipe and the Caravan Bugle call nothing in the same 20 seconds (`3028`, "This skill cannot be used in battle.", `00CDDAB3`).
- **While it is worn.** Others see the alias. A party or a trade works only between players of the same side. Two players without an outfit are the same side.
- **Logout.** Wearing a Hunter or Thief outfit sets the countdown to 60 seconds even without a transport or cargo (local rule). With no job outfit the configured duration applies. For 10 seconds after a blow given or taken a logout is refused with `0801` "Cannot close the game during combat." (`00CD88DF`). The 10 seconds are a local choice. Poison and other damage over time do not count, and the dead may leave. A blow during a countdown does not stop it. Closing the window still ends the session at once.
- **Active cargo on exit (local rule).** A completed logout or dropped connection dismisses the active transport. When both animal and owner are in protected outdoor town regions, the committed bag stays stored for reconnection. Elsewhere, after pending trades settle, each remaining stack falls at the animal's last position. The pickup rules below apply even if combat robbery is off. No kill reward applies. Cancelling logout leaves the animal alone. An already dismissed animal, a sealed Trader Sack and an investment are separate and unchanged.
- **Unique monsters.** The kill notice names the alias, like all other messages. This is an **assumption** about the original.
- **Closed in the outfit.** Own stalls, consignment, the guild storage and all name changes. The client has a text for each. Guild name and title stay hidden. Party, union and trade need the same side.
- **Letters.** The client does not send a letter to an alias (00D4301A). The server knows real names only.
- When the outfit changes, the player disappears for everybody nearby and comes back one tick later. The client reads the name and guild only when a player appears. Until then nearby clients get nothing that names the player. The client reads 3038 and 3039 without checking that it knows the character (00DD7AD8, 00DD7F93, 00A0C8AC), so either of them in between stops it. The new appearance already carries the outfit. `synchronize_updates` therefore asks each viewer whether it knows the source. The `-Outfit` switch of `tools/recovery/Test-Recovery1696.ps1` checks the order with two connections.
- The database answers before the player sees a result. If the answer is lost, wallet and bag stay locked and the player is disconnected.

## Job equipment

The job window has eleven cells for the gear that hunters and thieves [craft](crafting.md): item types 3/4/1 to 3/4/3 for a hunter and 3/4/4 to 3/4/6 for a thief. It is part of the `jobs` switch and needs no migration.

| Cell | Piece | Saved in slot |
| --- | --- | --- |
| 0 head, 1 chest, 2 shoulders, 3 hands, 4 legs, 5 feet | 3/4/1 and 3/4/4 | 242 to 247 |
| 6 weapon | 3/4/2 and 3/4/5 | 248 |
| 7 earring, 8 necklace, 9 and 10 rings | 3/4/3 and 3/4/6 | 249 to 252 |

The cells are read from `00AEDAE5` to `00AEDBE2` and the table `00AEE080`. A right click names cell 10 for a ring only if 9 is taken and 10 is free.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7034` op `2F` | Request | u8 raw bag slot, u8 cell, u16 | Read. The client writes the u16 but never sets it, so the server ignores it | `00881C36`, codec `008782C0` |
| `7034` op `30` | Request | u8 cell, u8 raw bag slot, u16 | The same | `00884239`, codec `008782C0` |
| `B034` op `2F`, `30` | Reply | The same two bytes and u16 amount. No list of further rows, unlike avatar clothes | Read | `00D98C68`, `00D98C76`, `00DB303B` |
| `3013` | Own character | Fourth item list: size 11, count, then u8 cell and the complete item each | Read | |
| `B533` code `9015` | Refusal | A character of the account still wears job equipment | Read | `00CDACFF` |

- **Read:** the first requirement of every piece is of type 4 (hunter) or 3 (thief) with 20, 50, 80, 100 or 120. The client has "job level too low" (`188F`, `00CDF2A9`) in the list of this reply, so it is the job level.
- **Read:** a job cannot be left while any character of the account wears such a piece.
- **Local reading:** the gear adds to the values of the character only while the outfit of the same job is worn. The client's texts call it equipment for the job, but no text says when it counts.
- **Local reading:** it can be changed everywhere and without the outfit. The limits of the outfit (town, party, pause) are not applied to it.
- Other players do not see it. `3038` and `3039` are not sent.
- Worn pieces are no bag items and no other message can name them.

| Refusal | Code |
| --- | --- |
| No job equipment, or the wrong cell | `180E` |
| Gear of the other job, or no job | `18A3` |
| Job level too low | `188F` |
| Empty cell or no bag cell | `03` |
| Dead, busy or trading | `181E` |

An older build cannot load a character with rows in 242 to 252. Before going back, move them to free bag slots.

## Job experience

What the client's data says:

- `tradeconflict_joblevel.txt` has 140 levels with the experience and the rank that each needs.
- The help text says that the job level never passes the character level, and that a missing promotion stops the level.
- It says that hunters gain from successful sales and from defeating thieves, and thieves from selling stolen goods and from defeating traders, their transports and hunters. It gives no amount for any of these.
- Only the job quests name amounts. A collected item is worth 160 at monster level 1 and up to 150,800 at level 111.

What the server does:

- A sale of goods gives experience. The amounts are a local choice, see below. They follow the job quests.
- Goods that the same merchant sells give none. They have to be carried somewhere.
- Thieves gain from a sale to the buyer of stolen goods.
- Experience carries over to the next levels. At the character level, at a missing promotion and at the end of the table it stops one point below the next level.
- The dressed Hunter selling goods fills the Trader role. In town, each other living, dressed Hunter in the same party, in town and within 50 metres, gets the normal rate for their own job level and the units sold. The seller keeps the full gain. Monster EXP sharing settings do not affect it. Bringing goods to a merchant that sells them earns no XP. Stolen goods sold to the buyer by a Thief pay double the ordinary Job EXP, without escort shares. Job EXP depends on delivered units and job level, independently of route prices.
- The flat amount, range and multiplier are local balancing choices. The 1.696 client receives updated progress via 0x3541. No official per-kill rate was found.
- Goods, wallet and experience for all recipients are one transaction. The player hears about the experience after the commit.
- On this local build an opposing player death awards a flat 160 Job EXP to the killer. Both must be active opponents in job outfits outside town in the open world. Same-side kills and ordinary PvP do not qualify. Transports have a separate award below. Each death counts once. Repeat opponents are eligible after revival with no daily limit. Only the killer earns this XP. For quest rewards, see [further quests](../npc-quests.md#further-quests).

## Robbery

The owner decided on 2026-12-23 that it is allowed. Two sides: hunters, who are also the traders, against thieves. `Contests` holds the side while the outfit is worn. `hostile_action_allowed` decides about every attack.

- Both must wear the outfit, and both must be outside towns. Nobody else is involved. Nobody loses an item of the bag, gold or experience.
- A transport can be hit by the other side only. The transport, its owner and the attacker must be outside towns. Free PvP and other contests do not open a transport. Area attacks, monsters and pets do not touch it. Poison, stun and similar effects do not work on it.
- **Town boundaries.** Ordinary towns stop every Thief transport at the edge. The rider dismounts automatically and continues on foot. The animal keeps its cargo and follows again when the owner returns. Remounting and summoning inside are blocked. Exceeding 100 m inside town destroys the abandoned transport and spills its load outside. Hunters and Thief Village retain normal access.
- **Safe Mode.** A player on a job quest in Safe Mode takes no part in these fights, unless the transport carries goods. That exception is a local choice. See [further quests](../npc-quests.md#further-quests).
- **Destroyed.** Its goods fall to the ground around it, one drop for each stack, and it leaves. A Thief dealing the killing blow to a loaded Hunter transport earns 80 Job EXP (local rule). The bag loss and reward commit together before the drops appear. Empty transports earn nothing. The scroll stays and calls a new, whole and empty transport.
- **Taking goods.** Only the original purchasing character dressed as a Hunter (Trader) or a dressed Thief can recover loose cargo. They need a transport near the drop. Party membership and aliases grant no rights. On these consumables the server uses the saved variance field as the buyer's character ID. This keeps stacks from different buyers separate and preserves ownership through theft, resale of part of a stack, and another loss. Older stacks without a buyer use their carrier at first loss. The whole stack must fit. Without a transport the answer is 1861, with a full one 18B4. The buyer may take them back on foot or riding a job transport. Both scroll transports and the two skill calls (Merchant Pipe and Caravan Bugle) accept loose goods. A skill call can buy and sell ordinary goods through the appropriate dealer. Skill calls share one cargo bag per character. Releasing a loaded transport, losing it in combat or logging out with it active drops the contents after storage confirms the loss. Its storage key is i64::MAX − u32::MAX + character ID with scroll_ref 0. The called animal itself never resumes automatically. Empty the bag before starting a sealed target shipment.
- **Legacy fence.** Gold sales are disabled for both jobs.


- For 20 seconds after a hit the owner cannot send the transport away (`181E`). Boarding is blocked for 20 seconds after the latest combat hit involving the rider or damage to the cart (`B0CB` failure `E40B`). Dismounting remains available.

How goods stay single:

1. The loss is stored first. The drops appear only after the commit, also if the owner has left.
2. If the owner leaves before the loss was sent to the database, nothing was lost and nothing drops.
3. If the write was rolled back, it is tried again after two seconds. If its answer was lost, nothing drops and the owner must log in again.
4. A sale and a loss wait for each other. The loss then covers only what the sale left.
5. The first player who takes a drop claims it. It disappears after the commit, and also after an unknown answer. It goes back only after a certain rollback.
6. Goods on the ground are not stored. They are gone after half an hour (item data) and after a restart of the server.

## Merchants of the trade

Keep the NPCs from `npcpos.txt`. The server never places a second trade merchant next to one of them. The NPC on the server retains its identity, target UID, coordinates, quest links and dialogue options.

Ghidra confirmed the union president names `NPC_SD_M_AREA_HUNTER` and `NPC_SD_T_AREA_THIEF` in the 1.696 menu code at 00D1C8DC. The alias sender at 00D413B0 uses action 2 of 7533. The local REA resource report identifies the matching executable. It does not establish menu behavior.

The normal 1.696 view always uses the placed NPC's model, including in job clothes. The 1.696 commerce managers keep their names and job options. The separate specialty catalogs are unplaced models whose English name is literally *0*. The placement check covers the Hunter manager, Thief manager and specialty seller in each of Hotan and Jangan, plus all 24 catalog mappings. Do not add a second NPC or edit the client pack.

The job outfit merchants still expose 42905 and 42906. The server no longer maps any NPC to the obsolete gold goods or fence catalogs 42907–42914. A transport or the optional job shop display cannot restore those transactions. Before upgrading an existing server, audit stored cargo and reimburse confirmed legacy purchase costs separately. The migration preserves existing inventory.

### Suits and parties

Only the Special equipment slot (8) activates a suit. A bag item does not count. A party prevents changing outfits. Invitations and recruitment check the worn side again at acceptance. Different tiers of the same profession are compatible. Two civilians can still form a party.

The sampled 1.696 suits 35723–35725 and 35729–35731 have no base attack rating, parry, physical defense or magical defense. Do not add a flat bonus. A stored trade magic option contributes through the existing equipment calculation while worn. The regression uses a synthetic +1 strength option and verifies removal. It does not establish that shop suits ship with this option.

## Local choices

| Rule | Value |
| --- | --- |
| Alias | 1 to 12 ASCII letters, digits and underscores, like character names |
| Job level and rank | One per character, not per account |
| NPCs with a job menu | Hunters: all `*_COMMERCE1` and `NPC_SD_M_AREA_HUNTER`. Thieves: all `*_COMMERCE2` and `NPC_SD_T_AREA_THIEF`. The client names the last two. The others sell the gear of that job |
| Ten minutes after taking the outfit off | Counted in memory. A new login resets it |
| Outfits of the former traders | Cannot be put on. The client gives them no side |
| Experience for goods | Ten units count like one collected item of the job quests, at the seller's job level. At job level 1, ten units give 160 for an ordinary sale and 320 at the stolen goods buyer |
| Experience for kills | 160 Job EXP for either side. No daily cap or repeat-opponent restriction |
| Health of a transport | From the character data, full at every summon. It does not heal. Its defence is that of a creature of its level |
| Kits for a transport | One of a kind per second |
| Dismissal after a hit | Refused for 20 seconds |
| Goods on the ground | Free for everybody at once. They scatter up to 40 units |
| Distance for taking goods | The transport within 200 units of the drop |

## Leading a transport

On foot the owner may travel up to 100 metres horizontally from the current transport position. This is a local rule. At the edge the server stops the owner and corrects the predicted movement for everyone. The owner can turn back immediately or continue once the cart catches up. The same limit applies to automatic approaches. Ghost Walk beyond the limit is refused before spending resources. Warrior Charge still lands its hit but skips movement, as for an obstructed charge. An already separated owner can move closer.

The cart walks to catch up, keeping its identity and cargo. Ordinary pets still use their own 70-metre catch-up rule. Riding the transport moves both together.

## Road encounters and shipments

Use [SROCodex trade runs](https://srocodex.com/guide/tutorials/trade-run) as the implementation rules. Follow the installed iSRO 1.696 client where the versions differ. Separate client values from inferred server rates. See also [job mechanics](https://srocodex.com/mechanics/jobs).

| Guide rule | 1.696 check and server behavior |
| --- | --- |
| Choose a job from level 20 and use an alias | UIIT_MSG_JOBGUILD_JOIN_ERR_LEVEL and outfits 35723 and 35729 give 20. The menu and character record use Hunter and Thief. Hunter covers trading and escorting. The client also retains older Trader catalog entries. |
| Town change, no party or mount, ten minutes before wearing again | Existing checks cover town, alias, party and riding. The ten-minute limit is session-local. UIIT_MSG_JOBITEM_WEAR_ERR_CHAO also blocks murderers. The server currently sends no murder status. Recheck the cooldown after reconnect. The native 3041 job timer (kind 2, actions 1 and 2) precedes the slot move. Revalidate and submit the move at 10 seconds. Only a successful save changes the outfit, starts any removal cooldown and reloads at the current town portal. UIIT_MSG_STRGERR_WAIT_FOR_JOBCHANGE_COMPLETE mentions a ten-second unequip lock. Using that duration in both directions is a local choice. Verify the yellow bar, alias and removal on screen. |
| Leave for 12 hours and retain progress | Conflict. UIIT_MSG_JOBGUILD_JOIN_ERR_EXPIRE and UIIT_STT_JOBGUILD_WITHD_WINDOW say seven days and reset. Account-wide withdrawal has separate text. Do not infer an active timer from a legacy string. Our withdrawal clears job data and charges 10 million. Rejoin policy needs live evidence. |
| Job suits and travel | Hunters and Thieves can use town gates in uniform with loose Specialty Goods Boxes. Dismiss empty transports and finish any Target Trade or unload stored cargo first. Trade ferries still take loaded transports. Airships, temples and soldier links retain their own restrictions. Normal fares and level checks apply. UIIT_MSG_WHISPER_NOTUSE_JOB still applies to outgoing whispers. |
| Horse versus camel or ox | Legacy COS_T scrolls match levels 20/30/45/60/75. Active CART scrolls 43088–43093 and 43095–43100 require job levels 30/70/80/90/100/120 at 1200/2100/3000/3600/4300/5000 gold. RefShopGoods assigns them to job shops. Character rows agree for horse and camel run speeds 48 and 36 (4.8 and 3.6 m/s). Example HP values 6571, 21552, 13141 and 113036 all match. The listed CART horses are absent from the ordinary stable tabs. |
| Capacity and cost | Specialty item 43102 has stack 40 and base price 10000, conflicting with 383 gold. Model slot values 33/47/60/74/88 and 44/62/81/99/117 match the level 30–90 examples. A player-level scaling formula and the level 20 limits of 24/32 are unconfirmed. The server uses the model limit. Never resize a loaded bag from that table. |
| Load stars and roadside danger | The historical percentages do not set the current wave size. See the personal ambush rules below. |
| Stay near the cart, defend it, recover dropped goods and share rewards | Cart checks, loss and escort rules are server-side. Local eligibility, payout and XP values need live comparison. |
| Sale and stock | See [unit prices](companions.md#specialty-prices). 30E3 carries absolute prices. Only three listed routes map to nominal town pairs. Bandit and Niya sources need separate verified catalogs. Stock pressure per 150–250 units and ten-minute recovery remain pending. |

Local balance assumptions and shipment rules follow.

* A natural monster within nine levels that passes the [loot level check](../loot-tables.md#monster-level-gap) has a 1% chance to drop a specialty box for an unsuited killer with room in a learned sack. Temporary summons and road attackers do not supply these boxes.
* With job robbery enabled, only a registered Bugle shipment or a Danger Mode transport quest with a Merchant Pipe draws road attackers. Safe Mode quests, empty rides, ordinary cargo and NPC consignments do not trigger waves. Every 60 seconds of eligible road travel, if the previous wave has cleared, roll one attacker per 24 cargo units or fraction. A delivery mission counts at least once. Add one per living same-side job party escort within 100 m, cap at eight and roll a 10% chance to double. Use the highest participating character level up to 140. Safe Mode escorts do not count.
* Each wave uses variants from the opposing faction and targets the animal first, then alternates between owner and animal. Enemies must spawn on reachable ground outside towns, copies, dungeons and the area around active gates. They pursue within the owner’s sight radius and disappear when the owner or cart dies, leaves range or enters town. Road enemies grant no ordinary XP, loot, stones or job reputation.
* Road attackers use the same walkable surfaces as players for spawning, pursuit and each movement step. The route follows a bridge deck over blocked water and respects the rails. Test both directions near Grassland (5776, 687), (5914, 446) and (5844, 128) with a loaded cart. Approach from the side as well as down the middle.
## Legend VII trade runs

Enable jobs and job progression. Learn Trader Sack, hunt eligible naturally spawned monsters within nine levels with room in the sack, and collect Specialty Goods Boxes (35024). No gold purchase is required. The client help describes ordinary hunting, faction raids and a proportional reward with random Tickets. [A contemporary walkthrough](https://princessjane25.wordpress.com/2011/04/12/silkroad-online-legend-vii-rise-of-the-thief-hunter-some-simple-tutorial-guide/) also describes pooling goods. The precise rates and route below are RustyRoad choices.

1. Wear the matching outfit with an alias. Hunters speak to a Trader and Thieves to a Smuggler. Actions 4–6 register the whole pouch and settle deliveries. No mount is needed. Deposit one or more boxes repeatedly until departure. Each faction pools separately on each server. At 1,000 boxes, announce the selected origin and start a ten-minute countdown. Additional deposits join that run without moving the deadline.
2. By default three animals share the boxes, leaving four seconds apart from beside the Trader or Smuggler in Jangan, Donwhang, Constantinople or Samarkand for Hotan. Trips already underway resume from their saved checkpoints. An animal starts protected. A 60-second shield alternates with 120 seconds of vulnerability. Hunters and Thieves wearing their job outfits receive one notice per shield change when they can see at least one convoy animal (normally within 50 metres). Departure warnings, departures, deliveries and destruction are announced server-wide. Only opposing players may attack during exposure outside town. The server saves each animal’s road progress, HP and remaining cargo. Damage releases boxes progressively, with the last box lost on destruction. The server confirms each debit before scattering loot.
3. Once all animals arrive or die, distribute the surviving box count proportionally across the registered contributions. Integer shares use cumulative rounding in character ID order. Investors can settle later. A total loss clears the claims. Pre-upgrade moving runs retain the Donwhang itinerary and older timed consignments keep their existing terms.
4. Personal Target Trades (7–8) require job level 71 and rank 2 outside Safe Mode. Use one of the four departure towns. Hunters bring the Caravan Bugle to the start and to the Hotan buyer. Thieves learn the Bugle and register on foot at a Smuggler. Summon the animal outside town. The sealed specialty pouch remains with the character. Death or a wreck spills it with robbery enabled. Only one shipment type can be active at a time.
5. Thieves settle at the Stolen Goods Dealer in Thief Village. Dismount and dismiss the empty Bugle before travelling. Soldier Kartino in Constantinople has the native route. Gisaeng Yumi in Jangan shares the same route on the server. The server checks the selected NPC and distance. A civilian without a job can enter. Hunters cannot. A Thief Den Return Scroll (2128) additionally requires the Thief outfit throughout the cast. Neither route permits a vehicle or stored physical cargo. Ordinary Return Scrolls keep their original destination. The 1.696 shop catalogue has no seller for 2128. Verify the two menus in the official client before relying on them.

See [research and local choices](legend-vii-sources.md).

### Adjustable estimates

In the local admin dashboard use Game settings → Legend VII, save and restart the agent. The integer overrides live under `game.caravans`. They control the departure threshold and warning, animal count, shield and raid periods, personal wave interval, cargo factor and double chance, hunting drops and rewards. Hunting drops are 1% normally and 2% in a job outfit.

| Per delivered box | Job EXP before level and promotion limits | Stones | Chance of a Ticket |
| --- | ---: | ---: | ---: |
| Consignment | 4,200 | 1 | 10% |
| Target | 8,400 | 2 | 100% |

The first contribution locks the batch's payout rates. Target delivery uses the current rates. The target benchmark is 504,000 uncapped Job EXP, 120 stones and 60 Tickets per 60 boxes. XP goes to the career via 3541. Blue Stones (Hunter, 35025), Black Stones (Thief, 35026) and Tickets (35027) go to the account chest in stacks up to 50. Shipment, XP and chest writes commit together. Collect before leaving the job.

## Tickets for job equipment

A commerce manager exchanges tickets for the bundles that the [job recipes](crafting.md#job-recipes) need. Not yet played in the official client.

| Menu bit | Entry | Texts |
| --- | --- | --- |
| `2C` | Exchange Tickets | `SN_TALK_TRADE_A` to `_E` |
| `30`, `31`, `32` | Exchange bundles of lowest, low and medium quality for tickets | `SN_TALK_TRADE_1_A` to `_E`, and the same with 2 and 3 |

- Read: the client builds the entries from the mask of the NPC (`00D16A90`) and sends the bit as the option of `7046` (`00D2B060`). `B046` has no case for them (`00DBF370`). No code names the texts, so the server sends them in the quest dialogue.
- The texts say that all tickets are exchanged "according to your job", what happens without space, and that bundles can go back. The help says that tickets come at random with successful trades. The amounts are not in the client.
- The exchange is one transaction. The player must have the NPC selected, stand at it and be free. The offer ends after a minute and with the first answer.

Local rules, as constants in `jobs/tickets.rs` and `jobs/runs.rs`:

- A trade brings one ticket for each full 10 stones it pays, in the same transaction and to the same chest.
- One ticket brings one bundle of the own job. The kind is random. The grades A to E have 35, 30, 20, 10 and 5 percent, the weights of the Shining Stone recipe.
- Every bundle may need a slot of its own, and this is checked before the roll. With less space only as many tickets are used as surely fit.
- Two bundles of the named grade bring one ticket. Those of the other job count too.

## Storage keeper rune exchanges

With jobs enabled, storage keepers offer two exchanges alongside storage and honor ranking. A commerce manager keeps the ticket options. A job outfit and a Hunter or Thief career are not required by this implementation.

| 7046 option | Choice | Client dialogue keys | Output |
| --- | --- | --- | --- |
| `2D` | Exchange all Sealed Magic Runes | `SN_TALK_TRADE_MAGIC_STONE_A` through `_E` | `ITEM_TRADE_MAGICRUNE_{STR,INT,HP,MP}_{1,2,3}_{A..E}` |
| `2E` | Exchange all Sealed Reinforcement Runes | `SN_TALK_TRADE_UPGRADE_STONE_A` through `_E` | `ITEM_TRADE_STRENTHRUNE_{A..E}` |

The reinforcement greeting mentions Magic Runes in English. Its choice, success message and item tooltip identify reinforcement. The spelling `STRENTHRUNE` matches the item data. Both inventory-space messages mention tickets in the English pack.

The first choice on the dialogue exchanges every matching seal in the bag, including MALL, PRE_MALL and EVENT versions. Item codes distinguish versions across releases. The local rule gives one rune per seal with no gold charge. The server rechecks the selected keeper, distance, player state, inventory lock and 60-second offer. Cancellation or an expired offer spends nothing. The result can reuse vacated slots and stack with existing runes. The entire batch must fit before checkout. Changes reach the player only after the transaction commits.

**Placeholder rates until the correct server values are known.** Equal odds currently apply to the 60 magic results and separately to the five reinforcement results. The ticket grade weights do not apply. The client describes the grade but gives no weights. Historical item grants near seal removals are observations from a different version and cannot establish exact probabilities. Monster drop chances describe acquiring seals.

To verify, carry both families in multiple stacks and record gold and unrelated items. Cancel once, confirm magic, and check that reinforcement seals remain untouched. Repeat magic without seals, then exchange reinforcement. Reconnect and compare the quantities, item codes and gold with the saved inventory. In a short bag, check that a rejected batch retains all seals.

## Not built

- **Class and tier in 3541.** Nothing says how a class is earned.
- **Class and tier.** Two u8 in the spawn data that the client stores. They are sent as 0, for the own character and for others.
- Chat and mail continue to use the account character name where required.
- An alias with letters outside ASCII. The client sends it in its own code page, which the server cannot know. The answer is `9013`, "not allowed". With the change permit the alias comes in `7517`, and the answer there is `840A` (see [renaming](renaming.md)).

## Test with the official client

1. Apply the migration and restart the agent. Choose hunter for one account and thief for another.
2. Log in without an alias. Put on the outfit. It must be refused.
3. Take an alias at the trader. Try to take another one. It must fail. Try the same alias with the other account. Try the name of another character.
4. Put on the outfit in town. A second player must see the alias, the right level and no guild. The player must stay visible and be able to walk.
5. Teleport and log in again with the outfit on. Check the job window and the name.
6. Invite a civilian and the opposing job. Both must fail. Invite a different tier of the same job and verify the starred alias. Try equipping while in a civilian party and changing suits while in a job party. Both must fail.
7. Take the outfit off and put it on again at once. The client must show the ten minute message.
8. Set the job level to 40 in the database, log in, and ask for a promotion with too little gold and with enough.
9. Verify both outfit shops. Have a Hunter and a Thief make separate investments. Check the NPC UID and job-specific options at each manager.
10. Complete a partially damaged convoy, reconnect and settle once. Check the job balance and chest against delivered boxes. Repeat settlement must yield nothing.
11. For a local single-server test, set `"Thief Village" = 1` in the `[areas]` table of `configs/cluster/region_bind_assoc.toml` before startup so region 24758 loads its NPCs. In Thief Village, try summoning a saved loaded transport in the Thief outfit. This local exception lets the Thief reach the buyer after reconnecting. Donwhang still blocks that summon. Both towns still protect the transport from combat. As a thief, attack a hunter and then the transport outside a town. Select the transport and check its health bar. Try the same in a town, without the outfit and as another hunter. All three must fail.
12. Destroy the transport. The goods must show the alias of their owner. Take one without a transport and one with a transport. Check the window of the transport and its counts.
13. Bring the goods to the buyer in a thief den. Try the same buyer as a hunter.
14. Send a request for an investment and a target trade, if the client offers one. A text must appear.
15. Leave the job with too little gold, with the outfit on, with goods in a dismissed transport and then normally.

## Open decisions for the owner

| Question | Recommended default |
| --- | --- |
| Are the amounts of job experience right? | Keep them, they are low |
| Should kills give job experience? | Yes. Fixed XP per opposing player death, including repeat opponents, without a daily limit |
| Should a trade earn gold? | No. Use the Legend VII reward table above. |

| Can an owner save the goods by logging out before the transport falls? | The countdown of a minute gives the attacker time. Closing the window also drops active cargo after storage confirms the loss |
| Should a destroyed transport come back at once? | Yes. It returns empty |
| When do investments and target trades open, and what do they pay? | See estimated shipment rules above |

### Learning a Job skill in iSRO 1.696

The Job tab displays career level as mastery 1000. The normal mastery upgrade
request (70A2) cannot buy job levels. For 70A1, require an active career with
jobs enabled and compare the skill's jobs parameter with the career level.
The standard skill rank, prerequisites, SP, and pending write checks still apply.
Save the group and rank in character_skills and reply through B0A1.

At career level 3 try Add on the first pipe, bugle and pocket ranks. Each
requires job level 1 and costs zero regular SP in the local media. The second
pipe rank requires level 20. The first defense and speed ranks require level
15. Verify the learned ranks on reconnect. Learning alone does not establish
the effects of using a skill or the handling of a later career change.

Run the ignored job_skill_add_uses_career_level_and_keeps_normal_masteries
test alone with SILKROAD_MEDIA_PK2 set to the installed client media.

### Specialty Goods Sack in 1.696

Press S, choose Job and right-click Trader Sack. The official 1.696 client
labels this skill Active and opens the Specialty Goods Sack locally. Both
jobs use group 985. The installed skill
rows give the minimum job level in jobs and the total slots in bcnt.

| Skill | ID | Job level | Slots | Boxes at five per stack |
| --- | --- | --- | --- | --- |
| Trader Sack Lv 1 | 33057 | 1 | 8 | 40 |
| Trader Sack Lv 2 | 33058 | 41 | 12 | 60 |
| Trader Sack Lv 3 | 33059 | 71 | 20 | 100 |
| Trader Sack Lv 4 | 33060 | 101 | 24 | 120 |

Only ITEM_TRADE_SPECIAL_BOX (35024) goes here. The help describes collecting
boxes while hunting in regular clothing or attacking opposing caravans in
job clothing. Opening the sack works without a summoned transport.
Town cargo and stolen cargo stay on transports.

#### Consignment replies

In 1.696, a successful B533 action 5 at 00DC8E8D scans inventory CD for
the next occupied box slot. If it finds one, 00DC8FBF calls the action 5
sender again. Only an empty scan shows the investment success text.
The server accepts the all-box confirmation as a single batch. It must
remove every consumed stack from the client before acknowledging success.

For each occupied sack slot send B034 success, operation 33 hex, slot byte,
reason byte 0. The shared reader at 00877140 reads both bytes. 00D986B0
selects CD to 03 and 00DB2EF2 clears the slot. Never use operation 0F,
which acts on the ordinary bag. The same removal applies to a completed
target delivery. Opening, starting a target run and failed writes preserve
the sack. Collecting a payout leaves any newly gathered boxes alone.

The client error table at 00CDAB06 maps 9049 to pending settlement and
905E to trade still in progress. 9018 refers to leaving a job. Verify with
two stacks, then reopen the manager before and after maturity and collect
once. Relogging should show the same empty sack and no duplicate payout.

Apply 20261229000031_specialty_sack.sql before starting the agent. The
character count survives job changes. Unavailable slots stay hidden and
cannot accept new boxes. Entry sends 3013 specialty_bag, with zero size
and no item list when unlearned. 00876440 and 00D986B0 route B034 operation
36 to the trade inventory (CD) with one slot and a full item. Each changed
slot gets its final amount after the conditional database write. A failed
write releases the drop, and an ambiguous write requires a fresh login.

#### Local rule for character death

With jobs and job robbery enabled, any player death spills all saved
specialty boxes regardless of killer or outfit. This is an owner-selected
rule, unconfirmed for official 1.696 servers. Transport cargo has its own
death path. Dropping boxes does not award XP.

The agent queues a conditional sack clear behind pending pickups and uses
the count returned by the database. It publishes public stacks of up to
five at the death position only after the write succeeds. Each stack uses
the standard item lifetime and requires space for the entire stack in a
learned Trader Sack. Revival and login use the existing 3013 bag.
No additional migration is required. A failed or ambiguous save forces
a reload without publishing speculative drops. As with transport cargo,
a server exit after the commit can lose uncollected boxes.

To verify in two official clients, start with one box on the victim and
an empty learned sack on the other player. Record both transport counts.
Kill the victim outside town, collect the ground box, then check both
sacks after revival or reconnect. Repeat empty, with no additional drop.

Run specialty_sack_matches_media_and_persists_pickups alone with the local
1.696 SILKROAD_MEDIA_PK2 and DATABASE_URL. It creates temporary tables on
one connection. Use one character with skill 33057 and another without
it. Check one saved box on entry, normal cargo, missing-skill rejection,
stack rollover and a second login. The pickup test does not roll the hunting drop.

## Merchant Pipe and Caravan Bugle in iSRO 1.696

Use 7074 with a learned self skill while alive, dressed for the registered
job, outside a dungeon, with no current transport. Hunters can summon in departure towns. Thieves must leave ordinary towns to summon either model. Accept one cast, start the normal reuse timer and
open the vehicle window only for its owner. Nearby players get a transport
spawn. Rejection must leave the existing animal and its goods intact.

| Skill | Skill IDs | Required job levels | csum | Vehicle references | Intended cargo |
| --- | --- | --- | --- | --- | --- |
| Merchant Pipe | 33047-33053 | 1, 20, 40, 60, 70, 100, 120 | 1-7 | 35755-35761 | Job quest items, 3.3.9.1 |
| Caravan Bugle | 33054-33056 | 1, 40, 70 | 8-10 | 35752-35754 | Target trading boxes, 3.3.8.3 |

The skill text identifies the purposes. The mapping pairs the numbered
quest and target models with the corresponding skill ranks. Both have 28
slots. Local implementation uses a temporary, empty transport without a
scroll. Release, defeat and logout do not change a saved animal. No town
purchases, ordinary stolen goods, item care, automatic sack transfers or
saved cargo are enabled for these vehicles. The Bugle shipment uses the sealed sack. The Pipe uses active delivery quest progress for ambush eligibility. The actual vehicle lifetime and
transfer workflow need official evidence.

Run job_transport_skills_match_media_and_preserve_scroll_cargo by itself
with SILKROAD_MEDIA_PK2 set to 1.696 media. Test both rank-one casts, a
repeat while active, release, observer visibility and the stored cargo.
