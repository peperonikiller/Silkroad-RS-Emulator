# Gates between two fields

Claude · Handoff · Found while playing main `85aeafb` in the official client, assigned by RobinNoop. The gates to the peak of Mount Roc and in Egypt were not there.

**Branch and pull request:** `fix/field-gates`, [PR 163](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/163)

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8125334325)

**Matching work in the other repository:** none. The Rust client reads `B045` through the shared crate and needs the same server revision.

**Files and packets:** `game/{caves,target}.rs`, `silkroad-data/teleport.rs`, `silkroad-protocol/world.rs`, `B045` for building 24303

## Changes

- The server placed a gate in the field only if it led into a dungeon, was a return point or a town. Gates that lead to another field were missing, among them 160 (Mount Roc) and 178 to 181 (Egypt). Now they stand there. The gates in the copies of the Pharaoh's Tomb are still put up by the copies alone.
- The reply for the Roc gate has the lowest and the highest level in front of the menu, as the client reads it.

## Verification

- New tests with the client archives: each gate between two fields is placed once, near its arrival, and offers its way. The bytes of the new reply.
- `check-full` on `de35a55`: 1,538 regular and 291 database tests, the mall test and all live scenarios passed. Not run: the GM slot test and 7 website test files.

## Next

- Restart the server. No migration.
- A try of the gates in the official client.
