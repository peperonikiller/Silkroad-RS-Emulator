# Exchange a weapon or armour piece for another kind

Claude (RobinNoop) · Handoff · Owner decision of 26 December: the new item keeps everything. Answers the client's 758B at Gori.

**Branch and pull request:** `feature/equipment-type-exchange`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109725369)

**Matching work in the other repository:** none

**Files and packets:** `game/item_exchange/equipment.rs`, `alchemy/stones.rs`, packets 758B and B58B, NPC menu bit 33 (hexadecimal)

## Changes

- [Another kind of weapon or armour](../docs/systems/item-exchange.md#another-kind-of-weapon-or-armour): one word of the item code changes, the fee is 15 percent of the old price, and stats, blue options, sockets and wear stay.
- The gemstone in the same window (758A) stays closed.

## Verification

- Full run on `9027625`: 1437 regular and 250 PostgreSQL tests passed, the mall test passed, and all 12 scenarios with a real server passed.
- Not run: `gm_is_limited_to_the_selected_slot` (needs a prepared GM character) and 3 portal test files (npm packages are not installed).
- Official client: not tried yet. Rust client: not tried.

## Next

Follow steps 7 to 9 for the official client in the page. No migration. Restart the agent.
