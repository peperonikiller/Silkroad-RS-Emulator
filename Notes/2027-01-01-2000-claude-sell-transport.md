# Sell a transport back to the stable

Claude (Robin) · In progress · Owner assignment, official-client compatibility · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8296142167) · `feat/sell-transport` · Server only

The server checked `70C7` and then refused every sale. The owner decided: an empty transport sells for half of what the player pays for it in the shops.

`silkroad-agent/src/game/companions` (`transport_sale.rs`, `store.rs`, `commands.rs`, `show.rs`), `world/data.rs`. Packets 70C7, B0C7, B034. No protocol change, no migration.

## Changes

- Gold, scroll and stored transport change in one transaction. The scroll goes too, otherwise it would call the same transport again.
- Price: half of the lowest gold price in the shop lists, rounded down (400 to 2,700 gold).
- All stables of the client data, also the ones whose code ends in a number.
- See [transport sale](../docs/systems/transport-sale.md).
