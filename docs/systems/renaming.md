# Name changes

Switch: `renaming` under `[game.systems]`. Migration `20261227000017_mail_sender.sql` adds the character ID of the sender to letters.

A player can change the name of their character, and a guild master the name of the guild. Both cost one permit. The Premium Service Manager in the towns (`NPC_CH_EVENT_KISAENG2`) shows both menu entries while the switch is on.

## Messages

Both layouts were read from the 1.696 client.

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| 7517 | Client to server | `u8 kind, u8 step, u32 npc`, then `String name` in step 2 | 00D2B060 (step 1), 00D29F20 (step 2), 00D2A770 (step 3) |
| B517 | Server to client | `u8 kind, u8 step, u8 1`, then `String name` in step 2, or `u8 kind, u8 step, u8 2, u16 error` | 00DB7560 |

Kinds: 1 character, 2 guild, 4 job alias. The menu entries are bits 34, 35 and 36 of the NPC.

| Step | Meaning | What the client does with a success |
| --- | --- | --- |
| 1 | Start | Opens the window for the name |
| 2 | Check this name | Asks "Will you change the name to ...?" |
| 3 | The player agreed | Nothing |

| Error | Client text |
| --- | --- |
| 1, 2, 8406 | No permit |
| 8407 | Character name unavailable |
| 8408 | Guild name unavailable |
| 8410, 8416 | In a party, in party matching or selling by consignment |
| 8412 | Only the guild master |

## Rules

- The name is checked in step 2 and again in step 3. In step 3 the permit is taken and the name changed in one transaction.
- Character names follow the rules for new characters. A name must be unique on the server, also against characters that are being deleted. Guild names follow the rules for new guilds, with at most 12 characters because the window takes no more.
- A player in a party, listed for party matching or with an open invitation cannot change the character name.
- The same is true while the character has consignment listings. The transaction checks this again. A sold listing counts until its gold is collected.
- Only the name from the last check can be confirmed, once. The NPC must be selected and close.
- If the result of the transaction is unknown, the bag stays locked and the player is disconnected.

## Where names are used

- Letters store the name and the character ID of the sender. The name is changed in the same transaction, so that an answer reaches the right player.
- The limit of 10 letters from one account in a mailbox counts by character ID. A new name does not reset it, and whoever takes the old name does not inherit it. Letters from before the migration have no ID, because it is not certain who wrote them. They do not count for this limit.
- The list of spent guild points stores the name of the spender. It is changed in the same transaction.
- Friends, guild members, block lists, academies, votes and consignment listings are stored by character ID and need no change. Alliances are stored by guild ID.
- Guild members who are online get the guild list again with the new name of the guild or of the member. With `guild-extras` on, the allied guilds get it too, and players nearby see the new guild name at once (`30FF`). During a vote for a new master the list waits until the vote ends.

## Local choices

- After a character name change the server ends the session. No message is known that renames a character in a running client. The next login shows the new name everywhere.
- A trade, an own or visited stall, the open guild storage and a vote for a new master in the own guild also stop a character name change. They use error 8410, whose text names only the party, party matching and consignment. After a crash the storage lease can stop it for up to five minutes.
- A guild can be renamed during a vote.
- Changing only upper and lower case of the own name is allowed.
- If the database fails, the player sees the text for an unavailable name.
- Requests from a dead player, from too far away or while the bag is being saved get no answer, because the client has no text for them.

## Known gaps

- Friends who are online see the old name until their next login.
- Academy members who are online see the old name until the academy list is sent again.
- With `guild-extras` off, players nearby see the old guild name until the member leaves their view.
- Kind 4, the job alias. The server has no aliases, so the NPC does not offer it and requests stay unanswered.
- The errors for job suits, guild wars and fortresses, because the server has none of them yet.

## Test with the official client

1. Turn the switch on. Give a character `ITEM_MALL_CHANGE_NAME` and select the Premium Service Manager.
2. Choose the character name change. Enter a name that exists. The client must say that it is unavailable, and the permit must stay.
3. Enter a free name and refuse the question. The permit must stay.
4. Do it again and agree. The session ends. The character list and the world must show the new name, and one permit must be gone.
5. Answer a letter that the character sent before. It must arrive.
6. Repeat with `ITEM_MALL_CHANGE_GUILD` as guild master with a second member online. Both guild windows must show the new name without a new login. With `guild-extras` on, a third player nearby must see it above both characters.
7. Register an item for consignment and try the character name change. The client must refuse it. Take the item back and try again.
