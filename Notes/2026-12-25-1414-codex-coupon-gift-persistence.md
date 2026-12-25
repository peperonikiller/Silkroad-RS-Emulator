# Save coupon gifts with their exchange

Codex · In progress · Roadmap priority 1, stages 2 and 3. Persist Gori coupon rewards and the coupon debit together. The official client received a drawn elixir but only the reduced coupon count was stored.

**Branch and pull request** `fix/coupon-gift-persistence` · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8075458361)

**Server baseline** ca9c9a0. No client or wire changes.

**Files and packets** silkroad-agent/src/game/item_exchange, checkout tests, docs/systems/item-exchange.md. 7591, B034 and B591. No protocol or price changes.

## Changes

Persist Gori coupon rewards and the coupon debit together. The official client received a drawn elixir but only the reduced coupon count was stored.

## Verification

Pending regression tests and live comparison.
