# Inventory and gold transaction review

Scope at server revision `94cbb930`. This review concerns normal player requests, including retries and interruptions. It excludes job trade and transports, repair and full-bag shops, sockets, advanced alchemy and the mall.

## How to read the results

**Test** means an automated case exercised the stated behavior. **Review** means the conclusion follows from code inspection. **Shared** refers to the common gates described below. No live two-client replay was performed. A second legitimate purchase or deposit can have the same bytes as its predecessor. The economic invariant is that each accepted operation pays its cost and applies its transfer exactly once. A byte-for-byte deduplication rule would discard legitimate actions.

- **Death and loading.** The test in `silkroad-agent/src/input/system.rs` checks admission for a living character, a dead character and one recovering. Inventory moves share `7034`. Entry queries for mail and consignment are separate from mutations. The server can still finish a transfer accepted before death.
- **Second session.** Review of `login/charselect.rs` shows that active players and pending joins reserve the owner and character name. Rejoin goes through the account progression queue. This guard alone does not cover distinct characters sharing an account or guild. See the storage rows.
- **Disconnect.** A closed player connection and a lost database commit response are different cases. For the latter, a fresh read is needed before the server can safely accept further edits.

| Flow | Same request twice | Disconnect | Full bag | Dead player | Second session |
| --- | --- | --- | --- | --- | --- |
| Exchange | Review, approval state and snapshot checks. Test, stale snapshots rejected | Test, cancel releases both bags and committed trade reloads | Test, packed restricted and full bags rejected | Test, death ends trade and frees both bags | Shared. Review, serializable settlement locks both characters in order |
| Stall | Test, replay of stale sale changes nothing | Test, owner departure closes stall and uncertain sale reloads both parties | Review, prepare requires a receiving slot | Test, death closes stall. Shared buyer guard | Shared. Review, both snapshots locked during sale |
| Personal storage | Review, pending draft and observed cells guard item moves. Test, gold receipt conserves balances | Review, stale or uncertain checkout forces reload. Test, gear transfer reloads | Test, deposit can use another page. Review, invalid target discards preview | Shared | Shared. Review, account progression queue and expected storage cells |
| Guild storage | Review, same manager, room, holder and affected cells required | Test, close waits for transfer. Review, lease release on exit | Review, chest preview shared with personal storage | Test, room closes on death | Test, one lease at a time and another member sees the holder |
| Mail attachments | Test, atomic claim. Review, row locked for recipient and unclaimed status | Test, unknown result retains lock and disconnects | Review, reserve all slots and roll back any conflict | Shared. Listing mail remains allowed | Shared. Review, database claim lock serializes readers |
| Consignment | Test, competing buyers, one sale and settlement. Review, settlement requires sold rows | Test, unknown outcome reloads | Review, placement required before completing purchase or return | Shared. Listing remains allowed | Test, concurrent buyers. Shared for duplicate login |
| Quest rewards | Test, duplicate counts once. Review, guarded quest transition | Review, character lock and reward stored with quest state | Test, full bag defers applicable gifts. Review, verify each reward plan before writing | Shared for reward selection. Passive quest progress is separate | Shared. Test, second character refused for account-limited gift |
| Item and treasure boxes | Test, repeated opening waits and only first treasure answer counts | Test, lost treasure connection. Review, item box uses checkout | Test, treasure key retained. Review, nonstacking item box frees its own slot in draft | Test, dead player cannot open. Shared for chest claims | Shared. Review, bag busy while draft pending |
| Pet bags | Review, pending transfer and stored bag checks. Test, rejected move changes neither bag | Test, committed drop still appears after player leaves | Review, transfer must fit in the destination before writing | Shared for moves. Test, dead owner cannot dismiss | Shared. Test, storage rejects a busy or duplicate pet |

## Source and regression anchors

Paths below are relative to `silkroad-agent/src` unless otherwise indicated.

- `game/exchange/settlement/storage.rs`, `game/stall/settlement.rs` and the database tests `exchange_transaction_and_reconnect` and `a_sale_is_stored_once_and_a_stale_plan_changes_nothing`.
- `game/storage_checkout.rs`, `game/checkout.rs`, `game/guild_storage.rs`, `storage_items` tests and `one_lease_at_a_time`.
- `chat/attachment.rs`, `mail_claim_atomicity`, `game/consignment/store.rs` and `listings_are_registered_sold_once_settled_and_returned`.
- `crates/silkroad-agent-persistence/src/character/quest.rs` from the repository root, `game/item_boxes.rs`, `game/treasure_boxes_tests.rs` and `game/item_chest.rs`.
- `game/companions/store.rs`, `game/companions/commands.rs` and `a_pet_and_its_bag_are_stored_together`.

## Remaining evidence

No item or gold imbalance was reproduced in the checks above. A separate durability question remains for pet drops. The database may commit removal while acknowledgement is lost. The server publishes the ground item only on a known stored result. The ordinary owner-disconnect test does not simulate a lost commit acknowledgement. Verify this separately on a disposable fixture before changing persistence. Blindly retrying or emitting a second ground item would be unsafe.

Live multi-session checks and the cells marked **Review** are not end-to-end test results.
