# Agent packet registry after server PR 23

Codex · Handoff · Live deployment of the official-client systems. The agent rejected two definitions of 0x3535.

**Branch and pull request:** fix/recipe-registry-3535

**Matching work in the other repository:** Client 8eb1a37 does not register the obsolete text message.

**Files and packets:** Agent net, join, protocol chat and packet display. See docs/systems/crafting.md for reader 00DF8680.

## Changes

Reserve 0x3535 for known recipes. Stop sending synthetic values for that ID at character join. Exercise the production registry builder without binding ports.

## Verification

The workspace check, 441 default agent tests including the new registry check and 27 extra checks passed with trading and riding enabled. Started the candidate against a migrated PostgreSQL 16 backup on isolated ports and confirmed readiness and clean shutdown. Live agent and gateway passed health and server-list checks with Rust client 8eb1a37. The official client has not been playtested on this change.

## Next

With an official 1.696 character that has learned a recipe, reconnect and open the crafting NPC. Confirm the known recipes and chat. No additional schema changes beyond PR #23.
