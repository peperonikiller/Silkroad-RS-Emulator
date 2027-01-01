# Academy

Switch: `academy` under `[game.systems]`, on by default. Migrations: `20261227000007_academy.sql`, `20261228000003_academy_rewards.sql` and `20261230130000_academy_honor.sql`.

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
| 747A / B47A | Publish listing | Form / form and `u32 graduates` | 00D47590 / 00DE68B0 |
| 747B / B47B | Edit listing | Form / form | 00D49D00 / 00DEBA40 |
| 747C / B47C | Delete listing | `u32 listing` / `u32 listing` | 00D3DE60 / 00DE23C0 |
| 747D / B47D | List page | `u8 page` / pages, page and rows | 00DE5150 |
| 747E / B47E | Apply | `u32 listing` / `u8 outcome` | 00D41860 / 00DE6A30 |
| 747E / 347F | Question to the guardian and the answer | See `academy.rs` | See `academy.rs` |
| 7478 / B478 | Honor ranking | `u32 npc` / `u8 count`, rows of `u32 rank, u8 grade, String name, u8 level, u8 highest level, u32 graduates, String guild` | 00D3C550 / 00E00500 |
| 7483 / B483 | Pass the cumulated buff on | Empty / `u8 type`, see `AcademyShares` | 00866276 / 00DFFCB0 |
| 3C82 | Own cumulated buff | `u8 type`, see `AcademyTraining` | 00E00090 |
| 3C81 | Whole academy | See `AcademySnapshot` | 00E08BB0 |
| 3C80 | One change | `u8 type`, see `AcademyUpdate` | 00E00910 |
| 3080 | Invitation | `u8 9, u32 inviter, String name` | See `party.rs` |

A form is `u32 listing, u32 academy, u8 kind, String text`. Kind 1 looks for apprentices, 2 for assistants. The exact layouts and byte tests are in `crates/silkroad-protocol/src/academy.rs` and `academy_tests.rs`.

These parts are inferred:

- The order of the fields inside the 16 byte times. No reader for them was found in the client.
- The number of graduates in a listing. The window has a column for it. The reply to a new listing carries it once more for the own row: `00D75FB0` stores it in the field that `00DE5150` fills for the others.
- Other fields named `unknown` in the code. The server sends 0. The client stores them, and no use was found.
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

## Member list icons in iSRO 1.696

The Guardian has a dedicated row. The 1.696 client reads the academy’s
`honor_grade` at offset +0x30 and always requests
`interface/ifcommon/com_honor_level_%d.ddj` (00A4CF69). The same texture family
appears in matching and the honor list. A new, unranked academy sent with zero
showed a white square and the running client requested `com_honor_level_0.ddj`.
Both reference and installed packs have only 1–5. Use star 5 when unranked.
This is a local display choice. The leaderboard place stays zero and grants no
honor buffs.

The general member slots use a different family, `com_icon_level_%d.ddj`.
The client derives the number from role and highest level. Apprentices use
1–4 for levels 1–10, 11–20, 21–30 and 31+. Assistants use 5 for levels
40–49 and 6 for 50+. The internal role index 7 selects the Guardian label.
Adding a seventh member texture did not change the Guardian row. No client
pack edit is needed.

## Honor points

- A graduate who joined below level 30 brings the guardian 40 minus the joining level, and each assistant a tenth of that. Each apprentice counts once.
- An assistant who leaves loses 10 points. Disbanding resets the points and the evaluation of the guardian.
- The points are part of each member record: the `u32` at offset 54h, which the character window (C) prints as "Honor Point" (00C0D50D). 3C80 kind 5 with sub-kind 3 changes them (00A4C409).

Before `20261230130000` the points were the sum of a ledger. The migration copies that sum into `local_academy_standing`, which can also fall. The ledger stays as a record.

## Ranking

A storage keeper has two more menu entries: 2Dh founds an academy and 2Eh asks for the ranking. The client turns the pages itself.

From the guide: the first 50 guardians are listed, more than 10 evaluation points are needed, and the list changes at 12:00 AM. The places 1 to 5, 6 to 15, 16 to 30 and 31 to 50 have the grades crown, gold, silver and bronze, which are 1 to 4 on the wire. The server uses the remaining star (5) for the unranked display.

