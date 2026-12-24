# Jobs

Switch: `jobs` under `[game.systems]`, on by default. Migration: `20261227000004_jobs.sql`. Code: `silkroad-agent/src/game/jobs/` and `crates/silkroad-protocol/src/jobs.rs`.

A hunter or thief can take an alias, wear the job outfit, be promoted and leave the job. Others see the alias instead of the name while the outfit is worn. Job experience, investments, target trades and fights between jobs are not built.

Nothing here has been tried with the official client yet.

## Messages

"Read" means read from the client's own code.

7533 starts with an action u8 and the NPC u32. B533 (00DC89C0) starts with the action u8 and a result u16. A result of 1 is success and anything else is an error code. The client stops on an unknown action.

| Action | Meaning | More in the request | More after a success | Sender | State |
| --- | --- | --- | --- | --- | --- |
| 1 | Leave the job. The client then clears its job | None | None | 00D41510 | Built |
| 2 | Create the alias | Alias, text | Alias, text | 00D413B0 | Built. Refused with 5 if there is an alias |
| 3 | Promotion | None | New rank u8 | 00D412E0 | Built |
| 4 | Open the investment window | None | None | 00D41050 | Refused with 5 |
| 5 | Invest | Slot u8 | None | 00D41120 | Refused with 5 |
| 6 | Settle the investment | None | None | 00D41210 | Refused with 5 |
| 7 | Start a target trade | None | None | 00D415E0 | Refused with 5 |
| 8 | Finish a target trade | None | None | 00D416B0 | Refused with 5 |

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 3013 part | update | Alias, class u8, tier u8, job u8, level u8, experience u64, rank u8. Then PvP state u8, transport flag u8 and more | Read | 00A114E0 |
| 3015 player | update | With a job outfit three more u8 follow the name: job class, job tier and character level. The guild block is absent | Read. Class and tier go through the same setters as in 3013. The level is inferred: the client compares it with its own character level and shows it in the target window | 00A11850, 00A1187C, 00A118C4, 00A13970, 00A13B30, 00A0DE68, 00CE47C0, 00A0D2B0 |
| 3541 | update | Form 1 is level u8 and experience u64 | Read. Not sent, because nothing gives job experience | 00DC9270 |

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
- **Closed in the outfit.** Own stalls, consignment, the guild storage and all name changes. The client has a text for each. Guild name and title stay hidden. Party, union and trade need the same side.
- **Letters.** The client does not send a letter to an alias (00D4301A). The server knows real names only.
- When the outfit changes, the player disappears for everybody nearby and comes back one tick later. The client reads the name and guild only when a player appears.
- The database answers before the player sees a result. If the answer is lost, wallet and bag stay locked and the player is disconnected.

## Player combat

Nothing changed. Hunters and thieves cannot attack each other because of their job. Players can hurt each other only when both turned on free PvP and both are outside towns.

## Local choices

| Rule | Value |
| --- | --- |
| Alias | 1 to 12 ASCII letters, digits and underscores, like character names |
| Job level and rank | One per character, not per account |
| NPCs with a job menu | Hunters: all `*_COMMERCE1` and `NPC_SD_M_AREA_HUNTER`. Thieves: all `*_COMMERCE2` and `NPC_SD_T_AREA_THIEF`. The client names the last two. The others sell the gear of that job |
| Ten minutes after taking the outfit off | Counted in memory. A new login resets it |
| Outfits of the former traders | Cannot be put on. The client gives them no side |

## Not built

- **Job experience.** The client knows the table but not what gives experience or how much. So a character stays at job level 1 and no promotion is possible in practice. Set `character_jobs.level` by hand to test one.
- **Investment and target trade.** Rewards, times and goods are server rules that the client does not contain.
- **Twenty seconds after a fight.** The client has a message for it (`1848`). The server does not record when a fight ended.
- **Class and tier.** Two u8 in the spawn data that the client stores. They are sent as 0, for the own character and for others.
- The party window and every chat channel still use the real name.
- An alias with letters outside ASCII gets no answer, because the client sends it in its own code page.

## Test with the official client

1. Apply the migration and restart the agent. Choose hunter for one account and thief for another.
2. Log in without an alias. Put on the outfit. It must be refused.
3. Take an alias at the trader. Try to take another one. It must fail. Try the same alias with the other account. Try the name of another character.
4. Put on the outfit in town. A second player must see the alias, the right level and no guild. The player must stay visible and be able to walk.
5. Teleport and log in again with the outfit on. Check the job window and the name.
6. Try a party and a trade with a player without an outfit. Both must fail.
7. Take the outfit off and put it on again at once. The client must show the ten minute message.
8. Set the job level to 40 in the database, log in, and ask for a promotion with too little gold and with enough.
9. Leave the job with too little gold, with the outfit on, with goods in a dismissed transport and then normally.
