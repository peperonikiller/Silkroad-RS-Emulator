# Keep the choice of the Beginner's Mark

Claude · Done · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8283853171)

**Branch:** `fix/beginner-mark-saved`

## Found with the official client

The box "Beginner's Mark" (Option, Setting, Display) sends `7402 00` when it is switched off and `7402 01` when it is switched on. The server answers `B402` and the mark disappears or comes back for the player and for a second player nearby.

The client sends nothing at the next login, and its option box shows what the character data says. The server only read `characters.beginner_mark` and no code wrote it, so the choice was lost with the session.

## Change

- The agent saves the choice, one write per character at a time.
- Players who come near later get the chosen state from the spawn data as well.
- The mark cannot be switched on above level 20.

No migration. The agent needs a restart.

## Checks

- Official client, local server with this branch, two players: level 5 switches the mark off, signs out and in again. The mark stays hidden for the player and the other one, and the option box is empty.
- New tests `the_beginner_mark_follows_the_option_up_to_level_20` and `the_choice_of_the_beginner_mark_is_saved_for_the_owner_only`.
- Full server check on ac06d75f: 2,096 standard and 406 asset or database tests passed, all 12 scenarios passed. Two tests fail on main without this branch too, see pull request 329.
- Open: nobody near a player who reaches level 21 gets a message that the mark ends. They see it until the player appears anew. The rule above level 20 was tested by the suite only.