The same places give the guardian the honor buffs 20163 to 20160, see [the effects](../academy.md#disposable-guardian-rank-test).

3C80 kind 12 changes the grade. The client rejects 0 (00E02465), so losing a place sends the star (5) in the same update.

Local choices:

- The guide does not say how many evaluation points an answer gives. The five answers in the graduation window are 0 (very disappointed) to 4 (very satisfied) on the wire (00A4ECD8). The server adds that number. A forced graduation adds nothing.
- Guardians with the same evaluation are ordered by graduates, then by character ID.
- Midnight is the local time of the server. The agent looks for a new day once a minute. If the server was down, the list is made at the next start.

## Honor shop

Nine storage keepers sell honor goods. Every package has two prices, gold and honor points. The tooltip of the client lists every price (00C661D0), so the server takes both, like guild goods. The points are checked again in the transaction that stores the item and the gold. Without enough points the answer is 18D4, "insufficient amount of honor points" (00CDF3ED).

- Only members of an academy can buy. A former member keeps the points and can use them in the next academy. Local choice.
- A new weapon has five repairs, so the option `MATTR_REPAIR` starts at 6. Observed in 1.696: the shop shows "Available Number of Repair (5Time/times)", and so does the weapon in the bag after the purchase, before the server has sent any option. Two weapons of level 66 were checked. All honor packages carry the same parameter `3 << 16`, whose meaning is still open.
- Observed in 1.696: the menu entry "Purchase/ Sell Honor Items" of a storage keeper appears for the guardian. An apprentice with 500 points does not get it (00D17FA5 asks 0070F740 with the name of the player). An assistant was not tried. The server still accepts every member.

## Buffs

An apprentice cumulates points from monsters for a day. An hour after the first point the icon can be clicked to pass the buff on. A fifth goes to the guardian, the rest comes back to the apprentice. Both can use this accumulated buff for a day: each monster takes 10 points and gives 10% more experience. The guardian must be online. A buff ends when the member who passed it on or the owner leaves the academy, also by graduation.

The guide gives the day, the hour, the shares, the 10 points and the 10%. Local choices:

- A monster also adds 10 points. The guide only says that hunting adds points.
- Only monsters that give experience count, also from the party. 10% is taken from the experience before scrolls. At the highest level nothing is used.
- A cumulated buff that is over a day old stops growing, but can still be passed on.
- Passing on again adds the points to what is left and starts the day again. With several buffs, the one that ends first is used.
- The points are saved every 30 seconds and at logout. A crash can lose the last half minute.

3C82 looks up the own member entry and does not check the result (00E00090), so it may only be sent while the client knows its academy. The server clears both buffs before it sends a farewell.

## Local choices

- The highest level that a player has reached counts for joining and graduating.
- Only the guardian changes the notice and the listing. Limits: 64 characters for the title, 1000 for the text, 50 for a listing.
- The assistant who takes over may be below level 60.
- An invitation or application ends after 30 seconds. A guardian answers one application at a time.
- A listing is only shown while its guardian is online. Ten rows per page.
- Positions are sent every 2 seconds.
- Academy chat: a line that starts with `&` (chat kind 16, written by 00A728C0, read by 00D9A3D0 as sender and UTF-8 text). It goes to all online members. No rank is needed, because the client only checks that the writer is in an academy (0070F550). Clean-up, length, rate and item links are those of every other channel, and the block list has no effect, as in the guild chat. Without an academy the writer gets the failure code 3.

## Not handled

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
9. Select a storage keeper and open the honor ranking. An empty list must open without an error.
10. Graduate an apprentice who joined below level 30 and choose an answer. The guardian must see new honor points in the character window (C).
11. Buy honor goods at the storage keeper, once with enough points and once without. Check the points, the gold and the repairs of a new weapon, then log in again.
12. Hunt with an apprentice for an hour, then click the icon of the cumulated buff. Both windows must show the accumulated buff, and monsters must give 10% more experience. Repeat it while the guardian is offline.

Steps 9 and 11 were done with the official client on 1 January 2027, step 11 with enough points. The other steps from 10 on are open.
