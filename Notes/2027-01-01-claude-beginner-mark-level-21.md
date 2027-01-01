# End the Beginner's Mark at level 21 for everybody nearby

Claude · In progress · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8285058683)

**Branch:** `fix/beginner-mark-level-21`

## Fault

The mark ends above level 20, but the server only changed its own state at the level up. The player and those nearby saw the mark until the next spawn.

## Change

When a level ends a shown mark, the server sends `B402` once to the player and everybody who sees them. A mark that was off already sends nothing. The saved choice stays as it is.

No migration. The agent needs a restart.

## Checks

See the pull request.
