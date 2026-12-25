# Player exchange · priority 2

These layouts come from read-only inspection of the local iSRO 1.696 executable. Addresses are virtual addresses for that build only. The Rust packet tests use synthetic values. No retail traffic or two-player UI test has established the complete sequence. Player exchange is on by default. An agent built with `--no-default-features` rejects offers. The two-client probe below exercises the server with real packets and a disposable database.

## Window and confirmation sequence

| Client action | Request writer | Response reader | Other client or shared event |
| --- | --- | --- | --- |
| Invite player | 7081 at 00D3EC60, world UID u32 | B081 at 00DBF6A0, success followed by peer UID u32 | 3080 at 00DC1D60, type 1 and inviter UID u32 |
| Answer invitation | 3080 at 00D3EA40, type 1 and answer byte | 3085 at 00DC9A80 opens the window with one UID u32 | The reply is shared with other invitation types |
| Confirm terms | 7082 at 00D3EBC0, empty | B082 at 00DB9750 | 3086 at 00DBF790, empty |
| Accept final terms | 7083 at 00D3F000, empty | B083 at 00DC99F0 | 3087 at 00DC9C50, empty |
| Cancel | 7084 at 00D3EB20, empty | B084 at 00DB6E40 | 3088 at 00DC9AD0, reason u16 |

B081 through B084 use success byte 1 or failure byte 2 followed by a u16 reason. The UI at 00AFBB00 switches from confirmation to final approval when both sides have confirmed. The completion handler processes two sets of 12 slots. The distribution of B081 and 3085 between the two players, reason codes and the ordering of acknowledgements relative to events need live confirmation. Only one invitation can own a shared answer at a time.

## Offers

The common inventory writer at 00876300 and B034 reader at 00D9C7A0 via 00D97E60 use the switch at 00876440. Each successful reply begins with 1, then the operation byte.

| 7034 operation | Request after operation byte | B034 success after operation byte |
| --- | --- | --- |
| 04 at 00877F10 | Absolute bag slot u8 | Bag slot u8 and assigned offer slot u8 |
| 05 | Offer slot u8 | Offer slot u8 |
| 0D at 00877E50 | Gold u64 | Gold u64 |

00881020 adds 17 to the visible bag cell for an offer. There is no quantity field. Use whole stacks. 3089 at 00DBF7C0 reads either 1 and an inventory item keyed by offer slot, or 2 and gold u64. 308C at 00DC4CA0 reads owner UID u32 and count u8. Each row includes the original bag slot **only for the owner**, then offer slot, rental data and item content. The item reader at 01062340 calls 01063120 for rental data before reading the reference. Use recipient-specific encoders. A reader must compare the UID before selecting the row layout. Do not install two competing decoders for 308C.

### Destination slots at completion

The sides in 00AFCEE0 and 00AFB5E0 are 0 for peer (offset 0x7F0) and 1 for self (offset 0x1FF0). In 00DC4CA0, self rows supply the original bag position, subtract 17 and disable that cell. In 00DC9C50 the client visits **peer rows first**, in ascending trade slot order. Each populated row calls 00B53250 with slot -1, which scans from index zero for the first unoccupied bag cell. Only then does it visit self rows using the stored bag index at offset 0x28 (01063320). Consumable rows have an additional amount comparison at 01063490 before removal or subtraction.

A conservative server plan should require free space for every incoming row **before** counting outgoing items as free. Mirror the first-empty order, keep whole stacks separate and avoid optimistically merging into partial stacks. This policy still needs a live check with full bags, mismatched offer order and stackable items. On storage success update ownership and slot of the existing item rows inside the same transaction as the balances.

## Session rules under test

The agent reserves exchange state for the shared prompt router. Builds with the Cargo feature `player-exchange`, which is on by default, accept trade requests. The local policy reserves the two entities during invitation, releases on decline, expiry or cancellation, and rejects a competing session. The handler must check distance, preferences, other prompt types and item eligibility before entering the corresponding state. Each accepted offer change invalidates **both** confirmations and both approvals. Duplicate requests, an empty confirmation and unaffordable gold fail without changing terms. A second final approval produces one owned settlement ticket and leaves both players busy until the result is known. Cancellation cannot retract a ticket already handed to storage.

The agent routes 3080 answers before opening any new prompts in the frame. Only the recipient of exactly one party, guild, resurrection or trade prompt can answer. A second reply in the same frame, unsolicited input and ambiguous prompts are ignored. Test with `cargo test --locked -p silkroad-agent --bins -- game::prompts::`.

Session transitions have no database or wire side effects by themselves. Exercise them with `cargo test --locked -p silkroad-agent --bins -- game::exchange::tests`.

## Offer validation and transfer planning

