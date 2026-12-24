# Academy

Switch: `academy` under `[game.systems]`, on by default. Migration: `20261227000007_academy.sql`.

One guardian leads up to two assistants and five apprentices. The academy has a member list, a notice and one listing in the matching window. It survives restarts.

## Messages

All layouts were read from the 1.696 client. Every reply starts with `u8 1` for success or `u8 2, u16 error`.

| ID | Direction | Layout | Client address |
| --- | --- | --- | --- |
| 7470 / B470 | Found | `u32 npc` / success adds the academy, failure 681C adds `u32` | 00D421C0 / 00E002B0 |
| 7471 / B471 | Disband | Empty / failure 681D adds `u32` | 00D3DFC0 / 00E003C0 |
| 7472 / B472 | Invite | `u32 target` | 00D407B0 / 00DFD820 |
| 7473 / B473 | Ban | `String name` | 00D3C850 / 00DF5770 |
| 7474 / B474 | Leave | Empty | 00D41C70 / 00DFE510 |
| 7475 / B475 | Graduate | `u8 rating` | 00D3FB90 / 00E004A0 |
| 7476 / B476 | Force graduation | `String name` | 00D3F0A0 / 00E00440 |
| 7477 / B477 | Notice | `String title, String text` | 00D3C3D0 / 00E02740 |
| 747A / B47A | Publish listing | Form / form and `u32` | 00D47590 / 00DE68B0 |
| 747B / B47B | Edit listing | Form / form | 00D49D00 / 00DEBA40 |
| 747C / B47C | Delete listing | `u32 listing` / `u32 listing` | 00D3DE60 / 00DE23C0 |
| 747D / B47D | List page | `u8 page` / pages, page and rows | 00DE5150 |
| 747E / B47E | Apply | `u32 listing` / `u8 outcome` | 00D41860 / 00DE6A30 |
| 747E / 347F | Question to the guardian and the answer | See `academy.rs` | See `academy.rs` |
| 3C81 | Whole academy | See `AcademySnapshot` | 00E08BB0 |
| 3C80 | One change | `u8 type`, see `AcademyUpdate` | 00E00910 |
| 3080 | Invitation | `u8 9, u32 inviter, String name` | See `party.rs` |

A form is `u32 listing, u32 academy, u8 kind, String text`. Kind 1 looks for apprentices, 2 for assistants. The exact layouts and byte tests are in `crates/silkroad-protocol/src/academy.rs` and `academy_tests.rs`.

These parts are inferred:

- The order of the fields inside the 16 byte times. No reader for them was found in the client.
- Fields named `unknown` in the code. The server sends 0. The client stores them, and no use was found.
- The extra `u32` in B470 and B471. The client reads and ignores it. The server sends the seconds that are left.

## Rules

From the guide and the messages of the client:

- Founding needs level 60 and 100,000 gold, at a storage keeper.
- Apprentices are at most level 39, assistants 40 to 59.
- The academy can be disbanded after 7 days. The former guardian must then wait 7 days to found another.
- Members can leave 24 hours after joining. Apprentices then wait 24 hours before joining again, assistants 72 hours.
- The guardian can ban a member 24 hours after they joined, and not while a listing is open. After banning an apprentice, no apprentice can join for 24 hours.
- Apprentices graduate from level 40, assistants from 60. The guardian can force it one level later.
- Disbanding is not possible while a listing is open.

The server checks membership, role, level and waiting times in the database, right before the change. The fee and the new academy are stored together. If the result is unknown, the player is disconnected and nothing is shown.

When a deleted character is finally gone, its place is free. If it was the guardian, the assistant who joined first takes over. Without an assistant the academy closes.

## Local choices

- The highest level that a player has reached counts for joining and graduating.
- Only the guardian changes the notice and the listing. Limits: 64 characters for the title, 1000 for the text, 50 for a listing.
- The assistant who takes over may be below level 60.
- An invitation or application ends after 30 seconds. A guardian answers one application at a time.
- A listing is only shown while its guardian is online. Ten rows per page.
- Positions are sent every 2 seconds.
- Academy chat: a line that starts with `&` (chat kind 16, written by 00A728C0, read by 00D9A3D0 as sender and UTF-8 text). It goes to all online members. No rank is needed, because the client only checks that the writer is in an academy (0070F550). Clean-up, length, rate and item links are those of every other channel, and the block list has no effect, as in the guild chat. Without an academy the writer gets the failure code 3.

## Not handled

- 7478, the ranking, and the honour points and grades. The guide names some values, but not the evaluation points that order the list. The native grade is always 0. [Local Honor and graduation testing](../academy.md) uses an optional ledger and simulated effects.
- 7483, the academy buff. The guide describes it, but the meaning of the wire values and how the stored time is spent are not established.
- The rating in 7475 is read and not kept, because its effect is unknown.
- The honour shop.
- Error texts for job suits. The academy does not look at the outfit.

## Test with the official client

1. Run the migration. Log in with a level 60 character that has 100,000 gold, and with one below level 40.
2. Found an academy at a storage keeper. The gold must drop by 100,000 and the window must list the guardian.
3. Invite the second character. Decline once, then accept. Both windows must list both members.
4. Change the notice. Log the second character out and in. Its line must turn grey and back, and the notice must still be there.
5. Publish a listing for apprentices. Apply with a third character, accept, then delete the listing.
6. Try to leave, to ban and to disband. Each must be refused with the text for its waiting time.
7. Restart the server. The academy must be unchanged.
8. Write `&hello` with the guardian and with an apprentice. All members must see it, and nobody else.
