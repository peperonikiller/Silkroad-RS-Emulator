# Scorn closed the official client of its victim

Claude · Handoff · Assigned by the owner. Every Scorn (7921) closed the 1.696 client of the player it hit, about a second after the cast.

**Branch and pull request:** `fix/scorn-client-exit`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/205 (draft)

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8163808847

**Matching work in the other repository:** none. The Rust client reads `B0BD` through the shared crate, so it needs a build with this server revision for the skills below.

**Files and packets:** `B0BD` in `crates/silkroad-protocol/src/world.rs`; `sync/system.rs`, `comp/status.rs`, `game/action.rs`, `game/join.rs`, `game/stealth.rs`, `game/training.rs`, their tests, `docs/skill-parity.md`, `docs/systems/stealth.md`. No migration.

## Cause

The client reads the unique ID of the rogue in `B0BD` for skills with `hitm` (00DCDA90). The server sent 17 bytes without it. The client took part of the time left for the ID, found nobody and used the empty result (00DCDCA9). Only the victim's client looks the rogue up, so the caster and a third player went on. This is read from the client's code and fits both observed closings. No crash dump was examined.

## Changes

- `B0BD` names the rogue for the eight ranks of Scorn (21 bytes).
- `B0BD` carries the time added by passives for 226 skills with RPBU, STDU or DTDR: hiding, poison blades, damage over time of the warlock. Without it the client misread their time. That closed nothing.
- The victim gets the message only once the rogue is in sight. Scorn is left out of the list after loading.
- Not changed: the taunts 7130 and 7149, Temptation, Charge and the down attacks. Their skill data has none of these fields.

## Verification

- Full local check at `25d39f74`, main merged: 1855 and 355 tests passed, all 12 play scenarios and the mall test passed. Not run: two winter boss tests (need a newer Media.pk2), one GM test (needs a prepared character), 7 portal test files (npm packages missing).
- The tests for the bytes of `B0BD` and for a victim who does not see the rogue failed before the fix. Others cover Scorn out of hiding, the list after loading, and both ID lists against the packed skill data. The area ranks are covered only by their bytes and the ID list.
- Official client: not tried after the fix. Rust client: not tried.

## Next

1. Two players who may fight, a rogue with dagger or crossbow and a victim who has selected somebody else. Cast 7921 within 15 m. The victim's client stays open, drops the target, turns to the rogue, prints a line and shows the icon for 3 s. A third player watches.
2. Repeat out of hiding, and with the area rank 7926.
3. Hiding and a poison blade with their time passives: the icon ends together with the effect.

Three other closings of the same day remain without a proven cause: one while entering the world, one after closing a fortress aide's menu, one after a normal Restart. The log of the second shows two spawn messages for NPCs that were not sent earlier in that session. Whether they are related is open.
