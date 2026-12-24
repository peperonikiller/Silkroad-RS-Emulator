# Add the missing official-client systems

Claude · In progress · Owner request. Build the systems from Stage 3 of the [server plan](Plans/2026-12-23-official-client-server-plan.md) and identify the Stage 4 requests.

**Branch and pull request:** `feature/official-client-systems`, built on [server PR 20](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/20)

**Matching work in the other repository:** none planned

**Files and packets:** all 123 unhandled requests in the plan except the Item Mall request `7121`. New modules under `silkroad-agent/src/game` and `silkroad-agent/src/chat`, new protocol files, migrations from `20261227000001`, and pages in `docs/systems`. Please check here before starting one of these systems.

## Changes

In progress. Every system is on by default and can be turned off by name. PvP is allowed only when both players turned on free PvP and are outside towns, and costs no items or EXP. Fortress, arena, dungeons and events come last.

## Verification

Layouts are read from the official client's code. Tests run in code only.

## Next

Database and official-client tests on the test-server PC.