The 1.696 message switch at 00CDE110 maps storage errors 181E to busy, 1821 to trade bay full, 1822 to cancellation for a full inventory, 1823 to a missing item, 1826 to timeout, 1827 to missing target, 1828 to denial, 182B to exchange cancellation, 182C to user cancellation, 1836 to insufficient space on the other side and 183A to an untradeable item. This identifies the messages, but does not establish which client gets which one for each failed action.

The provisional server policy admits only non-cash rows with zero-based columns 16 through 19 equal to 1, 1, 1, 255. It is deliberately narrower than the full set of possible merchant goods. Ordinary CH/EU equipment and ETC consumables in groups 1 through 4 also need matching runtime item types. Gear must be single-piece and stacks must be within the item's limit. Never infer exchange permission from ground drop permission or vendor price. The individual mask bit meanings remain unverified. No pets, quest items, starter equipment, job equipment or restricted items should be used for the initial test.

Test with `SILKROAD_MEDIA_PK2` set and `cargo test --locked -p silkroad-agent --bins -- game::exchange::settlement::tests::packed_ --ignored`. The fixtures use a worn sword (10775), arrows (62) and potions (4). The planner validates both original wallets before adding incoming gold, rejects values outside signed database range and checks the complete offered type data, variance and bag position against live inventory. Both results are prepared on copies and their ordinary change queues are cleared.

### Outgoing item missing on the owner

In the 1.696 playtest the giver offered a +2 bow. The giver's exchange grid stayed empty and the bow still appeared in the bag after completion. After logout the database held a single transferred row in the recipient's bag. No item repair was necessary. The old agent sent only the slot acknowledgement to the giver. The completion handler at 00DC9C50 depends on the owner's grid for removals, so the agent now populates it through 00DC4CA0.

The isolated two-connection checks covered add, remove, cancellation, revision, settlement, duplicate approvals, reconnect and two Rust swaps. Original item IDs and combined gold survived the round trip. A new two-window iSRO 1.696 visual check is pending. Offer an unequipped weapon, check both grids before approving, remove it, then offer it again. Cancel once and check that the bag cell is usable. Complete a fresh trade and check both inventories immediately and after reconnecting. The giver should lose exactly one item and the receiver should gain exactly one.

### Message handling in the fixture

The offer handler checks the native 7034 operation against the inventory and wallet. For item additions and removals it sends the actor B034 followed by a complete owner 308C, including the absolute bag slot of each retained item. The peer gets 3089 for an addition or a replacement 308C on removal, with offer indices preserved and no inventory indices. Both lists can be empty. Gold uses B034 and peer 3089. A failed request has no peer update and does not reset confirmation. A successful edit invalidates both stages. The storage test changes one participant's gold after both sides have confirmed and one has approved. A second approval is rejected until both confirm the revised terms.

## Atomic database test

The agent checks all bag slots before moving any rows. Older console grants may store zero durability for consumables, including Premium Gold Time. Login represents that field as absent. The check accepts either representation for consumables only. Equipment still distinguishes a broken item from an item with unspecified durability. The database test also covers a 250-arrow handoff with a premium item outside the offer and a repeated approval.

The isolated settlement test requires a migrated, disposable PostgreSQL service on a non-default loopback port. Set `SILKROAD_TEST_DATABASE_URL` and `SILKROAD_MEDIA_PK2`, then run `cargo test --locked -p silkroad-agent --bins -- exchange_transaction_and_reconnect --ignored`. The test copies the structure of seven tables into an empty, unique schema, uses explicit IDs, limits its search path to that schema and the system catalog, then drops only its own test tables and schema. No migration is required for trading.

The serializable transaction locks characters in ID order, verifies owners, shard, deletion status, balances and every bag cell, then changes both balances and moves each original row by primary key. Neither participant receives the result until commit. On a lost commit acknowledgement, reload both characters before allowing further changes. The handler must serialize with prior saves and prevent conflicting live inventory or gold updates until reconciliation.

The integration test changes one stored field at a time, forces a failure on the last of three item moves, races two identical submissions, retries after success and closes every connection. It then reopens the database and uses both production world-join reads to compare the results with the planned inventories. This covers storage-level reconnect only.

### Save ordering

The paired queue installs the same completion signal for both account progression queues and both characters' vital writes. It waits for older work, then lets later saves and rejoin reads run. New vital snapshots skip gold while the balances are held, including snapshots captured between the database reply and the world applying the result. Release the hold only after reconciling both players or discarding their sessions. Do not reuse a player inventory snapshot after an uncertain commit.

