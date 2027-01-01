# Per-character auto-potion

The 1.696 client uses two operations on 0x7554. Section zero is auto-potion. The other automation sections keep their existing session and town restrictions.

- The native save path at 0x006EBE40 through 0x006EBF7D sends action 1, section 0, version 3 (little-endian u16), a header option and a 72-byte block. The observed header option comes from offset 68 of the block.
- Routines 0x00ED43C0 and 0x00ED5290 map HP and MP to the first two eight-byte rows. Each has a little-endian item ID, a percentage byte, a checkbox byte and two padding bytes. Preserve the rest of the block including settings unique to the official UI.
- The master control at 0x006EC785 uses action 0, section 0 and a separate on/off byte. A checked HP or MP row does not establish that the master control is on.
- The agent returns 0xB554 with result 1 after the relevant write succeeds. The world entry packet 0x3555 carries the availability mask and saved sections. The section-zero reader at 0x00E09574 consumes an enabled byte before the version and length-prefixed block.

Apply migration 20261224000001_auto_potion_switch.sql before updating the game agent. Older characters retain their settings with the master switch off until explicitly enabled. The two upserts check ownership and change independent columns, so either packet can arrive first. The client still requests each item use and the agent still validates it.

## Measured character rows in 1.696

The section-zero save starts with `01 00 03 00`, then the one-byte option, then nine consecutive eight-byte rows. The save does not include a length before the rows. The login snapshot uses a different header as described above. All multibyte values are little-endian. Row numbers and byte offsets start at zero.

| Row | Use | Bytes 0 to 3 | Byte 4 | Byte 5 | Remaining bytes |
| --- | --- | --- | --- | --- | --- |
| 0 | Character HP | Item ID | Percent | Checked | 6 and 7 reserved |
| 1 | Character MP | Item ID | Percent | Checked | 6 and 7 reserved |
| 2 | Abnormal status | Item ID | Checked | Reserved | 6 and 7 reserved |
| 3 | Moving speed | Item ID | Checked | Reserved | 6 and 7 reserved |
| 4 to 8 | Pet settings | Preserve all eight bytes of each row unchanged | | | |

The checkbox is one byte, 0 or 1. The January recording set rows 0 to 3 to items 4, 11, 55 and 7100. The first two thresholds were 2 percent. All four rows were checked and restored on login. For example, the status and speed rows with zero padding are `37 00 00 00 01 00 00 00` and `BC 1B 00 00 01 00 00 00`. The reserved bytes varied between saves. Write zeros for these bytes when editing character rows. Neither tab has a delay setting.

Pet HP, hunger, cure, resurrection and summon trigger are the apparent order of rows 4 through 8 from the window. Those assignments have not been verified with individual items. Keep their bytes intact, including block offset 68.

## Related action shortcuts

Dragging an action to the bar uses `7156`, independently of potion settings. Each update replaces the complete set. The u32 byte length is `1 + 6 * count`, followed by the u8 count and entries of u8 slot, u8 kind and u32 data. Removing an action omits its slot. Slot 0 is the mouse slot. Slots 1 to 10 correspond to keys 1 through 0 on F1.

Kind `4A` stores the row ID from `actionwnddata.txt` in the low 24 bits and the group in the high byte. Character controls use group `64` hex (1000 gives `0x640003E8`). Emoticons use group `67` hex (4000 gives `0x67000FA0`). The blue eighth icon uses the same group with ID 5000 (`0x67001388`), a pet charm. Its saved value is separate from the gesture command number. Preserve unrelated entries when updating one slot.

## Recovery amounts

