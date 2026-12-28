# Quest, attack and name faults from the play test

Claude (RobinNoop) · Handoff · Official-client compatibility, assigned by the owner's coordinator. Fix five observations of the play test of 28 December with the official 1.696 client.

**Branch and pull request:** `fix/quest-and-attack-playtest`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/208

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8163757302

**Matching work in the other repository:** none

**Files and packets:** `agent/system.rs` (reuse time only), `agent/goal.rs` (following only), `game/instance/scene.rs`, `game/renaming.rs`, `game/quest.rs` (a log line), `protocol/renaming.rs`. Existing `7517`/`B517`, `B070`, `B021` and `30D0`. No new packet and no migration.

## Changes

- **Normal attack with a wind-up.** The cleric rod, both staffs and the crossbow stopped after one blow. The client counts the reuse time from B070, before the wind-up. The server counted from the release, so the next blow came too early by the length of the wind-up. The server now counts from the same moment, for all attacks with a wind-up. The other weapons have none and did not change.
- **Names outside ASCII.** With the change permit the client sends `7517`, with one byte for each letter in its own code page. The packet type wanted UTF-8, so the whole request was dropped. PR 200 had solved this for `7533` (the first alias) only, and its test covered only that packet. All three kinds of names now get their usual refusal, and the permit stays.
- **ShinMoo and WalYoung.** They ran with the speed of the client data (55 and 20) and straight into walls. They now go around walls in a dungeon, and run at least 10 percent faster than their player (local choice). Mercenaries and captives share the way around walls.
- **Fragment of the ghost (352).** Not reproduced. With the client data and the full schedule the ghosts of 352 and 358 leave their fragment where they stood, it is visible to the player and the spawn message is sent. Quest 351 plays no part after 352 is accepted. The log warning about a loot plan speaks only of ordinary loot. The one picture of the test shows no item, but the character covers the middle of it, so the fragment may be hidden (a guess). A log line now names each quest item and its place. The player goes home only after the fragment is picked up.
- **Tai-Sui tablet.** Nothing to fix. All tablets share one reuse time of 20 minutes (group F0 in the item data). The tries came 16 to 18 minutes after the Hang-A tablet.

## Verification

- Full local check at `ac164e0e`, with main up to #204: 1857 default tests and 354 tests with archives or a database passed, 12 scenarios and the mall test passed.
- Not run: two winter boss tests (need a newer Media.pk2), one test that needs a prepared GM character, 7 portal test files (npm packages missing).
- The tests for the reuse time, the code page and the wall failed before their fixes.
- Official client: pending. Rust client: not tested.

## Next

Repeat with the official client, after a restart of the server with this branch:

1. Cleric rod, warlock staff, wizard staff and crossbow: one attack click on a strong monster, then wait. The blows go on until it is dead.
2. With an alias change permit, ask for an alias with a letter such as ö. A refusal appears and the permit stays.
3. Play 308 with ShinMoo and 310 with WalYoung, with a speed potion and around corners. Both keep up.
4. Quest 352: kill the ghost in berserk mode, turn the camera and look where it fell. Pick up the fragment, and 15 seconds later the way home starts. If nothing lies there, compare with "A monster leaves a quest item" in the server log.
5. Tai-Sui tablet: use it as the first tablet, or 20 minutes after the last one.

Other incoming texts, such as the names of pets, friend groups and stalls, are still read as UTF-8 and have the same fault.
