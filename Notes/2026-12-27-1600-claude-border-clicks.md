# Clicks behind the border of a map square

Claude · Handoff · Follow-up of PR 164, found while playing main `5f91308` in the official client, assigned by RobinNoop.

**Branch:** `fix/wreck-seam`

**Pull request:** [168](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/168)

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8126924018)

**Matching work in the other repository:** none needed. The Rust client sends places between 0 and 1920, those bytes are the same as before.

**Files and packets:** `silkroad-protocol/{movement,mounts}.rs`, `agent/system.rs`, `game/action.rs`, `7021`, `70C5`, `7074`

## What was wrong

On a floor that reaches over the border of its map square, such as the deck of the shipwreck, the official client keeps naming the square it stands in. A click 3 m behind the border arrives as region 29427, `x` -30. The server read `x` and `z` without a sign, so it looked for a place 6.5 km away, found no map there and ignored the click. The player stood at the border. PR 164 opened the other squares of a copy, but its test named the square behind the border, which the client does not do here.

## Changes

- `x` and `z` of a place in the field have a sign (`7021`, `70C5` and the messages that share the type).
- The server first finds the square that is really meant. The rules for switched-off regions, copies and dungeons use that one, so a click cannot lead out of a copy this way.
- A mounted player and a blink skill may aim over the border too. Before, everything outside 0 to 1920 was refused. This was found in the code. It was not tried in the game.
- Refused steps and stops at walls are in the debug log (`silkroad_agent::agent::system=debug`).

- `every_mall_package_reaches_the_bag_once` expects 839 shop entries instead of 837. The two Genie's Lamps came with `7cfa02e`. It is an ignored test with a copy of a real shop list, so the usual runs did not show it.

## Verification

Official client, two players, build `ad2edeb`:

- Both walked through the wreck over the border at X 20736, one of them in both directions. Client and server had the same position at every stop that was compared, also at walls and barrels.
- One player saw the other behind the border in the right place.
- The summon window shows the level (PR 164), and the summon worked.
- Fellow pet (PR 164): two calls and a login next to it without a crash, sensible values in the window, and the ride was seen by the second player.
- Gori (PR 164): a sword with +3 became a spear with +3, in the bag and in the database.

Full run on `ad2edeb` with a database and the live script client: 1,548 regular and 295 database tests and all 12 scenarios passed. The mall test failed on the old number and passes with 839 (only that test was repeated).

Not run: two tests that need a data pack with the winter bosses, `gm_is_limited_to_the_selected_slot`, and seven portal test files without npm packages.

## Next

- Ride and blink over a border in the official client.
- Walk through the Pharaoh's Tomb and to the far end of the wreck.

No migration. The agent needs a restart.