Ground drops and pickups enqueue their wallet changes on the same progression queue. An earlier vital save must complete first. A ground change can only apply to the expected prior balance or an already updated wallet. Storage deposits and withdrawals also wait for earlier vital saves. The database test moves 25 gold through these ground writes immediately before a gold-only trade. It places old saves ahead of the trade and simulates a disconnect and a periodic save with out-of-date wallets. Health still updates. Both account reads and a new database connection must report the post-trade balances. Run `cargo test --locked -p silkroad-agent --bins -- persistence::paired::` for the queue ordering test without external fixtures.

## Agent path

The feature enables the registry, ordered dispatcher, prompt routing and settlement together. A build without it retains the shared invitation router without accepting player trades.

1. The exchange registry extends the shared party and inventory registry. The classifier keeps invitations, edits, confirmations, approvals and cancellations in a single ordered stream. Ordinary bag moves and shared answers remain with their existing handlers.
2. The world adapter checks both live players, their account IDs, current reciprocal visibility, target preference, range, health, prompt conflicts and incompatible activities. The provisional invitation lifetime is 30 seconds and the horizontal range is that of a selection, 50 metres. The client checks no distance itself (00D3EC60). After the initial CharacterFinished, send 3536 once. Only an explicit 3537 allow response opens the recipient to invitations. An unanswered query or explicit refusal returns 1828 to the inviter. Gate resets retain the login preference. Before consuming new commands, discard expired or invalid sessions and process only answers routed to a previous exchange prompt.
3. B034 acknowledges a valid edit, then the peer receives a 3089 update or 308C replacement. An edit invalidates both confirmations and approvals. The first approval gets B083, the second hands off one ticket. The final B083 and both 3087 events wait for a successful commit. These orderings still require an official-client comparison.
4. Pending prompts never lock bags. On acceptance, reserve both inventories through editing and settlement. Regular bag moves, merchants, chest claims, item use, ammo, pickup, paid travel, guild fees and quest/mail delivery check the same busy state. Combat and gate travel recheck readiness before spending resources. The exchange lock cannot clear a quest or mail lock. On cancellation or disappearance release the remaining participant.
5. Build the plan, flush both inventories and acquire both save queues in one system. Hold both wallets through resolution. Successful transfers replace only bag contents and balances, preserving wear counters and buyback history. A known rollback releases both unchanged. A stale snapshot, lost commit acknowledgement or closed result channel requires disconnecting both players with wallet writes suppressed through the final logout save.
6. The tests in `game::exchange::world` drive Bevy with controlled queue results. The database test separately exercises actual SQL. The two-socket probe covers successful and rejected interactions. It does not inject a database outage into a running server.

## Two-player probe

Build with `cargo build --locked -p silkroad-agent --bin silkroad-agent --example exchange_probe`. Only run against an isolated local agent with its own migrated database. The example connects to loopback port 25780 and requires two disposable accounts on the same shard. Use two visible, living characters at the same spawn point, with 32 bag cells, no pending trades, no other inventory and no currency in flight.

| Character | Gold | Slot 17 | Slot 19 |
| --- | ---: | --- | --- |
| TradeEast | 500 | 17 of item 4 | item 10775 at +3, variance 528, durability 42 |
| TradeWest | 150 | 80 of item 62 | 3 of item 4 |

Set `SR_JOIN_MEDIA` to the supplied media pack. For each run, give the probe fresh local agent reservations in process-only environment variables `SR_TRADE_EAST_USER`, `SR_TRADE_EAST_TOKEN`, `SR_TRADE_WEST_USER` and `SR_TRADE_WEST_TOKEN`. Keep these values out of logs and source control. Invoke the built example with one of the following arguments. Wait for each disconnect to finish before reserving again.

1. Run `cancel` and `disconnect` against the initial fixture. Both reconnects must show unchanged balances and items.
2. While offline, fill TradeWest's remaining cells (18 and 20 through 48) with one unit of item 4 per cell. Run `full` and then `verify-full`. Both sides should see 1822 on settlement. Verify all 32 cells and both wallets on login, then remove only the extra fixture rows.
3. Run `settle`. Both players offer an item and gold. The revision from 90 to 100 gold invalidates both confirmations and the first approval. After confirming again, the buyer and seller must each get exactly one 3087. Duplicate approvals fail.
4. Run `verify` on fresh connections and again after restarting the isolated agent. TradeEast has 425 gold and 80 arrows in slot 18. TradeWest has 225 gold and the worn +3 sword in slot 18. Compare the original item row IDs and both potion stacks in SQL. Total gold stays at 650.

All six modes and both post-transfer reconnect checks passed in the isolated fixture. The tests also check a disabled preference, refusal, bag lock, overspending, duplicate item, clearing the last offer and the peer's replacement list.

### Preference timing and disconnect during settlement

