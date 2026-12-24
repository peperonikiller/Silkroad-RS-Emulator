# RustyRoad branding and character entry

Codex · Handoff · Owner requested the RustyRoad rebrand and Rusty server display name. The test session also exposed an oversized quest marker list on login.

**Branch and pull request:** `feature/rustyroad`

**Matching work in the other repository:** [Client note](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/Notes/2026-12-24-1200-codex-rustyroad.md). No new packet types.

**Files and packets:** Agent default shard name, login and respawn quest markers, 0x30D6.

## Changes

Keep the one-byte snapshot count and send excess markers as individual updates. Rename the default shard to Rusty.

## Verification

A character entry request failed three times on 6ebf316. The server reported 275 markers in the one-byte 0x3013 list. Tested 0, 254, 255, 256, 275, and 706 markers, including order and completeness. The agent passed 681 tests with 110 opt-in cases skipped. Deployed the agent when idle. Shard 1 advertises Rusty. The first follow-up login reached Finished loading on a different account.

## Next

A second test with the affected account reached Finished loading without the 275-marker error. Both client processes were running, so individual client verification of all map icons is pending. The server saved one acceptance and completion of quest 1141, and the pending reward cleared. The four existing job merchant placement warnings were present before this change.
