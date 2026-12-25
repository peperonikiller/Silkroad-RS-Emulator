# Jobs

Switches under `[game.systems]`, all on by default:

| Switch | What it turns on | Also needs |
| --- | --- | --- |
| `jobs` | Alias, outfit, promotion, leaving | |
| `job_progress` | Job experience for sold goods, and the answers to investment and target trade | `jobs`, `companions` |
| `job_robbery` | Fights between the sides, hits on transports, goods on the ground, the buyer of stolen goods | `jobs`, `companions` |

Migration: `20261227000004_jobs.sql`. The two later systems need no new one. Code: `silkroad-agent/src/game/jobs/`, `silkroad-agent/src/game/companions/` (`raid.rs`, `cargo.rs`) and `crates/silkroad-protocol/src/jobs.rs`.

A hunter or thief can take an alias, wear the job outfit, be promoted and leave the job. While the outfit is worn, nearby players and party members see `*alias`. The job record retains the unprefixed alias. Selling trade goods gives job experience. Thieves and hunters may fight outside towns, and a destroyed transport drops its goods. Investments and target trades are refused.

Nothing here has been tried with the official client yet.

## Messages

"Read" means read from the client's own code.

7533 starts with an action u8 and the NPC u32. B533 (00DC89C0) starts with the action u8 and a result u16. A result of 1 is success and anything else is an error code. The client stops on an unknown action.

| Action | Meaning | More in the request | More after a success | Sender | State |
| --- | --- | --- | --- | --- | --- |
| 1 | Leave the job. The client then clears its job | None | None | 00D41510 | Built |
| 2 | Create the alias | Alias, text | Alias, text | 00D413B0 | Built. Refused with 5 if there is an alias |
| 3 | Promotion | None | New rank u8 | 00D412E0 | Built |
| 4 | Open the investment window | None | None | 00D41050 | Refused with 9048 |
| 5 | Invest | Slot u8 | None | 00D41120 | Refused with 9048 |
| 6 | Settle the investment | None | None | 00D41210 | Refused with 905A |
| 7 | Start a target trade | None | None | 00D415E0 | Refused with 9034 |
| 8 | Finish a target trade | None | None | 00D416B0 | Refused with 9036 |

