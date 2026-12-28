# Consignment feedback

Codex (Pep) · Handoff · Priority 10, owner assignment. Keep the Specialty Goods Sack synchronized when the job manager accepts a batch.

**Branch and pull request** — `fix/consignment-feedback` on 73a1687d, local. [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8136679349).

**Matching work in the other repository** — None. The Rust client has no consignment screen in this checkout.

**Files and packets** — `silkroad-agent/src/game/jobs/{commands,runs,sack,tests}.rs`, `crates/silkroad-protocol/src/{inventory,jobs}.rs`, `docs/systems/jobs.md`. 7533/B533 and B034 operation 33 hex.

## Changes

Clear each consumed specialty stack after commit and before the success reply. The official client scans for remaining stacks and retries immediately. Preserve the sack on refusal and on payout. Return the pending settlement and in-progress messages for outstanding consignments. Existing individual timer and stone awards remain local rules. Shared caravan scheduling and changes to old transport cargo are outside this patch.

## Verification

- Official 1.696 static review of action 5, trade inventory removal and error dispatch. No game binary changes. Interactive verification pending.
- Server, persistence and protocol suites passed 1,421 tests with 309 skipped. Fourteen isolated checks passed across 1.696 and 1.708 data, including reload and single payment. Packet tests cover 1, 5, 7 and 120 boxes and refusal.
- Rust client walkthrough not run. No database migration. Installed agent 121086B0FA63 from tree 56777b60 and verified it accepts logins after restart.

## Next

In the official client, wear the matching job outfit. Submit two stacks once, verify the sack empties and only one success appears. Reopen, check early settlement, then collect once at maturity and check the Item Storage Box. Confirm a relog does not restore the boxes.
