# Paired rings and shield removal

Codex · In progress · Roadmap priority 1, verification stages 1–4. Check paired ring upgrades and shield removal on a European sword user.

**Branch and pull request** `test/paired-rings-offhand`

**Matching work in the other repository** None required.

**Files and packets** `silkroad-agent/src/game/equipment.rs`, existing inventory moves only. No packet changes.

## Changes

Exercise both the official client's bag replacement sequence and the Rust client's direct swap. Check independent absorption, shield defense and block, and rejection without mutation when a move repeats from an emptied slot.
