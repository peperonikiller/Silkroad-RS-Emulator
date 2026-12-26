# Global chat scrolls

No switch. One scroll sends one line to every player. Items with type 3,3,3,5 (`24639` and others) write in yellow. Items with type 3,3,3,22 are the "VIP" scrolls, whose lines should have another colour.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `704C` | Request | u8 slot, 4 bytes item type, u8 number of linked items, u16 number of bytes, UTF-8 text | Read from the client | `00889000`, called at `00CFD2A1` |
| `7504` kind `6` | Request | Comes just before it if the line has linked items, see [item links](item-links.md) | Read from the client | `00CFD0D8` |
| `B04C` | Reply | As for every other item | Read from the client | `00DAC547` |
| `3026` kind `6` | Push | text sender, UTF-8 text. Yellow | Read from the client | `00D9A55B`, `00DB3C2B` |
| `3026` kind `19` | Not sent | The same layout in pink (`FF32E6`) | Read from the client | `00D9A55B`, `00DB3C3A` |

The u8 before the text is the number of links: the same value that `7504` carries.

**Open:** kind 19 is probably meant for the VIP scrolls. Their description promises a special colour, and no other sender of kind 19 is known. Nothing proves it, and the Rust client cannot read kind 19, so for now these lines are yellow too.

## Rules

- The text gets the same clean-up as every other line. It has at most 100 characters, as in the input field of the client (`00CFD6AB`). A link counts as nothing, because the client shows a name there.
- Exactly one scroll is taken, after all checks. A refused line costs nothing.
- The line goes to every player who has loaded, the writer included. The client does not show its own line by itself.
- `ChatTarget::Global` in `7025` stays refused. Nobody can write to everybody without a scroll.
- The writer must be alive (`1889`), loaded and not trading (`181E`). There is no rule on level, job or place, because neither the client nor the item text names one.

| Refusal | Text of the client |
| --- | --- |
| `183E` | The item is unusable. Used for an empty, too long or damaged text. The client has no better one |
| `185B` | Still have time to reuse the item |

## Block list

The server lists have only letters, whispers and party matching. The client hides global lines of a blocked name by itself (`00D9A673`), so the server has nothing to check.

## Local choices

- Six lines at once, then one each second for each account, as in the other channels. The client itself waits 100 ms (`014A1534`).

## Test with the official client

1. Give player A a stack of item `24639`. Use one and write a line. A and B, who is in another town, both read it in yellow. The stack has one less.
2. Write a line with a linked item. B clicks it and sees the item.
3. Repeat with a VIP scroll (`42682`).
4. Use a scroll in the frame after dying. It is refused and stays.
5. B blocks A for all chat in the client. B no longer reads the lines of A.
