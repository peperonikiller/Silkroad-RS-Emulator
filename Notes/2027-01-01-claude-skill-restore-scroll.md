# Scroll of Skill Restore takes everything back

Claude · Done · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8290410792)

**Branch:** `feat/skill-restore-scroll`

## Before

The server checked the request `74F8` and always refused it, because the client has no message for a successful reset.

## Change

The client sets a flag with the request and drops the skills of its hotbar when it reads the character the next time. So the server takes the scroll, all skills and all masteries in one transaction, pays back the skill points and spawns the character again at the same place. Details and client addresses: [skill-recall.md](../docs/systems/skill-recall.md).

No migration. The agent needs a restart. The Rust client needs the use of the scroll, `B4F8 01` and the same handling of its hotbar.

Also corrected: in `docs/auto-potion.md` the switch of the status row is byte 4, as Sky found in the official recording.

## Checks

- Official client, local server with this branch: a level 30 character with a sword mastery of 30, three skills and two skill shortcuts uses item 40557. The world loads again in place. Skills, mastery and shortcuts are gone, 533 points are back, one scroll is used. A second scroll is refused with "no skill points to reset" and stays, in the same session and after a new sign-in. The state survives the sign-in.
- Not tried in the game: a running own buff (refused), death during the reset, the level limits of 42275. Tests cover them.
- New tests for the plan, the transaction, the load in place and the refusals, one with all player skills of the packed data.
- Full server check at 5d045d28: 2101 normal and 408 database tests passed, 0 failed, all 12 play scenarios passed. Not run: two winter boss tests (newer Media.pk2), one game master test, 14 website test files (npm packages).
