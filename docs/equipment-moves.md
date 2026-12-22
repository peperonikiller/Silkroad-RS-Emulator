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

The server checks character level against the existing item level field. Distinct mastery gates need their own audit. The item table's field 58 is female (0), male (1) or unrestricted (2) for ordinary human equipment. Model matching uses the supplied character identifiers. The packed text also has distinct arrow and bolt restrictions.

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
