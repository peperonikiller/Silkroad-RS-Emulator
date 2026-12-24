# Repair prices for gear with rolled durability

Codex · Handoff · Roadmap 1, stages 1 to 4. Compare the official 1.696 and Rust repair dialogs, wallet and saved rolls after reconnect.

**Branch and pull request:** test/rolled-repair, local follow-up to #27
**Matching work in the other repository:** Rust UI verification only
**Files and packets:** This note and crates/silkroad-data/tests/rolled_repair.rs. Observe 703E, 3052 and B03E. Leave shared equipment, merchant and inventory modules to the active remaining-systems branch.

## Changes

Added an opt-in test against 1.696 item data for items 10775 and 10739. Both start above the zero-variance maximum, so a quote using the wrong maximum would be zero. Check the rolled limits, separate prices, total and full-condition quotes. No gameplay changes.

## Verification

Level 73, 102,375 gold. Slot 6 has a +3 sword at 63/70 (variance 95), slot 17 a +4 dagger at 77/83 (variance 528). Check the quoted and charged amounts for single repair then Repair All. Confirm full condition, upgrades and gold after reconnect.

In the isolated Academy build with the repair menu from #27, open Balbardo's second option. Cancel Repair All, repair the sword alone, then confirm Repair All for the remaining dagger. Reconnect and repeat Repair All.

- Official 1.696 first run. Reported quotes were 34 total, 19 and 15 separately. The visible wallet and saved state still showed the starting values after logout and restart. No completed transaction established on this run.
- Rust after the four local services restarted. Cancel left 102,375. The sword cost 19 and left 102,356. The dagger cost 15 and left 102,341. After a fresh login Repair All showed zero damaged items and zero gold. Database confirmed full condition on both items and unchanged upgrades and rolls.
- Automated on main e65805a plus the test. 24 silkroad-data tests passed, two ignored by default. The new test separately passed with SILKROAD_MEDIA_PK2 set and cargo test -p silkroad-data --test rolled_repair -- --ignored. Verification used a disposable copy with local sr_formats and vendored rustls 0.23.25 because locked 0.23.46 was unavailable offline. No dependency changes in the branch.

## Next

Repeat the official transaction and verify the saved amounts after reconnect. No migration or matched client change required.
