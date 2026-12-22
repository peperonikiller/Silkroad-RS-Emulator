# Player exchange · priority 2

These layouts come from read-only inspection of the local iSRO 1.696 executable. Addresses are virtual addresses for that build only. The Rust packet tests use synthetic values. No retail traffic or two-player UI test has established the complete sequence. Item and gold offer requests fail closed until the server can validate and commit both sides together.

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

The agent reserves exchange state for the shared prompt router. Trade requests are still disabled. The local policy reserves the two entities during invitation, releases on decline, expiry or cancellation, and rejects a competing session. The handler must check distance, preferences, other prompt types and item eligibility before entering the corresponding state. Each accepted offer change invalidates **both** confirmations and both approvals. Duplicate requests, an empty confirmation and unaffordable gold fail without changing terms. A second final approval produces one owned settlement ticket and leaves both players busy until the result is known. Cancellation cannot retract a ticket already handed to storage.

The agent routes 3080 answers before opening any new prompts in the frame. Only the recipient of exactly one party, guild, resurrection or trade prompt can answer. A second reply in the same frame, unsolicited input and ambiguous prompts are ignored. Test with `cargo test --locked -p silkroad-agent --bins -- game::prompts::`.

Session transitions have no database or wire side effects by themselves. Exercise them with `cargo test --locked -p silkroad-agent --bins -- game::exchange::tests`.

## Offer validation and transfer planning

The 1.696 message switch at 00CDE110 maps storage errors 181E to busy, 1821 to trade bay full, 1822 to cancellation for a full inventory, 1823 to a missing item, 1826 to timeout, 1827 to missing target, 1828 to denial, 182B to exchange cancellation, 182C to user cancellation, 1836 to insufficient space on the other side and 183A to an untradeable item. This identifies the messages, but does not establish which client gets which one for each failed action.

The provisional server policy admits only non-cash rows with zero-based columns 16 through 19 equal to 1, 1, 1, 255. It is deliberately narrower than the full set of possible merchant goods. Ordinary CH/EU equipment and ETC consumables in groups 1 through 4 also need matching runtime item types. Gear must be single-piece and stacks must be within the item's limit. Never infer exchange permission from ground drop permission or vendor price. The individual mask bit meanings remain unverified. No pets, quest items, starter equipment, job equipment or restricted items should be used for the initial test.

Test with `SILKROAD_MEDIA_PK2` set and `cargo test --locked -p silkroad-agent --bins -- game::exchange::settlement::tests::packed_ --ignored`. The fixtures use a worn sword (10775), arrows (62) and potions (4). The planner validates both original wallets before adding incoming gold, rejects values outside signed database range and checks the complete offered type data, variance and bag position against live inventory. Both results are prepared on copies and their ordinary change queues are cleared.

### Message handling in the fixture

The test-only offer handler takes the native 7034 operation plus authoritative inventory and wallet data. It produces a B034 acknowledgement for the actor and a 3089 update for the other player. Removal uses 308C to replace only the peer view and preserve the remaining trade indices, including holes. This last behavior is provisional. A failed request has no peer update and does not reset confirmation. A successful edit invalidates both stages. The storage test changes one participant's gold after both sides have confirmed and one has approved. A second approval is rejected until both confirm the revised terms.

## Atomic database test

The isolated settlement test requires a migrated, disposable PostgreSQL service on a non-default loopback port. Set `SILKROAD_TEST_DATABASE_URL` and `SILKROAD_MEDIA_PK2`, then run `cargo test --locked -p silkroad-agent --bins -- exchange_transaction_and_reconnect --ignored`. The test copies the structure of seven tables into an empty, unique schema, uses explicit IDs, limits its search path to that schema and the system catalog, then drops only its own test tables and schema. No migration is required for trading.

The serializable transaction locks characters in ID order, verifies owners, shard, deletion status, balances and every bag cell, then changes both balances and moves each original row by primary key. Neither participant receives the result until commit. On a lost commit acknowledgement, reload both characters before allowing further changes. The handler must serialize with prior saves and prevent conflicting live inventory or gold updates until reconciliation.

