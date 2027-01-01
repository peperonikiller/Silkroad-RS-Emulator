# Keep the choice of the Beginner's Mark

Claude · In progress · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8283853171)

**Branch:** `fix/beginner-mark-saved`

## Found with the official client

The box "Beginner's Mark" (Option, Setting, Display) sends `7402 00` when it is switched off and `7402 01` when it is switched on. The server answers `B402` and the mark disappears or comes back for the player and for a second player nearby.

The client sends nothing at the next login. The server only read `characters.beginner_mark` and never wrote it, so the mark was back after signing in again.

## Change

- The agent saves the choice, one write per character at a time.
- Players who come near later get the chosen state from the spawn data as well.
- The mark cannot be switched on above level 20.

No migration. The agent needs a restart.

## Checks

See the pull request.
