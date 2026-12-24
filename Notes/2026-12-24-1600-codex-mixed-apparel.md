# Mixed apparel and broken defense

Codex · Handoff · Priority 1, verification stages 1–2. Check defense and clothing restrictions when a piece breaks in a mixed set.

**Branch and pull request:** `test/mixed-apparel-breakage`, [draft #41](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/41)

**Matching work in the other repository:** None required.

**Files and packets:** `silkroad-agent/src/game/equipment.rs`, `docs/equipment-moves.md`. Existing inventory moves only.

## Changes

Equip Armor chest 3637 and Protector legs 3641, then break the legs. Check that both defenses return to chest-only values and both directions of a swap with Garment 3643 fail without inventory, stat or queued write changes. Restore durability and check defense. Break and remove the legs, reject re-equipping them and allow the garment swap. Test and documentation only.

## Verification

In a disposable server checkout using the exact changed equipment file, local vendored dependencies, offline SQLx metadata and the 1.696 archive, workspace check passed with warnings. Agent, protocol and persistence suites passed 833 with 105 ignored. All seven equipment tests passed with ignored cases enabled. A separate run of merchant, checkout and passive checks passed 36 with disposable loopback PostgreSQL. These runs overlap. The local workspace predates current main and uses its local lockfile.

Official iSRO 1.696 and Rust client visual checks remain pending. The new test sets durability directly and does not establish live compatibility or persistence.

## Next

Set SILKROAD_MEDIA_PK2 and run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- game::equipment:: --include-ignored --test-threads=1`. Repeat the [mixed apparel sequence](../docs/equipment-moves.md#mixed-apparel-after-breakage) with disposable characters in both clients and compare after reconnect. No migration, restart or paired client change.
