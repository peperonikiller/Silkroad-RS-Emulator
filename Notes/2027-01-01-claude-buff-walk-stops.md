# Stop after walking up to a party member for a buff

Claude · In progress · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8284944583)

**Branch:** `fix/buff-walk-stops`

## Fault

A targeted party buff out of range makes the server walk the caster into range and cast there. Since 74a10cf0 an instant buff no longer ends a walk. That is meant for players who cast while they run, but the server's own walk went on as well, so the caster kept walking after the cast.

The test `packed_party_buff_walks_only_for_a_nearby_member_and_pays_once` failed for this reason.

## Change

The walk to the ally ends on arrival in range, before the cast is asked for. An instant buff during the player's own walk still does not stop it. A new test holds that down.

No migration. The agent needs a restart.

## Checks

See the pull request.
