# Inventory and travel in iSRO 1.696

Roadmap priorities 1 and 12. Apply [the reverse points migration](../migrations/20261223000001_reverse_points.sql) before starting this agent. The character loader reads it on world entry. Use the matching protocol and data crates in the sibling Rust client. Do not restart an agent with players connected.

## Dropping a bag item

In the [reviewed 1.696 build](official-request-review.md), the inventory dispatcher at `00876440` routes operation 7 to `0087674B`. The drop warnings are referenced at `00863D80` and `00863DFD`. The request carries only the inventory slot (`7034 07 slot`). Success returns `B034 01 07 slot`. A confirmed drop here moves the complete stack. The conservative public-drop rule uses zero-based item columns 20 and 21 equal to 3 and 1 respectively. Other disposal modes, quest objects and equipped slots are excluded.

The agent flushes earlier changes, locks inventory operations and compares the persisted slot, item, amount, upgrade, variance and durability during deletion. Only a committed removal publishes an unowned ground drop. The normal pickup rules still check capacity and prevent multiple claims. Ground drops are transient. A server crash after deletion can lose an unclaimed drop.

For a live check, use a disposable stack and two nearby characters. Cancel once, then confirm. Expect exactly one public drop, the original stack gone, and only one character able to pick it up. Reconnect both and compare counts. Repeat with ordinary gear and check durability and upgrade. The automated tests cover eligibility, serialization, stale deletion, duplicate removal and transfer to a second inventory. Live two-player and reconnect checks remain open.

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
