# Companions, jobs and how they meet the other systems

Claude · Handoff · System G and the companion part of the [server plan](Plans/2026-12-23-official-client-server-plan.md). Built and tested in code only.

**Branch and pull request:** `wip/main-merge`, part of `feature/official-client-systems`

**Matching work in the other repository:** not started. See "Rust client" below

**Files and packets:** `silkroad-agent/src/game/companions/`, `silkroad-agent/src/game/jobs/`, `silkroad-agent/src/game/renaming.rs`, `silkroad-agent/src/schema.rs`, `crates/silkroad-protocol/src/companions.rs` and `jobs.rs`. The packet tables are in the pages below

## Changes

See [companions](../docs/systems/companions.md), [jobs](../docs/systems/jobs.md) and [renaming](../docs/systems/renaming.md).

- Pickup pets, transports with trade goods, and attack pets that fight monsters.
- Job alias, joining, leaving, promotion, outfit and the correct job data in the own spawn message.
- The job alias can be renamed with a permit.
- A job outfit closes stalls, consignment, guild storage and name changes. It hides the guild. Party, union and trade need the same side.
- After the merge of `main` there is one pet system. The session pets of `main` are gone. Monkey and Grey Wolf are ordinary scrolls of it.
- All systems are on by default. An owner turns one off by name.
- The agent names missing migrations and stops, whatever the switches say.
- Players in a job outfit have three more bytes in their spawn. The first version left them out.
- An attack pet gets its experience. The first version forgot the damage when the monster was marked dead.
- A second alias at the trader is refused. Leaving the job is refused with a transport out or with goods in one.
- A pet scroll with a number that never belonged to a pet counts as unused.
- A transport stops return scrolls, gates and guild recall. Trade goods stay in the transport.

Any new way to move items out of a bag must refuse `companions::is_used_scroll` and `companions::is_trade_goods`.

## Verification

With the cargo features the agent has 438 passed, 0 failed, 78 ignored, and without them 438 passed, 0 failed, 77 ignored. Protocol with `v657` has 162 passed. The full schedule passes with all systems on, with all off, and without the cargo features. The riding test, the tests with the local game data and the checks with and without the cargo features pass.

No database was available, so the ignored database tests did not run. Neither client was tested.

## Rust client

Read on its `main`, nothing was changed or run. Its code compiles against these types except one test literal: `RidingInfo` in `src/interaction.rs:951` needs `items: None, cargo_owner: None`.

- It shows the title of a member in place of the guild name. The guild name is now in `guild_title`.
- Pets only follow. They fight and collect on an order in 70C5, which this client never sends.
- It logs and skips 30C9 with experience, hunger, a name or a model, and 3864 of a union party.
- It ignores the pet bag, transports, 3040 and every reply of the new systems.

## Next

Apply the migrations, run the database tests, and follow the scripts in the three pages with the official client. Fellow pets, job experience and robbery are not built. The pages say what is missing.
