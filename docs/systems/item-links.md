# Item links in chat

Switch: `item-links` under `[game.systems]`, on by default. A player holds Ctrl and clicks a bag item to put it into the chat line. Readers can open the item from the chat window.

## Messages

| ID | Direction | Layout | Evidence | Client |
| --- | --- | --- | --- | --- |
| `7505` | request | u32 bag position (the first is 17), text item name | Read from the client | `00C8ACB8` |
| `B505` | reply | u8 1, u64 link ID, text name; or u8 0, u16 code | Read from the client | `00DBDFA0` |
| `7504` | request | u8 chat kind, text recipient (kind 2 only), u8 count, one u64 link ID each | Read from the client | `00A745F9`, `00CFD0D8` |
| `B504` | sent | u8 1, u8 count, rows of u64 link ID and item | Read from the client | `00DBDE10` |
| `7025` | request | u8 kind, u8 index, u8 number of links, u8, text recipient (kind 2 only), UTF-8 text with a u16 number of bytes | Read from the client | `00A75A21` |

The item in `B504` is read by `01062340`, the reader that also serves stall goods. In the chat text a link is the character 2, the decimal link ID and the character 3 (`00AE20C0` writes it, `00CEB3A0` parses it). After `B504` the client draws its chat windows again (`00A7A700`).

The third byte of `7025` is a count. The server read it as yes or no before, and dropped every line with two or three links. This is corrected for every configuration.

The text of `7025` and `3026` was written and read as UTF-16 before. Every line from the official client then failed to decode, which closes the connection. Both now use UTF-8 with a byte count (`005982D0`, `0087A4E0`, `00A0BB40`, `005986D0`). The Rust client shares these types, so rebuild it together with the server.

## Rules

- Only items in the player's own bag can be linked, at most three in a line.
- A link shows the item as it was when the link was made.
- The server keeps the announced links until the chat line arrives. It then sends the items to exactly the players who receive the line, just before the line itself. The writer gets them too.
- A link in a line stays only if the writer made it and announced it for this kind of chat and recipient. Every other mark loses its control characters, as before.
- A line on a [global chat scroll](global-chat.md) works the same way. Its `7504` has kind 6.
- The chat limits for length, rate and permission stay the same.
- Links are not stored. They end with the session of the writer. Readers keep what they already received.

## Inferred

- `B504` goes to the readers of the line. The client reads it at any time and has no other way to learn about foreign items.
- The items come before the line. The client also draws a waiting line again when they come later.

## Local choices

- Link IDs start at 1,000,001. Titles use the same mark in a line, and the client looks for an item first (`00CEB3A0`). An item link never has the number of a title.
- The last 16 links of a player stay usable. Six links can be made at once, then one every second.
- Links work in every chat kind that the server passes on. The client has a text that limits them to global chat and whispers for some accounts. That rule is not applied.

## Unknown

- The codes for the failure of `B505`. The client reads the code and shows nothing.
- Nothing else is open. `7602` with a first byte of 2 links titles in the same way. See [titles](titles.md).

## Test with the official client

1. Log in A and B next to each other.
2. A holds Ctrl and clicks an item in the bag. The name appears in the chat line of A.
3. A sends the line. A and B see the item name. B clicks it and sees the item.
4. Repeat with three items in one line, then with a whisper.
5. A moves the item away and B clicks the old link again. It still shows the item.
