# Guild and alliance crests

Switch: `guild-crests` under `[game.systems]`, on by default. It needs the switch `guild-extras`. While it is off, the requests are ignored without a reply, the items are not sold and all crests are hidden. Migration `20261229000015_guild_crests.sql`.

A guild master registers a picture with an item. Clients ask for pictures that they have no file for. No separate file server is needed. The database integration test verifies registration, permissions, deletion and lookups across allied guilds. A live registration and second-client visual check are still pending.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `704C` with a register item | Request | u8 slot, 4 bytes item type, then exactly 256 bytes of picture. The type is the packed word of the item. Its low four bits are flags, for example of cash items. The server compares only the type and answers with the whole word | Read | `0088841B` |
| `704C` with a delete item | Request | u8 slot, 4 bytes item type | Read | same |
| `B04C` | Reply | as for every other item. The client shows its own text for the success | Read | |
| `3257` kind `1` | Push | u8 kind, u32 guild, text guild name, u32 crest number | Read | `00DE3310` |
| `3257` kind `2` | Push | u8 kind, u32 alliance, u8 count and texts of the guild names, u32 crest number | Read | `00DE3310` |
| `766C` | Request | u8 `1` guild or `2` alliance, u32 guild. It is the guild for both kinds, never the alliance | Read | `009C2970`, `009C2D9D`, `009C2C1A` |
| `B66C` | Reply | u8 `1`, u8 kind, u32 crest number, 256 bytes, text guild name | Read. Any other first byte is ignored | `00DC7F70` |
| `3101`, `3102`, `30FF`, spawn | Push | They carry the crest numbers, 0 for none | Read | `00712190`, `007116F0`, `00DB69E0`, `00A114E0` |

`347F` is not a crest request. It is the answer to an academy question (`0087BE4A`, `0087BEA3`), see [academy.md](academy.md).

A picture has 16 by 16 pixels. Each byte is a number in a palette of the client, so every value is valid. The client reads `guildmark.bmp` or `unionmark.bmp` from its folder and converts it.

| Item | Purpose | Parameters | Price |
| --- | --- | --- | --- |
| 9268 | Register a guild crest | 1, 1 | 1,000,000 gold and 20,000 guild points |
| 9269 | Delete a guild crest | 1, 2 | the same |
| 9270 | Register an alliance crest | 2, 1 | 2,000,000 gold and 30,000 guild points |
| 9271 | Delete an alliance crest | 2, 2 | the same |

Parameters: target 1 guild or 2 alliance, action 1 register or 2 delete. The guild managers sell them. Prices are from the client data.

## Rules

- The item in the bag decides what happens. The server accepts a picture of exactly 256 bytes with a register item, and no extra bytes with a delete item.
- Only the guild master can use the items. For an alliance crest the guild must lead the alliance.
- A guild crest needs guild level 4, an alliance crest needs level 5 of the leading guild (`SRO_GGW_GDG_CREST`). The level is read in the same transaction. Older crests of smaller guilds stay and can be deleted.
- An old crest must be deleted first, as the client says. Deleting without a crest is refused. A refused item stays in the bag.
- Crest and item are one transaction. The bag is locked until its result is known. If it stays unknown, the player is disconnected and loads the stored state.
- Every picture gets a new number, so no client shows an old file.
- Members get the new number at once with `3257`, and players nearby with `30FF`.
- `766C` is answered from the database without waiting in the game loop. Anybody can ask for any crest, because everybody can see it. A crest that does not exist gets no answer.
- The request for an alliance crest names one guild. The answer has the crest of its alliance and the name of that guild, because the client looks for this name (`009C2760`).
- The client stores the crest number before it asks and does not ask for the same number again (`009C2970`). So a request above the limit waits, and a read that failed is repeated.
- The crest disappears with its guild or alliance.

## Local choices

- An account can use two crest items in a row and then one in five seconds. It gets 60 pictures at once and then two in a second. Up to 256 more requests wait for each player, each crest once. Requests above that are dropped.
- A picture is read up to four times, five seconds apart, when the database fails.
- All refusals use the general item text `1803`, or `181E` while the bag is busy. The client checks the common mistakes itself.
- The server does not judge what a picture shows. To remove one, delete its row in `local_guild_crest` or `local_alliance_crest` and restart the agent.

## Left unhandled

| ID | Layout | What is missing |
| --- | --- | --- |
| `74F8` | u8 slot, sent for an item whose data field `28C` is 5 (`0088714A`). Reply `B4F8` (`00DE4DE0`) | Its purpose is not known. It has nothing to do with crests as far as the code shows |

## Test with the official client

1. The guild needs level 4. Below that the item is refused and stays. Put a 24 bit bitmap with 16 by 16 pixels as `guildmark.bmp` into the client folder. Buy item 9268 at a guild manager as the master and use it.
2. The crest must appear in the guild window and above the members, also for a player of another guild.
3. Log in with a client that has never seen it. It must load the picture.
4. Use a second register item without deleting the old crest. The item must stay.
5. Delete the crest and register another picture. Every client must show the new one.
6. Repeat it with item 9270 as the master of the leading guild, then as the master of another allied guild. The second one must be refused. The crest must appear above the members of every allied guild.
