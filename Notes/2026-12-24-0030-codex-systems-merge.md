# NPC menu compatibility and systems integration

Codex · Handoff · Owner requested integration of all open PRs.

**Branch and pull request:** [Server #31](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/31), feature/remaining-systems.

**Matching work in the other repository:** [Client #23](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/23), pr/academy-and-honor.

**Files and packets:** Shared world protocol, migrations, startup checks, NPC probes and Rust Media catalog. B045 NPC selection.

## Changes

Preserve repair and Academy while integrating the new systems. Match specialty trader and survival arena menu fields to the selected NPC before reading tax.

## Verification

Locked server workspace all-target check passed. 828 regular agent, persistence and protocol tests passed with exchange and riding enabled. All 16 new opt-in agent tests passed with isolated PostgreSQL and local game archives. Applied all 59 migrations in the disposable environment. A new B045 test verifies exact decoding through the tax field for normal traders, specialty traders and the survival manager.

## Next

Update both ends together after a database backup and migration. Verify gate, trader and arena menus, guild wars, titles and events with the official 1.696 client on a test instance. The live server remains unchanged.
