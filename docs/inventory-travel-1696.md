# Inventory and travel in iSRO 1.696

Roadmap priorities 1 and 12. Apply [the reverse points migration](../migrations/20261223000001_reverse_points.sql) before starting this agent. The character loader reads it on world entry. Use the matching protocol and data crates in the sibling Rust client. Do not restart an agent with players connected.

## Personal and guild storage

The owner allows characters on one account to share ordinary bound items through personal storage, even when the 1.696 storage bit is clear. This local rule leaves the item definition unchanged. Equipment must first be unequipped. Deposit fees still apply. Guild deposits and reverse swaps retain the storage bit and quest restrictions.

The client groups Unicorn Balloon (38362) and Sealed Reinforcement Rune (35141, 36249, 40583) with quest objects. These rewards are exceptions for account storage only. Weapon List (2200) and other quest objects remain blocked. Transport cargo and used companion scrolls have separate ownership rules.

Run `bound_account_storage_reloads_rewards_without_opening_guild_storage` with local 1.696 Media and disposable PostgreSQL. For the UI check, deposit a Beginner's HP potion (24610), an Honor Devil Sword (19611), a balloon and a rune. Reconnect on another character of the same account and withdraw them. Try Weapon List in both directions. Check whether the official interface sends each move, especially for items whose storage bit is clear.

## Withdrawing older consumables from storage

The agent compares locked personal and guild storage rows with the items seen when the move started. A consumable may have zero or no saved durability. Equipment still distinguishes broken (zero) from full (no value). A different count, changed item or newly occupied destination still cancels the transfer.

Run `storage_withdrawal_accepts_legacy_potions_but_checks_the_saved_stack` with local 1.696 Media and a disposable PostgreSQL database. For the pending official-client check, start with three potions (item 4) in personal storage slot 63, saved durability zero, 100,000 gold and bag slot 17 empty. Withdraw the stack, reopen storage and reconnect. Expect exactly three potions in the bag, an empty storage slot and unchanged gold.

## Dropping gold

REA identified `UIIT_MSG_DROP_WARNING_GOLD` at VA `0146CE9C`. Read-only Ghidra inspection of 1.696 shows the amount dialog at `00B507E0` (action 9) opening a second warning at `00B4C860`. Confirming a positive amount goes through `00B50620` to `00D43300` from inventory 46 hex to ground 0. Operation `7034 0A` and its `B034 01 0A` acknowledgement each carry one little-endian u64 at `00877420`. Send and receive paths `00876300` and `00D97E60` cap this operation at 100,000,000.

The agent requires a living, fully spawned player with an available inventory and sufficient gold. It rejects zero and oversized amounts. It reserves the wallet, waits for prior saves, then debits only a matching character, owner and balance. A failed debit publishes nothing. A committed debit creates one public pile at the original position even on disconnect. The wallet arrives separately through `304E`. A later independent request can drop the same amount again. The packet has no transaction ID. Unclaimed piles are transient and can be lost on a server crash.

Run the `gold_drop` tests with `--include-ignored` against a disposable `SILKROAD_TEST_DATABASE_URL`. The database test checks saved balances, a competing trade, stale amounts, wrong ownership and a forced failure. Live verification is pending. Start with 1,000 gold on a disposable character, cancel at the warning, then confirm 250. Expect 750 left and one pile worth 250. Let a second player pick it up once, reconnect both and check totals. Repeat with insufficient funds, and confirm that cancelling and refusing a drop both leave the wallet unchanged.

## Picking up a stack

The agent fills compatible partial stacks in ascending slot order before using a free bag slot. This order is a local choice. Each changed slot gets one `B034/06` with its final count. Stacks with a different assimilation value stay separate.

With no free slots and two stacks of 48 and 47 out of 50, try to pick up six matching items. The drop should stay on the ground and both counts should remain unchanged. Pick up five instead and check for two stacks of 50. Reconnect and check both counts. The automated test is `pickup_uses_combined_space_or_changes_nothing`. Live iSRO 1.696 and Rust checks are pending.

## Dropping a bag item

In the [reviewed 1.696 build](official-request-review.md), the inventory dispatcher at `00876440` routes operation 7 to `0087674B`. The drop warnings are referenced at `00863D80` and `00863DFD`. The request carries only the inventory slot (`7034 07 slot`). Success returns `B034 01 07 slot`. A confirmed drop here moves the complete stack. The conservative public-drop rule uses zero-based item columns 20 and 21 equal to 3 and 1 respectively. Other disposal modes, quest objects and equipped slots are excluded.

The agent flushes earlier changes, locks inventory operations and compares the persisted slot, item, amount, upgrade, variance and durability during deletion. Only a committed removal publishes an unowned ground drop. The normal pickup rules still check capacity and prevent multiple claims. Ground drops are transient. A server crash after deletion can lose an unclaimed drop.

On equipment, the drop must distinguish full durability (`NULL`) from broken (`0`). Only consumables accept both values for the same item. To exercise a stale drop, use an isolated test server and a disposable broken weapon. While the bag is open, set only that weapon's saved durability to `NULL`. Confirm a drop, then reconnect. Expect no chest and one fully repaired weapon in the original slot. Run `public_drop_database` against a migrated test database to check both directions, ordinary wear and duplicate requests.

For a live check, use a disposable stack and two nearby characters. Cancel once, then confirm. Expect exactly one public drop, the original stack gone, and only one character able to pick it up. Reconnect both and compare counts. Repeat with ordinary gear and check durability and upgrade. The automated tests cover eligibility, serialization, stale deletion, duplicate removal and transfer to a second inventory. Live two-player and reconnect checks remain open.

## A return scroll in a fight

The client refuses many things during combat with a text of its own, but it has none for return scrolls. Its hunting macro reads one while it fights (`UIIT_STT_SRO_MACRO_SYSTEM_RETURN_TOWN_HP_POTION_EMPTY`). So the own attack ends and the countdown goes on:

- The scroll drops the target. The swing or the step that was running still ends, and nothing follows it.
- A town return then refuses every new action, as before. Only death, a cancel or trade goods end it.
- A Reverse Return Scroll keeps its own rules. A new attack, a new step or lost health ends it.

That the last swing may still land is a local choice.

## Reverse Return Scroll

The native selection code at `0087CB33` and item writer at `00888BBF` use these targets after the slot and item type. Record 3795 uses packed type `30 0C 03 03`.

| Mode | Target | Following fields |
| --- | --- | --- |
| 2 | Last recall departure | None |
| 3 | Last death | None |
| 7 | Map destination | Little-endian u32 ID in RefOptionalTeleport |
| 8 | Party member | Little-endian u32 entity ID, byte 2, original slot |
| 9 | Personal position | One index from 0 through 2 |

The save and list requests are `759E` with an index and `7600` with no payload. See `00F4893B`, `00BAABCD`, `00DA3BF0` and `00DA3990`. The matching replies carry an index, region and three floats per point, with a count for the list. The agent stores recall and death separately from the three editable positions. It checks map level, party membership and world eligibility before using a scroll. Unavailable targets fail without redirecting the character to town.

Packet tests and isolated PostgreSQL tests cover layouts, point isolation and overwrites. The [official guard test](npc-1696.md#travel-from-an-ordinary-npc) confirmed storage of the departure point. In both clients, still check listing and replacing a bookmark across reconnect, using each mode, cancelling a channel and trying an unavailable target. Check remaining scroll count after each attempt.
