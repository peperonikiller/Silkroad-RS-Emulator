# Item lock

Switch: `item-lock` under `[game.systems]`, on by default. While it is off, the requests on this page are ignored without a reply. Items that are already locked stay locked.

It keeps a locked item in the bag of its character until the player unlocks it with a key. It needs the migration `20261229000007_item_lock.sql`.

**Nobody can lock an item yet.** The original sends a code by email, and this server cannot. The window opens, and a request for a code gets the text "not sent". Everything else is built and waits for the decision below. It has not been tested with the official client or against a database yet.

## Open decision: what replaces the email

Recommended: the player types the second password of the account into the code field.

- The official client already asks for this password at login, so no new window or message is needed.
- It is stored as a hash. The check must run outside the game loop, with a limit on wrong tries for each account, as the gateway does at login.
- `B583` succeeds only if the account has a second password. Otherwise the reply stays `B407`.
- The password is never logged. `LockRequest` already hides it.

Other ways are weaker. A code in the chat or in game mail protects nothing, because whoever holds the open session reads it too. No code at all has the same problem. Email needs a mail service and a confirmed address for each account.

In the code, the decision replaces `Codes::Closed` in `game/item_lock.rs`.

## Messages

"Read" means that the layout was read completely from the client function at the given address. All numbers are little endian. "Text" is a byte string with a u16 length. Slots are raw bag slots, so the first bag slot is 17.

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `7581` | Request | u8 slot of the lock or key | Read | `00885220` |
| `B581` | Reply | u16 `1` and u8 slot, or u16 `2` and u16 error. Success opens the window | Read | `00E05C20` |
| `7583` | Request | Empty. Asks for a code | Read | `00F4AAB0`, `00F4C2A0` |
| `B583` | Reply | u16 `1`, or u16 `2` and u16 error. Success opens the code field and starts a countdown of 7200 | Read. The unit is inferred to be seconds | `00DFA040` |
| `7580` | Request | u8 tool slot, u8 target slot, text with the code | Read | `00D48050` |
| `B580` | Reply | `1`, u8 tool slot, u32 tools left in that slot, u8 target slot, or `2` and u16 error | Read | `00DFD890` |
| `3585` | Request | Empty. The player closed the window. No reply | Read | `00D3E2A0` |
| `B034` | Push | The complete target item, sent before `B580` | Read | `01061B20` |

`B580` does not change the lock icon. Only a complete item does, so the server sends one first. In an item, the lock is one bit in the group for binding (`01061B20`).

The error texts are category 1 in `00CDE110`: `181E` busy, `1907` wrong code, `1908` cannot be locked, `1909` not locked, `B407` code not sent, `B408` time over, `190A` item is locked. In `B580`, any error but `1907` closes the window.

## Rules

- Items `38258`, `40615`, `41802` and `43676` lock. Items `38259`, `40616`, `41803` and `43677` unlock. Each use takes one.
- Only equipment and avatar items in the bag can be locked. The client accepts the same two classes (`00F4B000`).
- The tool, the lock and the item are one transaction. The player sees the result after the commit.
- A locked item can be moved in the bag and worn. It is still in the possession of the player.

Every way out of the bag asks `item_lock::check` or leaves locked items out:

| Way | Place |
| --- | --- |
| Drop, also through a pet | `public_drop.rs` |
| Sale to a merchant | `merchant.rs` |
| Storage and guild storage | `chest.rs` |
| Pet bag | `companions/pet.rs` |
| Exchange, stall, consignment | `exchange/settlement.rs`, `stall/settlement.rs`, `consignment` |
| Alchemy, sockets, upgrades, dismantling | `alchemy.rs` |
| Crafting | `crafting/mod.rs` |
| Avatar options | `avatar_options.rs` |

`Inventory` itself also refuses to take a locked item out or to reduce its stack. That covers item use, quest hand-in and any later feature. Player mail cannot carry items from players.

## Local choices

- Five wrong codes close the window.
- A locked item can still be repaired and can lose durability.

## Unknown

- Whether the original lets a locked item go through alchemy. The server refuses it, because alchemy can destroy the item.
- Whether a locked item drops when its owner dies. No such rule exists on this server.

## Test with the official client

1. Apply the migration. Give a test character a lock `38258` and use it. The window should open.
2. Ask for the code. The client should show the text for `B407`.
3. On a disposable database, set `locked` for one sword of the character. Log in. The sword should show the lock icon.
4. Try to drop, sell, store, trade, sell in a stall, consign and enchant it. Each must be refused with a text, and the sword must stay.
5. Move the sword in the bag, wear it and take it off. Log out and return. The icon must still be there.
6. After the decision: lock and unlock an item with the right code, a wrong code and after closing the window.
