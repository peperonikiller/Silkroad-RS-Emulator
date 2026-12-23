# Pickup pets and the job messages

Claude · Handoff · Systems G and the companion part of the [server plan](Plans/2026-12-23-official-client-server-plan.md). Pickup pets are built and tested in code. Jobs are only documented.

**Branch and pull request:** `wip/sys-companions`, part of `feature/official-client-systems`

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/companions/`, `crates/silkroad-protocol/src/companions.rs`, migration `20261227000003`. Packets 7116, 7117, 7420, 3040, 30C8, 30C9, the pet operations of 7034 and 704C, and operation 8 of 70C5

## Changes

See [companions](../docs/systems/companions.md) and [jobs](../docs/systems/jobs.md). The companion packets are now registered without the `riding-horses` feature. The B0C5 failure with reason zero was four bytes short for the official client and is corrected, also for horses.

## Verification

Codec tests and behaviour tests pass. The scroll test with the local Media.pk2 and the full schedule test pass. The database test `a_pet_and_its_bag_are_stored_together` did not run, because no database was available. Neither client was tested.

## Next

Apply the migration, run the database test and follow the script in the companions page with the official client. Any new way to move items out of a bag must refuse used scrolls with `companions::is_used_scroll`. For jobs, correct the order of `JobInformation` first.
