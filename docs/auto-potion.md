# Per-character auto-potion

The 1.696 client uses two operations on 0x7554. Section zero is auto-potion. The other automation sections keep their existing session and town restrictions.

- The native save path at 0x006EBE40 through 0x006EBF7D sends action 1, section 0, version 3 (little-endian u16), a header option and a 72-byte block. The observed header option comes from offset 68 of the block.
- Routines 0x00ED43C0 and 0x00ED5290 map HP and MP to the first two eight-byte rows. Each has a little-endian item ID, a percentage byte, a checkbox byte and two padding bytes. Preserve the rest of the block including settings unique to the official UI.
- The master control at 0x006EC785 uses action 0, section 0 and a separate on/off byte. A checked HP or MP row does not establish that the master control is on.
- The agent returns 0xB554 with result 1 after the relevant write succeeds. The world entry packet 0x3555 carries the availability mask and saved sections. The section-zero reader at 0x00E09574 consumes an enabled byte before the version and length-prefixed block.

Apply migration 20261224000001_auto_potion_switch.sql before updating the game agent. Older characters retain their settings with the master switch off until explicitly enabled. The two upserts check ownership and change independent columns, so either packet can arrive first. The client still requests each item use and the agent still validates it.

## Recovery item cooldowns

The PC 1.696 item-use receipt handler at `00DAABA0` selects the race delay at `00DAADFC` and `00DAAE08`. A nonzero Param2 or Param4 selects 4,000 ms at `00DAAE99`. The first three entries of the dispatch table at `00DAC594` send link 1, 2 or 3 to `0086B490`. In the standard Media rows these are HP (IDs 4–9), MP (11–16) and Vigor (18–23).

| Consumable | Chinese | European |
| --- | ---: | ---: |
| Herb or flat potion | 1 s | 15 s |
| Percentage grain | 4 s | 4 s |

At use time, Panic (status bit 21) adds 4 seconds to HP only. Combustion (bit 22) adds 4 seconds to MP only. Neither affects Vigor. The active deadline belongs to the player and link. Changing stacks, clearing a status or selecting a different size does not change that deadline. The server checks it before consumption and starts a new timer only on success. No changes to healing, saved rules, packet formats or reconnect persistence.

To reproduce, use an HP grain, immediately try a regular HP potion, then use MP and Vigor. Only HP should be locked for the four seconds. Repeat in reverse order with a European character for a 15-second HP lock. Check stack counts on rejected requests. Test the last unit of a stack and clearing Panic mid-countdown. A prior official session used two MP herbs 1.207 seconds apart on a Chinese character. The full timing matrix is covered by static inspection and automated tests, with a new live comparison pending.

Run `packed_potion_links_block_swaps_until_the_initiators_exact_deadline` with `SILKROAD_MEDIA_PK2` pointing to the 1.696 server Media archive and `-- --ignored`. The ordinary silkroad-data suite checks both races with individual and combined status masks.

The third row holds an abnormal state potion. The client sends it as an ordinary item use, see [cures](systems/cures.md).

## Regression checks

Run the protocol and agent suites. With a disposable migrated database, run the ignored potion_settings_database_round_trip test. It uses temporary tables to verify both save orders, owner checks, character isolation and the login projection.

For live verification save different HP and MP thresholds in 1.696, enable the master switch and reconnect with the Rust client. Change one value there, teleport, then reconnect with 1.696. Check the other row and additional native settings. Turn the master switch off, reconnect and confirm that both configured rows remain intact. Static inspection and packet tests do not establish live UI behavior.
