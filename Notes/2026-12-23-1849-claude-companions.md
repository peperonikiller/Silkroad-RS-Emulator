# Companions, jobs and how they meet the other systems

Claude · Handoff · System G and the companion part of the [server plan](Plans/2026-12-23-official-client-server-plan.md). Built and tested in code only.

**Branch and pull request:** `wip/sys-companions`, part of `feature/official-client-systems`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/companions/`, `silkroad-agent/src/game/jobs/`, `silkroad-agent/src/game/renaming.rs`, `crates/silkroad-protocol/src/companions.rs` and `jobs.rs`. The packet tables are in the pages below

## Changes

See [companions](../docs/systems/companions.md), [jobs](../docs/systems/jobs.md) and [renaming](../docs/systems/renaming.md).

- Pickup pets, transports with trade goods, and attack pets that fight monsters.
- Job alias, joining, leaving, promotion, outfit and the correct job data in the own spawn message.
- The job alias can be renamed with a permit.
- A job outfit closes stalls, consignment, guild storage and name changes. It hides the guild. Party, union and trade need the same side.
- A transport stops return scrolls, gates and guild recall. Trade goods stay in the transport.

Any new way to move items out of a bag must refuse `companions::is_used_scroll` and `companions::is_trade_goods`.

## Verification

After the last merge: agent 432 passed, 0 failed, 75 ignored. Protocol with `v657` 160 passed. The full schedule, the riding test, the tests with the local game data and the checks with and without the cargo features pass.

No database was available, so the ignored database tests did not run. Neither client was tested.

## Next

Apply the migrations, run the database tests, and follow the scripts in the three pages with the official client. Fellow pets, job experience and robbery are not built. The pages say what is missing.