On the post-transfer fixture, use fresh reservations for each mode. Run `preferences` to alternate allow and refusal immediately before the other socket invites. The diagnostic waits for either the recipient prompt or the sender refusal. The agent consumes the last 3537 in a frame before handling that frame's invitations or shared answers. A test that uses two sockets cannot guarantee simultaneous arrival. Different frames still observe the preference available at dispatch. The Bevy schedule test covers the same-frame rule.

For the following pair of modes, also set `SILKROAD_TEST_DATABASE_URL` to the isolated PostgreSQL instance on loopback port 55432. The probe holds a lock on just the fixture sword and observes the waiting settlement, then checks that cancel and duplicate approval fail. It disconnects a socket and waits for its logout write to block behind the settlement, including any intermediate stat saves. Only then does it release the row and check the surviving client's completion. This is a real transfer. If interrupted, inspect the saved rows before continuing.

1. Run `commit-drop`. The first approver disconnects. Both reconnecting users should see the original pre-trade fixture, East with 500 gold and West with 150.
2. Run `commit-restore`. The final approver disconnects. This restores the post-transfer fixture. Run `verify` with fresh connections. Confirm both original row IDs, wear, stack sizes and gold in SQL.

## Verification and release gate

Run `cargo test --locked -p silkroad-protocol --features v657 --lib -- exchange::tests`. These tests verify opcodes, body bytes, size, complete reads and truncated input. The error text is mapped above. The example choice of error for a particular request remains provisional. A zero-row 308C is encodable, but the official refresh behavior on removal is unverified.

The 1.696 registration near 00D95A16 references the 3536 entry at 014A3DCC and handler 00DC6170. That handler reads a local preference and sends a one-byte 3537. The agent asks at world entry. That timing is local policy. The two-socket probe checks both queries, a missing reply, refusal and a later opt-in on each fresh connection. The official query timing remains unknown.

Before enabling trades by default, verify both official windows, confirmations, cancelled or removed rows, preference changes and reconnect in-game. Repeat in Rust against the same server revision. Do not assume the simulated client proves UI compatibility.

### Full offer, separate stacks and gold-only return

After the normal successful transfer, both players should be offline with 425 and 225 gold. Keep the original four rows. On the disposable database only, add 13 separate stacks of item 4 to TradeEast in bags 19 through 31. Give each a count of its slot number minus 17. Record all generated row IDs. Run these four exchange probe modes in order, obtaining new reservations between runs. Each mode checks both character snapshots before it sends any trade requests.

| Mode | Interaction | Expected saved result |
| --- | --- | --- |
| `bundle` | Fill 12 cells out of bag order, try a thirteenth stack, remove cell 2, reuse it, remove cell 7 and take 77 gold from West. | East has 502 and keeps extra stacks 26 and 29. West has 148. The other stacks land separately in 17 and 20–29. |
| `bundle-back` | Offer the 11 stacks back in order of their original bag positions. | All 17 rows are in the original slots with the same identities. Wallets stay at 502 and 148. |
| `bundle-refund` | East offers only 77 gold. West offers nothing. | The balances return to 425 and 225. No item moves. |
| `verify-bundle` | Read both bags and wallets on login. | The initial extended fixture is intact. |

Use the zero-based trade cells here. West's first receipt must contain the stacks from East slots 31, 20, 19, 22, 23, 24, 25, 27, 28, 21 and 30 in that order. Both the 308C refresh and final placement were verified on the isolated agent. The official client's response to the sparse list still needs a visual check. Compare the database IDs as well as counts before removing only the temporary rows, with both characters offline. If interrupted, check saved owners, cells and wallets before choosing which step to resume.

### Last-row rollback through the running agent

Use only the disposable 25780 fixture with the same guarded loopback database as the disconnect tests. Start from the four post-transfer rows, with TradeWest holding the sword at slot 18. Record the exact item IDs and both wallet values. While both players and the isolated agent are offline, temporarily add a CHECK named `probe_reject_sword` to that fixture's `character_items` table. Scope it to reject only the combination of the test sword's row ID and TradeEast's character ID. No production schema change is needed.

Restart only the fixture agent and run `rollback` with fresh reservations and `SILKROAD_TEST_DATABASE_URL`. The example verifies that the constraint exists. Both players offer their slot 18 item, East offers 25 gold and West offers 100. The last row move fails after both wallet updates and the first row move. Look for SQLSTATE 23514, a failed final B083 and 3088 on both connections with reason 182B. Both players can make the original offers immediately in a new exchange and then cancel. Use fresh logins with `verify` and check SQL for unchanged slot numbers, row IDs, durability and balances. Stop the fixture agent, remove only the temporary test constraint, and repeat a normal successful transfer to verify recovery. These are isolated test results. The official UI response still needs a playtest.
