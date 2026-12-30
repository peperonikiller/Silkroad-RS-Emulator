# The protection of an item on the ground ends for everybody

Claude (RobinNoop) · Handoff · Owner-assigned. Priority 12. From the client coverage report of 29 December.

**Branch and pull request:** `fix/ground-item-unlock`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/250
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8223041223

**Matching work in the other repository:** none

**Files and packets:** `game/drop.rs`, `silkroad-protocol/src/inventory.rs`, `docs/official-message-review.md`, `docs/official-request-triage.md`. New outgoing message `304D`.

## Changes

- The two temple coins become free for everybody after 30 seconds. The clients of other players were never told and kept showing them as locked. The server now sends `304D` to everybody who sees the coin.
- Which loot becomes free, and when, is unchanged.
- Checked for the report, no work needed: `3156` is read by the same function as `B155`, which the server sends. `3104` is covered by `30FF`. The three senders with a variable ID are developer tools.

## Verification

- Full check on fbdbe6e9: 1964 and 383 tests passed, all scenarios passed. Not run here: two winter boss tests, one GM slot test, seven portal test files.
- Official 1.696 client, two players on a local server where Mangyangs dropped the silver coin for this test: 8 seconds after the kill the client of the other player sent no request for the coin at all. After 30 seconds the same click picked it up, in both directions. So before this change nobody else could take a free coin, although the server allowed it.
- Rust client: not tried.
