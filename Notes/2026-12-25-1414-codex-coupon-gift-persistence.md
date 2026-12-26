# Save coupon gifts with their exchange

Codex · Handoff · Roadmap priority 1, stages 2 and 3. Persist Gori coupon rewards and the coupon debit together. The official client received a drawn elixir but only the reduced coupon count was stored.

**Branch and pull request** `fix/coupon-gift-persistence` · [Draft #71](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/71) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8075458361)

**Server baseline** ca9c9a0. No client or wire changes.

**Files and packets** silkroad-agent/src/game/item_exchange, checkout tests, docs/systems/item-exchange.md. 7591, B034 and B591. No protocol or price changes.

## Changes

Persist Gori coupon rewards and the coupon debit together. The official client received a drawn elixir but only the reduced coupon count was stored.

## Verification

Official iSRO 1.696, 1P, Magic POP Guide Gori. On the existing QA service, exchanging item 39576 displayed an elixir and spent a coupon (3 → 2). PostgreSQL showed no reward and it disappeared on reconnect. The exact QA revision was not pinned. The regression also failed on ca9c9a0, with one checkout change instead of two.

On isolated server 0835c2a, a forced PostgreSQL constraint failure rolled back the gift and debit. The client showed “User is busy.” Removed the test fault and reopened the window to retry. One exchange increased a stack from 2 to 3 and left 2 coupons. Exchange All spent the remaining 2 and raised the other stack from 2 to 4. Redeemed 41296 for Sinnok’s Bow +7 (25205). After reconnect the bow, both totals, empty coupon slots and 10,000 gold agreed with the database.

Locked offline workspace check passed. Agent, protocol and agent-persistence suites passed (881 passed, 116 ignored). All nine focused exchange tests passed with local Media, including the previously failing regression. No migration or protocol change. Restart the agent with the fix. This cannot recover previously lost rewards.

Headless Rust client 448d6b6 connected to the same patched host and loaded the saved +7 bow at durability 89, counts 3 and 4, no coupons and unchanged gold. The Rust exchange UI is still absent. This check covers loading the result only.

## Next

Review and restart the agent after deployment. Other gift groups were not individually played. Rust coupon interaction remains separate.
