# Exchange a weapon or armour piece for another kind

Claude (RobinNoop) · In progress · Owner decision of 26 December: the new item keeps everything. Answers the client's 758B at Gori.

**Branch and pull request:** `feature/equipment-type-exchange`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109725369)

**Matching work in the other repository:** none

**Files and packets:** `game/item_exchange/equipment.rs`, `alchemy/stones.rs`, packets 758B and B58B, NPC menu bit 33 (hexadecimal)

## Changes

- [Another kind of weapon or armour](../docs/systems/item-exchange.md#another-kind-of-weapon-or-armour): one word of the item code changes, the fee is 15 percent of the old price, and stats, blue options, sockets and wear stay.
- The gemstone in the same window (758A) stays closed.

## Verification

TESTS

## Next

Follow steps 7 to 9 for the official client in the page. No migration. Restart the agent.