Manual and automatic uses share the 0x704C handler. A successful use consumes one unit and starts the existing cooldown. The 1.696 Media item parameters supply the amounts. The timing and scaling follow the community [SRO Codex potion reference](https://srocodex.com/mechanics/potions). Exact rounding and timing still need a live comparison against a reference server.

- Flat HP uses Param1 and effective STR. Flat MP uses Param3 and effective INT. The server takes the character's current level and attributes including equipment and blessings once at use time. Vigor computes each side separately.
- For each bar, the total is `floor(base * (1 + attribute / 416) * 1.02^(level - 1))`. The cumulative amount due after installment `n` is `floor(total * n / 5)`. The first installment is immediate, then four follow a second apart. For example, 120 base MP at level 20 with 30 INT yields 187 MP in steps of 37, 37, 38, 37 and 38.
- Grains apply Param2 percent of maximum HP and Param4 percent of maximum MP immediately, rounded down. The standard small grains use 25%. There is no level multiplier on top of the percentage.
- Overlapping doses keep their individual start times. The server discards a new flat contribution on a bar already covered by pending recovery. Reaching the cap clears that bar's remaining healing, even between installments. For example, if removing a robe fills HP, putting it back on before the next second cannot resume the old HP dose. Vigor continues restoring MP if MP still has room. Death, loading and leaving the world discard pending installments. Zombie inverts HP at each installment.
- The use sends one 0xB04C receipt and one 0x3057 potion effect (damage for inverted HP). Later changes use ordinary bar updates. Natural recovery and skill healing run separately.

To verify, move continuously to exclude passive regeneration. Start well below the cap with auto-use disabled. Compare both bars at use and after each of four seconds. Repeat with a grain, an overlapping dose, Vigor and different STR/INT. Check the stack on rejected use and the bar changes from another character.

## Recovery item cooldowns

The PC 1.696 item-use receipt handler at `00DAABA0` selects the race delay at `00DAADFC` and `00DAAE08`. A nonzero Param2 or Param4 selects 4,000 ms at `00DAAE99`. The first three entries of the dispatch table at `00DAC594` send link 1, 2 or 3 to `0086B490`. In the standard Media rows these are HP (IDs 4–9), MP (11–16) and Vigor (18–23).

| Consumable | Chinese | European |
| --- | ---: | ---: |
| Herb or flat potion | 1 s | 15 s |
| Percentage grain | 4 s | 4 s |

At use time, Panic (status bit 21) adds 4 seconds to HP only. Combustion (bit 22) adds 4 seconds to MP only. Neither affects Vigor. The active deadline belongs to the player and link. Changing stacks, clearing a status or selecting a different size does not change that deadline. The server checks it before consumption and starts a new timer only on success.

To reproduce, use an HP grain, immediately try a regular HP potion, then use MP and Vigor. Only HP should be locked for the four seconds. Repeat in reverse order with a European character for a 15-second HP lock. Check stack counts on rejected requests. Test the last unit of a stack and clearing Panic mid-countdown. A prior official session used two MP herbs 1.207 seconds apart on a Chinese character. The full timing matrix is covered by static inspection and automated tests, with a new live comparison pending.

Run `packed_potion_links_block_swaps_until_the_initiators_exact_deadline` with `SILKROAD_MEDIA_PK2` pointing to the 1.696 server Media archive and `-- --ignored`. The ordinary silkroad-data suite checks both races with individual and combined status masks.

The third row holds an abnormal state potion. The client sends it as an ordinary item use, see [cures](systems/cures.md).

## Regression checks

Run the protocol and agent suites. With a disposable migrated database, run the ignored potion_settings_database_round_trip test. It uses temporary tables to verify both save orders, owner checks, character isolation and the login projection.

For live verification save different HP and MP thresholds in 1.696, enable the master switch and reconnect with the Rust client. Change one value there, teleport, then reconnect with 1.696. Check the other row and additional native settings. Turn the master switch off, reconnect and confirm that both configured rows remain intact. Static inspection and packet tests do not establish live UI behavior.

### Auto-Potion stack changes

With Auto-Potion enabled, the agent checks the saved HP and MP rules when the last unit of a recovery stack is used. For a checked item with an identical reserve, the normal use receipt is followed by a whole-stack inventory move from the lowest matching bag slot into the empty slot. This also applies to manual use of a configured potion while automation is enabled. The move changes the two bag slots and leaves the reuse deadline intact. A different potion size, a disabled rule or an empty reserve does not trigger a move.

To check the transition, leave one small MP potion in the first stack and a full matching stack in another bag slot. Start below the threshold by more than a single dose. Check that the first slot is refilled, the reserve slot empties, and only later successful item uses reduce the new count. Compare both slots after reconnect. Test buying new supplies after completely running out separately.
