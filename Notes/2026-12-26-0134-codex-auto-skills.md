# Auto-Skills after reconnect

Codex · In progress · Owner request, priority 5 combat. Official 1.696 crash during a drag over an occupied attack slot after reconnect.

**Branch** `fix/auto-skills-reconnect` from 9e7d4ab. Local claim pending permission to publish on issue #54. No overlap found on the board or in active notes.

**Matching work** Verify shared behavior with the Rust client. No new messages planned.

**Files and packets** Agent login/charselect, game/macro_settings, shared protocol if needed, automation documentation. Character spawn and 3555, 7554, B554.

## Changes

Investigating repeated acquired ranks and saved skill references.

## Verification

Official 1.696 exited during assignment of Wolf Bite Spear Lv 9 over the first of four occupied attack slots. The client had just reconnected. No save click observed. Local tests and post-change checks pending.

## Next

Check saved, edited and restored lists against the current learned skill set. Keep live data unchanged.
