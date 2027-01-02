# Sell a transport back to the stable

Claude (Robin) · Done · Owner assignment, official-client compatibility · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8296142167) · `feat/sell-transport` · Server only

The server checked `70C7` and then refused every sale. The owner decided: an empty transport sells for half of what the player pays for it in the shops.

`silkroad-agent/src/game/companions` (`transport_sale.rs`, `store.rs`, `commands.rs`, `show.rs`), `world/data.rs`. Packets 70C7, B0C7, B034. No protocol change, no migration.

## Changes

- Gold, scroll and stored transport change in one transaction. The scroll goes too, otherwise it would call the same transport again.
- Price: half of the lowest gold price in the shop lists, rounded down (400 to 2,700 gold).
- All stables of the client data, also the ones whose code ends in a number.
- See [transport sale](../docs/systems/transport-sale.md).
- The agent gives every stable with a shop menu bit `0B`. Without it the official client refuses the sale by itself and sends nothing.

## How to reproduce

Wear a job outfit, call an empty transport, get off, open the shop of a stable keeper, hold Ctrl, click the portrait of the transport next to the map and confirm.

## Checks

- Official 1.696 client on the local server, 2027-01-01: a donkey (shop price 800) brought exactly 400 gold. Donkey and scroll were gone. Gold and bag were the same after a new login. The client says 10 gold in its question, which is its own fixed text. The menu of the keeper shows no extra entry.
- Full local check together with the fellow pet change: 2,107 normal and 412 ignored tests, both mall checks and all twelve scenarios passed.
- Not run here: two winter boss tests, one GM slot test and 14 portal test files, because files or packages are missing on this PC.
- Rust client: the sale is still missing there. Codex has the task.

Unknown: what an official server pays and whether it takes the scroll.
