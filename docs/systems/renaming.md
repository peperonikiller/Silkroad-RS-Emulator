# Name changes

Switch: `renaming` under `[game.systems]`, on by default. Migration `20261227000017_mail_sender.sql` adds the character ID of the sender to letters.

A player can change the name of their character or their job alias, and a guild master the name of the guild. Each costs one permit. The alias also needs the switch `jobs`. The Premium Service Manager in the towns (`NPC_CH_EVENT_KISAENG2`) shows the menu entries while the switch is on.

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
| 8409 | Not while the job outfit is worn |
| 840A | Alias unavailable |
| 840B | No job or no alias |
| 8410, 8416 | In a party, in party matching or selling by consignment |
| 8411 | No new guild name while the job outfit is worn |
| 8412 | Only the guild master |
| 8413 | Not during a guild war or a fortress war |
| 8414 | Not while the guild holds a fortress |

## Rules

- The name is checked in step 2 and again in step 3. In step 3 the permit is taken and the name changed in one transaction.
- Character names follow the rules for new characters. A name must be unique on the server, also against characters that are being deleted. Guild names follow the rules for new guilds: 2 to 12 letters, digits or underscores, a letter first.
- A player in a party, listed for party matching or with an open invitation cannot change the character name.
- The same is true while the character has consignment listings. The transaction checks this again. A sold listing counts until its gold is collected.
- The client sends one byte for each letter in its own code page. The server cannot know which one that is. A name with such letters gets the usual answer for an unusable name (`8407`, `8408` or `840A`), and the permit stays.
- Only the name from the last check can be confirmed, once. The NPC must be selected and close.
- **Alias.** The character needs a job and an alias. The new alias follows the rules for a first alias and must differ from every other alias and character name on the server. A new character name must differ from every alias in the same way.
- After a new alias the player stays in the game. The server sends the success and then `B533` with action 2, which sets the alias in the client (00DC89C0). Others see it when the outfit is put on.
- If the result of the transaction is unknown, the bag stays locked and the player is disconnected.
- A guild at war keeps its name (`8413`). The same is true while it fights in a fortress war. An application for a later war does not matter. The owner of a fortress gets `8414` (00DB845F). Both are checked again in the transaction.
- A new character cannot take a name that somebody uses as an alias.

## Where names are used

- Letters store the name and the character ID of the sender. The name is changed in the same transaction, so that an answer reaches the right player.
- The limit of 10 letters from one account in a mailbox counts by character ID. A new name does not reset it, and whoever takes the old name does not inherit it. Letters from before the migration have no ID, because it is not certain who wrote them. They do not count for this limit.
- The list of spent guild points stores the name of the spender. It is changed in the same transaction.
- Friends, guild members, block lists, academies, votes and consignment listings are stored by character ID and need no change. Alliances are stored by guild ID.
- Guild members who are online get the guild list again with the new name of the guild or of the member. With `guild-extras` on, the allied guilds get it too, and players nearby see the new guild name at once (`30FF`). During a vote for a new master the list waits until the vote ends.
- Friends and academy members who are online see the new name when its owner logs in again. The friend list is sent again without its groups: the client empties only its friends (`0070E620`) and keeps the groups (`00707C80`). The academy gets the change `3C80` kind 5.

## Letters outside ASCII

The official client writes typed names in the code page of the player's system (`00822E80`, `WideCharToMultiByte` with code page 0). The server cannot know which one that is. It reads ASCII and UTF-8, and every other byte becomes U+FFFD (`TypedText` in `silkroad-protocol`). No name on the server has that letter, so the request gets the refusal that it always had for a wrong or unknown name. Before, the server dropped the whole request and the client got no answer.

This applies to the names in `7001`, `7007`, `7025` (recipient), `70DE` (recipients), `70F0`, `70F3`, `70F4`, `7110`, `7117`, `7256`, `7302`, `730D`, `7473`, `7476`, `7504`, `7505`, `7517`, `7533`, `7602`, `750C` and `750D`.

Chat lines, stall texts and the advertisements of parties and academies come in UTF-8 (`005982D0`). Letters, notices and the name of a friend group come in UTF-16. They were not affected.

## Local choices

- After a character name change the server ends the session. No message is known that renames a character in a running client. The next login shows the new name everywhere.
- A trade, an own or visited stall, the open guild storage and a vote for a new master in the own guild also stop a character name change. They use error 8410, whose text names only the party, party matching and consignment. After a crash the storage lease can stop it for up to five minutes.
- A guild can be renamed during a vote.
- The outfit also stops a new alias with 8409. The client text for it names the character name only.
- Changing only upper and lower case of the own name is allowed.
- If the database fails, the player sees the text for an unavailable name.
- Requests from a dead player, from too far away or while the bag is being saved get no answer, because the client has no text for them.

## Known gaps

- With `guild-extras` off, players nearby see the old guild name until the member leaves their view.
- A character and an alias with the same name that are created in the same moment can both pass. Their checks do not wait for each other.

## Test with the official client

1. Give a character `ITEM_MALL_CHANGE_NAME` and select the Premium Service Manager.
2. Choose the character name change. Enter a name that exists. The client must say that it is unavailable, and the permit must stay.
3. Enter a free name and refuse the question. The permit must stay.
4. Do it again and agree. The session ends. The character list and the world must show the new name, and one permit must be gone.
5. Answer a letter that the character sent before. It must arrive.
6. Repeat with `ITEM_MALL_CHANGE_GUILD` as guild master with a second member online. Both guild windows must show the new name without a new login. With `guild-extras` on, a third player nearby must see it above both characters.
7. Register an item for consignment and try the character name change. The client must refuse it. Take the item back and try again.
8. With `jobs` on, give a hunter with an alias `ITEM_MALL_CHANGE_JOB_NAME`. Try it with the outfit on. The client must refuse. Take the outfit off, choose a new alias, and put the outfit on. Others must see the new alias.
