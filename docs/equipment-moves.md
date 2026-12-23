# Equipping items in 1.696

When a player submits a slot move, the agent checks the item entering each equipment slot before calling the inventory mutator. This includes the item moving back when the player starts by dragging equipped gear into an occupied bag slot. A rejected move keeps both items and produces no inventory changes. The movement handler has no wallet access. A broken piece can be removed or repaired in place.

## Native evidence and server policy

REA identified the same 1.696 executable as the [request review](official-request-review.md). A focused read-only Ghidra pass over `00CDE110` mapped the following inventory failure values to the local Media text keys. The full automatic analysis timed out. The focused pass recovered the relevant switch and the text references.

| B034 failure | Meaning |
| --- | --- |
| 180E | Incompatible equipment |
| 1810 | Level or mastery too low |
| 1816 | Gender mismatch |
| 182F | Region mismatch |
| 1832 | Incompatible clothing families, localized by race |
| 1837 | Cannot equip a broken item |

The item table's field 58 is female (0), male (1) or unrestricted (2) for ordinary human equipment. Model matching uses the supplied character identifiers. The packed text also has distinct arrow and bolt restrictions.

### European armor mastery

REA identified the six European mastery labels and the higher-level error in 1.696. In a read-only Ghidra pass, `01064A90` checks four requirement pairs. Flag `20` checks character level for kind 1. Flag `100` checks mastery IDs above 10 through `0105E2D0` and stops at the first qualifying rank. The tooltip at `00C81A90` colors individual alternatives separately. Both use the kind array at offset `C0` and the minimum ranks at `D0`. These offsets and flags are hexadecimal.

The shared reader uses Media columns 32–39 in pairs. An explicit character level must be met independently. One listed mastery at or above its own minimum suffices. The server treats absent mastery rows as rank zero, consistent with the roster sent at login. This allows zero-rank starter armor. The first numeric threshold remains available to the existing loot selector. Job and guild rank rules are separate and remain open.

| European male chest piece | Qualifying mastery at rank 13 |
| --- | --- |
| 11588 Heavy armor | Warrior |
| 11840 Light armor | Warrior, Rogue or Cleric |
| 12092 Robe | Wizard, Warlock, Bard or Cleric |

The packed move test uses a level 110 character with Warrior 12 and Rogue 13. Try both directions of a swap with 11588. The server should reject it with `1810`, keep both slots and queue no writes. Equip 11840 successfully. Try 12092 before and after raising Cleric to 13, with other clothing slots empty. Confirm it works only after the promotion. Native UI, the choice of error on a live server and persistence across reconnect still need a live check. This change validates new moves and leaves existing inventories intact.

The hand combinations follow the existing starter gear rules. Sword and blade accept a Chinese shield. One-handed sword, warlock staff and cleric rod accept a European shield. Bow and crossbow take arrows and bolts respectively. Unload an incompatible off-hand item before changing the weapon. This last step is the current server policy. Verify whether the native interface requests automatic removal. Garment and robe currently exclude the other two apparel families in their respective regions. The light and heavy families may mix. Confirm the exact combinations in live play.

## Reproduction

