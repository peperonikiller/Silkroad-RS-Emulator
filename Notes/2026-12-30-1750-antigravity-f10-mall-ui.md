# Upgrade F10 Item Mall embedded web UI

Coldsac / Antigravity · Handoff · Priority 15 (F10 Item Mall, owner-requested) · [Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8238480464) · Redesign the script-free F10 web shop (`game-shop.mjs`) to resemble iSRO's Item Mall layout with a category sidebar, item card grid, sorting, and balance preview.

**Branch and pull request:** `feature/f10-mall-ui` (PR pending)

**Matching work in the other repository:** none (web shop UI only)

**Files and packets:** `tools/smc/community/game-shop.mjs`, `tools/smc/community/cart.test.mjs`. No packet or schema changes.

## Changes

- Kept all security invariants unchanged: script-free HTML, strict CSP (`default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'`), per-window `__Secure-rr-game-<slot>` cookie, `Origin`/`Sec-Fetch-Site` checks, single-use CSRF & cart confirmation nonces, and `road_f10_live` verification.
- Updated F10 layout in `tools/smc/community/game-shop.mjs` using the RustyRoad ink palette (`#080807` background, warm-white text, restrained `#ffca58` gold accents) tailored for the narrow embedded browser:
  - Compact top header with active character name, separate **Normal Silk** and **Premium Silk** balances, and **Cart (N)** link.
  - **Normal Silk / Premium Silk** top tabs and a left **category sidebar** listing each enabled tab with its offer count (plus search and sort: `Name A–Z`, `Price: Low–High`, `Price: High–Low`).
  - **2-column item card grid** (8 per page) showing the `32×32` Media icon, item title and quantity, category, price badge, `Add`, and `Review`.
  - **Review / detail panel** with enlarged icon, item code, category, tooltip description, Silk **before → after** balance preview, inline insufficient-Silk warning, `Confirm purchase`, `Add to cart`, and `Cancel`.
- Added unit tests in `tools/smc/community/cart.test.mjs` covering category sidebar counts/filtering, sorting, review balance preview (sufficient and insufficient Silk), and script-free CSP headers.

## Verification

- `node --test tools/smc/community/cart.test.mjs tools/smc/community/mall.test.mjs`: `4 pass; 0 fail; 1 skipped` (DB integration test skipped because `SILKROAD_MALL_TEST_DATABASE` was not set).
  - Covers cart add/remove/less/checkout replay protection, category sidebar counts & filtering, price sorting, balance preview (sufficient and insufficient Silk warning), XSS escaping, window cookie isolation, strict CSP (`default-src 'none'`), and zero `<script>` tags.
- Kept `Confirm purchase` rendered on insufficient Silk review so existing server-side rejection flow (`mall.test.mjs`) stays unchanged while showing the inline shortfall warning.
- Live official-client F10 embedded browser visual check: pending deployment/restart of the community site.
- Rust client: not changed or tested.

## Next

- Run `node --test tools/smc/community/cart.test.mjs tools/smc/community/mall.test.mjs`.
- Live visual check inside the official 1.696 F10 embedded browser (no migration or protocol change; community site restart picks up the updated HTML/CSS).