Actions 4 to 8 are refused with 9009 without the outfit. With `job_progress = false` they get no answer. The codes are in the client's list 00CDAAB1. Any code outside that list stops the client.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 3013 part | update | Alias, class u8, tier u8, job u8, level u8, experience u64, rank u8. Then PvP state u8, transport flag u8 and more | Read | 00A114E0 |
| 3015 player | update | With a job outfit three more u8 follow the name: job class, job tier and character level. The guild block is absent | Read. Class and tier go through the same setters as in 3013. The level is inferred: the client compares it with its own character level and shows it in the target window | 00A11850, 00A1187C, 00A118C4, 00A13970, 00A13B30, 00A0DE68, 00CE47C0, 00A0D2B0 |
| 3541 | update | Form 1 is level u8 and experience u64. The experience counts from the last level. The client works out the gain itself. Form 2 is player u32, class u8 and tier u8. Form 3 says that a target trade failed. Only form 1 is sent | Read | 00DC9270 |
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
- **Leaving.** It costs 10,000,000 gold, as the client's question says. It removes the job and the job data of all characters of the account on that server. It is refused if one of them wears an outfit (9014), if a transport is out (9016) or if a transport of one of them still holds goods (9018). Without a job nobody could sell them.
- **Outfit.** It can only be put on or taken off in a town (`18A2`), outside a party (`18A0`) and not while riding. It needs an alias (`189F`) and the right job (`18A3`). Another outfit cannot replace a worn one (`1846`). After taking it off a player waits ten minutes (`1870`).
- **While it is worn.** Others see the alias. A party or a trade works only between players of the same side. Two players without an outfit are the same side.
- **Logout.** In the outfit and with goods in a transport or a stored scroll the countdown takes 60 seconds. The client says so in a tip (`SRO_MSGTIP_85`). For 10 seconds after a blow given or taken a logout is refused with `0801` "Cannot close the game during combat." (`00CD88DF`). The 10 seconds are a local choice. Poison and other damage over time do not count, and the dead may leave. A blow during a countdown does not stop it. Closing the window still ends the session at once.
- **Unique monsters.** The kill notice names the alias, like all other messages. This is an **assumption** about the original.
- **Closed in the outfit.** Own stalls, consignment, the guild storage and all name changes. The client has a text for each. Guild name and title stay hidden. Party, union and trade need the same side.
- **Letters.** The client does not send a letter to an alias (00D4301A). The server knows real names only.
- When the outfit changes, the player disappears for everybody nearby and comes back one tick later. The client reads the name and guild only when a player appears.
- The database answers before the player sees a result. If the answer is lost, wallet and bag stay locked and the player is disconnected.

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
- Goods, wallet and experience are one transaction. The player hears about the experience after the commit.
- Kills give no job experience. Job quests do, see [further quests](../npc-quests.md#further-quests).

## Robbery

The owner decided on 2026-12-23 that it is allowed. Two sides: hunters, who are also the traders, against thieves. `Contests` holds the side while the outfit is worn. `hostile_action_allowed` decides about every attack.

- Both must wear the outfit, and both must be outside towns. Nobody else is involved. Nobody loses an item of the bag, gold or experience.
- A transport can be hit by the other side only. The transport, its owner and the attacker must be outside towns. Free PvP and other contests do not open a transport. Area attacks, monsters and pets do not touch it. Poison, stun and similar effects do not work on it.
- **Safe Mode.** A player on a job quest in Safe Mode takes no part in these fights, unless the transport carries goods. That exception is a local choice. See [further quests](../npc-quests.md#further-quests).
- **Destroyed.** Its goods fall to the ground around it, one drop for each stack, and it leaves. The scroll stays and calls a new, whole and empty transport.
- **Taking goods.** Anybody in an outfit with a transport of their own near the drop can take them by hand. The whole stack must fit. Without a transport the answer is 1861, with a full one 18B4. The former owner may take them back.
- **Selling.** Thieves sell only to the buyer of stolen goods (42914), and only thieves can. Thieves cannot buy or sell at the merchants for trade goods. The price is the same 5000.
- For 20 seconds after a hit the owner cannot send the transport away (`181E`).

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

The local 1.696 shop groups bind different products to different model references. The server chooses a shop model for each viewer and uses the same mapping for checkout. This mapping is a local compatibility choice pending live verification.

| Existing NPC | Without a suit | With a matching suit |
| --- | --- | --- |
| Hunter and Thief outfit merchants | Original outfit catalog | 42905 for Hunter or 42906 for Thief |
| Seven regional specialty merchants | Ordinary dialogue | Local goods catalog 42907–42913 for Hunters |
| Three buyers in thief areas | Ordinary dialogue | Stolen goods buyer 42914 for Thieves with robbery enabled |

When robbery is disabled, Thieves can use the specialty merchants. The character record supports Hunter and Thief. Trading is a merchant activity. The old Trader model 42904 and legacy Trader suits remain excluded.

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
| Experience for goods | Ten units count like one collected item of the job quests, at the seller's job level. A full donkey at level 1 gives 160 for ten units |
| Experience for kills | None, until a daily limit is decided |
| Health of a transport | From the character data, full at every summon. It does not heal. Its defence is that of a creature of its level |
| Kits for a transport | One of a kind per second |
| Dismissal after a hit | Refused for 20 seconds |
| Goods on the ground | Free for everybody at once. They scatter up to 40 units |
| Distance for taking goods | The transport within 200 units of the drop |

## Not built

- **Investment.** It takes special goods boxes (35024). Nothing in the data says where they come from, when investments are open, how many are allowed or what comes back.
- **Target trade.** The client data has the transports 35752 to 35754 and asks for rank 2, special boxes and a finish in Hotan. The boxes, the time limit and the reward are missing.
- **Class and tier in 3541.** Nothing says how a class is earned.
- **Twenty seconds after a fight.** The client has a message for it (`1848`). The server does not record when a fight ended.
- **Class and tier.** Two u8 in the spawn data that the client stores. They are sent as 0, for the own character and for others.
- Chat and mail continue to use the account character name where required.
- An alias with letters outside ASCII gets no answer, because the client sends it in its own code page.

## Test with the official client

1. Apply the migration and restart the agent. Choose hunter for one account and thief for another.
2. Log in without an alias. Put on the outfit. It must be refused.
3. Take an alias at the trader. Try to take another one. It must fail. Try the same alias with the other account. Try the name of another character.
4. Put on the outfit in town. A second player must see the alias, the right level and no guild. The player must stay visible and be able to walk.
5. Teleport and log in again with the outfit on. Check the job window and the name.
6. Invite a civilian and the opposing job. Both must fail. Invite a different tier of the same job and verify the starred alias. Try equipping while in a civilian party and changing suits while in a job party. Both must fail.
7. Take the outfit off and put it on again at once. The client must show the ten minute message.
8. Set the job level to 40 in the database, log in, and ask for a promotion with too little gold and with enough.
9. Compare the same merchant from two characters, one dressed and one undressed. Check both catalogs, target UID, transport purchase, local goods, and the buyer in a thief den. Verify one NPC per original location.
10. Sell the goods in the same town. There is no job experience. Sell some in another town. The job window must show the gain, and the right level after a new login.
11. As a thief, attack a hunter and then the transport outside a town. Select the transport and check its health bar. Try the same in a town, without the outfit and as another hunter. All three must fail.
12. Destroy the transport. The goods must show the alias of their owner. Take one without a transport and one with a transport. Check the window of the transport and its counts.
13. Bring the goods to the buyer in a thief den. Try the same buyer as a hunter.
14. Send a request for an investment and a target trade, if the client offers one. A text must appear.
15. Leave the job with too little gold, with the outfit on, with goods in a dismissed transport and then normally.

## Open decisions for the owner

| Question | Recommended default |
| --- | --- |
| Are the amounts of job experience right? | Keep them, they are low |
| Should kills give job experience? | No, until there is a daily limit |
| Should a trade earn gold? Goods cost 10000 and sell for 5000 everywhere, so a trade costs money and only a thief earns | Yes, a small profit for long routes. It needs a price table from the owner |
| Can an owner save the goods by logging out before the transport falls? | The countdown of a minute gives the attacker time. Closing the window still saves the goods |
| Should a destroyed transport come back at once? | Yes. It returns empty |
| When do investments and target trades open, and what do they pay? | Leave them closed |
