# Fix the server review findings

Claude · In progress · Owner request. Fix findings S1 to S40 from the server code review on one branch.

**Branch and pull request:** `fix/server-review-findings`, not opened yet

**Matching work in the other repository:** none planned

**Files and packets:** combat, login, gateway, shard, persistence, quests, networking, guild, chat and mail code in the agent and its crates. New migrations from `20261226000001`. Please check here before editing those areas.

## Changes

In progress. See the [server review](CodeReview/2026-12-23-server-review.md) for each finding.

## Verification

Compile checks and tests in code only. Database tests and the official client will need another PC.

## Next

Finish the fixes, then list the checks that still need a database or the official client.
