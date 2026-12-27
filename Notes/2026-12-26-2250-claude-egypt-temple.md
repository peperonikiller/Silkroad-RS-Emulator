# Egypt temple

Claude (RobinNoop) · In progress · Assigned by the owner. Build the shrines, points and periods of the Egypt temple. No test with the official client yet.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8110968712

**Branch and pull request:** `feature/egypt-temple`, no pull request yet

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/egypt_temple/`, `egypt_temple_data.rs`, `more_quests.rs`, small hooks in `quest.rs`, `target.rs`, `recovery.rs`, `caves.rs` and `unique.rs`, `silkroad-protocol` (`egypt_temple.rs`, `world.rs`), the quest transaction, `tools/egypt_quests.py`. Packets `74DF`, `B4DF`, `74E0`, `B4E0`, `34E1`, `300C` with `0C17`, `0C18` and `0C1A`, `304E` kind `10`, `B045` and `705A` for the portals.

## Changes

- Portals to the six shrines with the conditions of the client data, and the rules for who has to leave.
- Quests of the temple earn points for the own union, in the transaction of the turn-in.
- Periods in the configuration decide once which union may enter.
- 27 quests generated, 24 of them open. 556 to 558 wait for a place for Haroeris.

[Egypt temple](../docs/systems/egypt-temple.md) has the rules, the evidence and the local choices.

## Verification

- `cargo test -p silkroad-agent --bin silkroad-agent` without the ignored tests: 1088 passed. Two tests with real data were changed after that run and pass on their own.
- `cargo test -p silkroad-protocol`: 209 library tests and the 2 new ones in `tests/egypt_temple.rs` passed.
- With the real archives: floors, walking routes, gods, all 27 quests and the full schedule passed. Quest coverage went from 785 to 809 offered quests.
- **Not run:** everything that needs a database. That includes `a_period_is_decided_once` and `wang_pai_hunts`, which cover the periods and the points in the turn-in.
- Official client: not tested. Rust client: not tested.

## Next

- Apply the migration `20261231200000_egypt_temple.sql` before the start.
- Test with the official client, steps on the page above.
- `feature/forgotten-world` also answers `705A` for portals. Whoever merges second must let `forgotten::enter` skip the portals of the temple.
- The server had `34E1` as an attendance icon that it never sent. The client code shows that it is the point icon of the temple, so the old definition is gone.
- The owner decides about the times and about a place for Haroeris. Seth stands 12 meters in front of its place in the data, because walls surround that place.
