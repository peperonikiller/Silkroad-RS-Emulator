# Stop after walking up to a party member for a buff

Claude · Done · Roadmap priority 1 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8284944583)

**Branch:** `fix/buff-walk-stops`

## Fault

A targeted party buff out of range makes the server walk the caster into range and cast there. Since 74a10cf0 an instant buff no longer ends a walk. That is meant for players who cast while they run, but the server's own walk went on as well, so the caster kept walking after the cast.

The test `packed_party_buff_walks_only_for_a_nearby_member_and_pays_once` failed for this reason.

## Change

The walk to the ally ends on arrival in range, before the cast is asked for. An instant buff during the player's own walk still does not stop it. A new test holds that down.

No migration. The agent needs a restart.

## Checks

- Official client, local server with this branch, party of two: a cleric casts Force Blessing (10380) from about 37 m. The server walks them closer, stops them with `B021`, and only then sends the cast and the buff. No walk follows.
- The failing test passes again. The new test `packed_instant_party_buff_keeps_the_walk_of_the_player` passes too. A cast during the player's own walk was tested by the suite only.
- Full server check on c30351d6: 2,096 standard and 408 asset or database tests passed, all scenarios passed. `tools/smc/pouch.test.mjs` fails on main too.
