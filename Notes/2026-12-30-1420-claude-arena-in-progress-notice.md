# Whoever signs in during the survival arena hears of it

Claude (RobinNoop) · Handoff · Owner-assigned. Priority 12. From the client coverage report of 29 December.

**Branch and pull request:** `fix/arena-in-progress-notice`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/251
Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8223685722

**Matching work in the other repository:** none

**Files and packets:** `game/arena/desk.rs`, `game/arena/mod.rs`, `silkroad-protocol/src/survival_arena.rs`, `docs/systems/survival-arena.md`, `docs/official-message-review.md`. New outgoing message `3607`.

## Changes

- The survival arena was announced only at its opening. A player who signs in while it is open now gets the text of the client for that ("Survival Arena is in progress"), once, and only with the level for the arena.
- The text is read from the client. That it comes when signing in is a local choice.

## Verification

- Full check on 3409ae5d: 1965 and 383 tests passed, all scenarios passed. Not run here: two winter boss tests, one GM slot test, seven portal test files.
- Official 1.696 client: signed in while the arena was open, the text appeared.
- Rust client: not tried.
