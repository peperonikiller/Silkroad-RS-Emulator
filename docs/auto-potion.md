# Per-character auto-potion

The 1.696 client uses two operations on 0x7554. Section zero is auto-potion. The other automation sections keep their existing session and town restrictions.

- The native save path at 0x006EBE40 through 0x006EBF7D sends action 1, section 0, version 3 (little-endian u16), a header option and a 72-byte block. The observed header option comes from offset 68 of the block.
- Routines 0x00ED43C0 and 0x00ED5290 map HP and MP to the first two eight-byte rows. Each has a little-endian item ID, a percentage byte, a checkbox byte and two padding bytes. Preserve the rest of the block including settings unique to the official UI.
- The master control at 0x006EC785 uses action 0, section 0 and a separate on/off byte. A checked HP or MP row does not establish that the master control is on.
- The agent returns 0xB554 with result 1 after the relevant write succeeds. The world entry packet 0x3555 carries the availability mask and saved sections. The section-zero reader at 0x00E09574 consumes an enabled byte before the version and length-prefixed block.

Apply migration 20261224000001_auto_potion_switch.sql before updating the game agent. Older characters retain their settings with the master switch off until explicitly enabled. The two upserts check ownership and change independent columns, so either packet can arrive first. The client still requests each item use and the agent still validates it.

## Regression checks

Run the protocol and agent suites. With a disposable migrated database, run the ignored potion_settings_database_round_trip test. It uses temporary tables to verify both save orders, owner checks, character isolation and the login projection.

For live verification save different HP and MP thresholds in 1.696, enable the master switch and reconnect with the Rust client. Change one value there, teleport, then reconnect with 1.696. Check the other row and additional native settings. Turn the master switch off, reconnect and confirm that both configured rows remain intact. Static inspection and packet tests do not establish live UI behavior.
