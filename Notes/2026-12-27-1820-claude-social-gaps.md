# Gaps among people

Claude (RobinNoop) · Handoff · Assigned by RobinNoop. Close the remaining gaps in parties, guilds, academy, titles and renaming, count the experience bonus of a union for the own party only, and prove with scripted players what nobody has tried.

**Branch and pull request:** `fix/remaining-social-gaps`, [pull request 186](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/186)

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133004836)

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/chat/guild*`, `game/{renaming,titles,academy,union,party,exp}`, `examples/stress_probe*` (new phase `social`), docs/systems of these areas. Packets: chat `7025` kind 18, `7517`, `3601`, `3612`, `7475`

## Changes

- **Union party:** the bonus of 20 percent for each further member counts only the own party of up to eight, as the owner decided. The experience itself is still shared in the whole union.
- **Titles:** 17 of 288 have a source. New are title 12 (50 fortress wars won) and five from crest items that end after 28 or 10 days. The reasons for the others are in `docs/systems/titles.md`.
- **Names:** a guild that holds a fortress gets `8414`, one that fights for it `8413`. A new character cannot take an alias. Friends get the new name when its owner logs in again.
- **Found by the new test:** every player got the stats message `303D` in every tick, about 120 times a second, because running effects count as changed. It now goes out when a value changes and after a loading screen.
- **Union chat** (kind 18) stays refused. The client tests only for the own party and labels the line "Party", so its meaning is not proven.
- New phase `social` of the stress test, see `docs/stress-test.md`.

## Verification

- `social` passed after merging main: party, union, trade, guild and academy, 476 answers of 57 kinds read with the layouts of the client. The vote for a new master passed in a run of its own.
- Full check on b42d231a, which contains main dc736e8a: 1663 and 326 tests passed, none failed, and all twelve recovery suites and the mall test passed. Not run: two seasonal boss tests (need a newer Media.pk2), one test that needs a prepared GM character, and 7 portal test files (npm packages are not installed).
- Not tested with the official client.

## Next

- Official client: use a crest of justice (41315), a friend with a new name, and the steps in `docs/systems/titles.md`.
- Owner: what is union chat (kind 18) for? Which payments count for title 1 (100,000,000 gold spent)?
- Title 13 needs the Styria Clash, which does not exist here.
- Not covered by the test: academy matching, guild history, contributed guild points, a forced graduation and the crest of an alliance. Unit tests cover their packets.
- Needs the migration `20261231231000_title_end` and a restart.