The integration test changes one stored field at a time, forces a failure on the last of three item moves, races two identical submissions, retries after success and closes every connection. It then reopens the database and uses both production world-join reads to compare the results with the planned inventories. This covers storage-level reconnect only.

### Save ordering

The paired queue installs the same completion signal for both account progression queues and both characters' vital writes. It waits for older work, then lets later saves and rejoin reads run. New vital snapshots skip gold while the balances are held, including snapshots captured between the database reply and the world applying the result. Release the hold only after reconciling both players or discarding their sessions. Do not reuse a player inventory snapshot after an uncertain commit.

Ground drops and pickups enqueue their wallet changes on the same progression queue. An earlier vital save must complete first. A ground change can only apply to the expected prior balance or an already updated wallet. Storage deposits and withdrawals also wait for earlier vital saves. The database test moves 25 gold through these ground writes immediately before a gold-only trade. It places old saves ahead of the trade and simulates a disconnect and a periodic save with out-of-date wallets. Health still updates. Both account reads and a new database connection must report the post-trade balances. Run `cargo test --locked -p silkroad-agent --bins -- persistence::paired::` for the queue ordering test without external fixtures.

## Staged agent path

The agent builds the following code, but the normal network registry, input dispatcher and game schedule do not enable trades. Registering just the four request opcodes would leave both players waiting for a result.

1. The exchange registry extends the shared party and inventory registry. The classifier keeps invitations, edits, confirmations, approvals and cancellations in a single ordered stream. Ordinary bag moves and shared answers remain with their existing handlers.
2. The world adapter checks both live players, their account IDs, current reciprocal visibility, target preference, range, health, prompt conflicts and incompatible activities. The provisional invitation lifetime is 30 seconds and the horizontal range is 10 metres. An unset trade preference defaults to accepting invitations. Before consuming new commands, discard expired or invalid sessions and process only answers routed to a previous exchange prompt.
3. B034 acknowledges a valid edit, then the peer receives a 3089 update or 308C replacement. An edit invalidates both confirmations and approvals. The first approval gets B083, the second hands off one ticket. The final B083 and both 3087 events wait for a successful commit. These orderings still require an official-client comparison.
4. Pending prompts never lock bags. On acceptance, reserve both inventories through editing and settlement. Regular bag moves, merchants, chest claims, item use, ammo, pickup, paid travel, guild fees and quest/mail delivery check the same busy state. Combat and gate travel recheck readiness before spending resources. The exchange lock cannot clear a quest or mail lock. On cancellation or disappearance release the remaining participant.
5. Build the plan, flush both inventories and acquire both save queues in one system. Hold both wallets through resolution. Successful transfers replace only bag contents and balances, preserving wear counters and buyback history. A known rollback releases both unchanged. A stale snapshot, lost commit acknowledgement or closed result channel requires disconnecting both players with wallet writes suppressed through the final logout save.
6. The tests in `game::exchange::world` drive Bevy with controlled queue results. The database test separately exercises actual SQL. They do not yet prove the complete two-socket path. Before activation, check all writers against a pending trade, including ammo, guild fees, travel and item rewards. Exercise the complete path in an isolated agent first.

## Verification and release gate

Run `cargo test --locked -p silkroad-protocol --features v657 --lib -- exchange::tests`. These tests verify opcodes, body bytes, size, complete reads and truncated input. The error text is mapped above. The example choice of error for a particular request remains provisional. A zero-row 308C is encodable, but the official refresh behavior on removal is unverified.

Before activating trades, exercise two disposable players. Check invitation preference, competing prompts, distance, changes after confirmation, full bags, cancellation and disconnect. Revalidate both complete offers at the point of transfer. Commit both inventories and balances in one transaction, serialize with outstanding saves, reject duplicates and compare both players after reconnect. Never announce completion before commit. Compare both windows against the confirmed server sequence before enabling the Rust UI.
