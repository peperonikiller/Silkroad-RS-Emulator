# Paired rings and shield removal

Codex · Handoff · Roadmap priority 1, verification stages 1–4. Check paired ring upgrades and shield removal on a European sword user.

**Branch and pull request** `test/paired-rings-offhand`

**Matching work in the other repository** None required.

**Files and packets** `silkroad-agent/src/game/equipment.rs`, existing inventory moves only. No packet changes.

## Changes

Exercise both the official client's bag replacement sequence and the Rust client's direct swap. Check independent absorption, shield defense and block, and rejection without mutation when a move repeats from an emptied slot.

## Automated verification

All six equipment tests passed in the isolated server checkout with local dependencies, a migrated database and SILKROAD_MEDIA_PK2 set to the 1.696 archive. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::equipment:: --include-ignored --test-threads=1`. The full workspace suite was not rerun.

## Live verification

On the isolated local Academy server, start with a level 73 European sword user, two Sagittarius Copper Rings (+1 and +2) and a Copper Shield in the bag. Expect each upgrade to stay with its ring and defense to return to baseline after shield removal.

- Official iSRO 1.696 equipped both rings. Direct clicks between worn slots did not exchange them. Moving the left ring to the bag, replacing the right ring and equipping the displaced ring on the left worked. After reconnect the tooltips and database agreed on +2 left (0.7 absorption), +1 right (0.4) and the shield in the bag.
- The Rust Academy test build with manual roster selection loaded that state and swapped the worn rings directly. The database after logout showed +1 left and +2 right. A second Rust login stopped at the roster.
- Both clients showed physical/magical defense of 19/31 without the shield and 21/34 equipped. Gold and both original weapons were unchanged. Removed the temporary gear after logout. Block was checked only by the regression test.
- Separate open issue to investigate: physical balance displayed 54% officially and 31% in Rust. This test does not change balance calculations.

No migration, server restart or matched client change required.