Run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::equipment:: --include-ignored` with `SILKROAD_MEDIA_PK2` set to the local Media archive. The test uses real equipment definitions, including separate ring slots and European off-hands. It verifies that rejected moves preserve inventory metadata, combat stats and the pending write list.

For an isolated native protocol check use the [merchant probe](npc-merchants.md) with a disposable level 1 European male at Balbardo, starting from the repaired 99,938 gold fixture. Add these one-unit items to its bag before connecting.

| Slot | Reference | Upgrade | Durability |
| --- | --- | --- | --- |
| 18 | 10738 | 1 | Full |
| 19 | 10739 | 4 | Broken |
| 20 | 11468 | 1 | Full |
| 21 | 10740 | 1 | Full |
| 22 | 71 | 1 | Full |
| 23 | 14537 | 1 | Full |
| 24 | 14573 | 1 | Full |
| 25 and 26 | 14501 | 1 and 2 | Full |

Run `npc_menu_probe` with the isolated agent address and `equip`, then reconnect with `equipped`. The probe asserts error codes, compares the 303D attack values without and with the weapon, equips the shield and jewelry, swaps the rings and checks all eleven items and the balance on reconnect. Public slots 9 to 12 correspond to persisted positions 8 to 11. Only the persistence layer translates these positions.

For the live comparison, exercise the same moves in the official client and Rust. Check the two different ring upgrades after reconnect, verify the broken item can still be taken off, and compare the failure messages and displayed attack. The automated scenarios do not establish native UI behavior.

## Equipment rolls

The server's character stats and Rust item tooltips consume `RefItemData::bonuses`. The native 1.696 paths below were checked in Ghidra using the shifts before the 64-bit right-shift helper. Each column is five bits, starting with the least significant bits.

| Item | Reader | 0 | 1 | 2 | 3 | 4 | 5 | 6 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Weapon | 00760FB0 | durability | physical reinforce | magical reinforce | hit | physical attack | magical attack | critical |
| Armor | 0075EF20 | durability | physical reinforce | magical reinforce | physical defense | magical defense | parry | |
| Shield | 00760820 | durability | physical reinforce | magical reinforce | block | physical defense | magical defense | |
| Accessory | 0075EAB0 | physical absorption | magical absorption | | | | | |

Weapon attack endpoints share a roll within each damage type. The client truncates each endpoint after adding the normal upgrade increment, and truncates rates before adding them to character totals. Defense and absorption retain fractions. Reinforcement is exposed for display. This inspection did not establish additional character-level scaling from reinforcement or the behavior of advanced elixirs, magic options or set effects.

Run the packed equipment tests with `SILKROAD_MEDIA_PK2` set, including `packed_equipment_bonus_fields_match_1696`. For a manual check, compare shield 251 at variance 1015808 (31 shifted left 15) and at zero. Blocking should rise from 10 to 20 while physical defense remains 2.0. Compare armor 905 with the same variance. Physical defense should rise from 10.4 to 12.7 instead. Check the item tooltip and the character panel separately.

## Splitting a backpack stack

In 1.696, the native inventory writer at `00881020` sends `7034` operation 0 with two absolute slot bytes and a little-endian 16-bit count. A normal drag uses the whole stack. The `B034` handler reaches `00D990E0` for a bag pair. A positive partial count on an empty destination leaves the remainder in the source and creates a second stack. REA confirmed the native overlap count assertion at `014A5BC8`. These are static findings.

The agent accepts a split of a valid consumable stack into an empty unlocked bag cell. Zero, oversize, same-cell and partial moves onto an occupied slot fail. Send the entire source count for normal merges and swaps. Existing equipment and chest rules are separate. The agent queues a guarded database update and insert together behind preceding inventory writes, holds the inventory until completion and acknowledges only a committed split. A changed source quantity, item or variance, or an occupied destination prevents both writes. No schema change is required.

Run the `bag_split` tests in game-base and protocol. Run `stack_split_database_rejects_stale_source_and_occupied_target` with `--include-ignored` and `SILKROAD_TEST_DATABASE_URL` pointing to a disposable Postgres instance. For the outstanding live check, split three of ten potions into an empty slot with the official client, reconnect, verify seven and three, then merge them back and verify ten.

## Dragging onto a full stack

For a backpack pair, the 1.696 handler `00DAC660` passes the source and target into `00D990E0`. REA found the matching-item and maximum-count assertions at `014A5A8C` and `014A5B70`. Ghidra and the instructions at `00D9940E` show the second item's count compared to the maximum. When the destination is full the source count goes to the destination, and the source becomes full. A destination with space takes as many as fit.

The server reports the source count on a swap, the number transferred on a merge and zero if both matching stacks are already full. An ordinary move uses the inventory save queue. Both sides of a swap share a database transaction. Run `bag_full_stack` with the disposable database and `--include-ignored` for success, refusal and rollback tests. Live verification is pending. Drag 12 potions onto 50 of the same kind with a limit of 50, confirm 50 and 12, then drag the 50 onto the 12 to get 12 and 50. Check both slots after reconnecting in each client.
