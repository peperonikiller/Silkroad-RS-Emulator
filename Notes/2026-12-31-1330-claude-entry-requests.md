# Requests right after world entry

Claude (Robin) · In progress · Phase 1, stages 2–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8262258119) · `fix/entry-requests` · Server only

The request comparison showed one official recording without an answer to the mail check. A monster had killed the character right after it entered. The server drops most requests of a player who is dead or still loading.

## Changes

- `input/system.rs`: the mail check (70DE), the guide update (70EA) and the trade setting (3537) now pass in that state, like the consignment list (750E) already did.
- The client sends the trade setting once per visit. When it was dropped, nobody could trade with that player until the next login.
- The client repeats the mail check at the next world entry only while it has no answer.

## Verification

- The extended unit test fails without the change.
- Full check and official client: pending.

No migration, no new packet. The server needs a restart.
