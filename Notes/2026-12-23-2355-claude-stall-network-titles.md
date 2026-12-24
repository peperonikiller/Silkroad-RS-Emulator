# Stall network and titles

Claude · Handoff · Priority 1, server first. Assigned by the lead. The official client searches all stalls and buys from a distance, and characters earn and wear titles.

**Branch and pull request:** `rs/stallnet`, merged by the lead

**Matching work in the other repository:** none

**Files and packets:** `game/stall`, `game/titles`, `chat/links.rs`, protocol modules `stall_network` and `titles`. 7461 to 7463, 7602, 3601, 3612 and the title in the player spawn

## Changes

- Switch `stall_network`: search, page, close and buy. A purchase uses the same function and transaction as one at the stall. Every changed good gets a new offer number, so an old search row buys nothing.
- Switch `titles`: eight titles for kills, with lists, progress, wearing, the title in the spawn and title links in chat.
- Item link IDs now start above every title ID, because both use the same mark in a chat line.
- 3567, 70DB, 7586, 759D, 7450 and 7451 stay unhandled. The reasons are in `docs/systems/request-identification.md`.
- After a review: title progress is sent only for achievements the client knows, and a page of the stall network waits while a purchase is being saved.

## Verification

- `silkroad-agent` with `player-exchange` and `riding-horses`, after merging `feature/remaining-systems`: 469 passed, 85 ignored, none failed.
- `silkroad-protocol` with `v657`: 170 passed. `cargo check` of the agent without features passed.
- Run alone with the local media archive: both `full_schedule` tests and the test of the title tables passed.
- Not run: `stored_kills_give_one_title`, which needs a disposable migrated database. The SQL was checked by eye only.
- Official client: pending. Rust client: pending, it has neither system.

## Next

- Apply `20261229000010_titles.sql` and restart the agent.
- Run the test scripts in `docs/systems/stalls.md` and `docs/systems/titles.md` with the official client.
- Owner decisions: a commission of 1% in the stall network (recommended: none), and titles for trades, spent gold and contests (recommended: later).
