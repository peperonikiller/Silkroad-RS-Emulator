# Block lists

Switch: `block-list` under `[game.systems]`. Migration: `20261227000005_block_list.sql`.

A character can refuse letters, whispers and party matching applications from named players. The lists stay with the character.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| 730D | Client to server | `u8 list, u8 action, text name` | Read from the client | 00D3CB10 |
| B30D | Server to client | `u8 list, u8 action, u8 result`, then `text name` for result 1 or `u8 error` for any other result | Read from the client | 00DF8BF0 |
| 3013 | Server to client | After the hot keys: three lists, each `u8 count` and that many names. Then `u32, u32, u8, u8` and the attendance events | Read from the client | 00DD82D0, 00DDCF90, 00DD9840 |

Lists: 0 letters, 1 whispers, 2 party matching. Actions: 0 add, 1 remove.

Errors: 1 failed, 4 yourself, 5 no such character, 6 already on the list, 7 list full.

The three lists in 3013 replace fields that the server used to call `auto_hp`, `auto_mp`, `auto_pill`, `potion_delay` and `blocked_players`. With empty lists the message has the same bytes as before.

## Rules

- The server checks the name, stores the change and only then answers.
- Entries point to the character and not to the name. A renamed player stays blocked, and the new name shows after the next login.
- A blocked whisper gets code 2006. The client shows that the whisper function of the other player is off.
- A blocked letter gets the same answer as a letter to an unknown name.
- A blocked application gets reason 2C2D: "You cannot submit a request to this party to join it."
- Letters from the server itself, such as rewards, are not affected.

- A blocked whisper with item links does not bring the items either.
- Invitations to a union, an alliance, an academy, a stall or a guild recall are not affected. The client has no list for them.

The client saves its blocks for friend, guild and trade invitations and for all chat on the player's computer and applies them there. No message about them reaches the server, so the server has nothing to do.

## Local choices

- 50 names per list (`LIST_LIMIT`). The client only has a text for a full list, no number.
- One change at a time per player. A second one while the first is being stored gets error 1.

## Unknown

- The meaning of the `u32, u32, u8, u8` after the lists. The server keeps its old values.
- After the attendance events the reader at 00DD8EED asks for one more byte. The server does not send it and login works. Check this with the official client if login ever stops there.

## Test with the official client

1. Turn the switch on and log in with A and B.
2. As B, open the block list, add A to the whisper list and see the name appear.
3. As A, whisper B. A sees that B's whisper function is off. B sees nothing.
4. Add A to the letter list. A sends B a letter and gets a failure. B's mailbox stays as it was.
5. As B, list a party and block A for party matching. A applies and sees the refusal.
6. Log B out and in. All three names are still there. Remove them and repeat step 3.
