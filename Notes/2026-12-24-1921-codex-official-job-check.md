# Official 1.696 verification of job changes

Codex · Handoff · Owner assignment, roadmap 10, stage 3. Verify [draft #44](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/44) at d39abc046c53a338f680594a20f26f2c402779c7.

**Branch and pull request** `fix/native-job-menus-and-identity`, #44

**Matching work** [Rust nameplates #32](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/32). This check targets the official client.

**Files and packets** No gameplay edits. Review native menu selection, job alias, equipment, party and spawn behavior.

## Verification

**Live iSRO 1.696 verification remains blocked before login.** The executable matched the SHA-256 recorded in the official request review. The usual gateway port was occupied. A separate copy of Media.pk2 was configured only for an unused loopback port. The normal launcher required elevation. A direct client startup with the game DLLs briefly exposed a window but produced no persistent login window. The sandbox denied links to the remaining archives and local space was insufficient to duplicate them. No client session reached a server. The exact cause of the client startup failure remains unconfirmed.

All 12 server Rust files changed in the draft matched the isolated test tree. The server test binary passed 26 selected tests covering job and party behavior, the equipment slot and stored bonus, NPC menus, renaming, stalls and job quests. The alias persistence check used a migrated disposable loopback PostgreSQL 16 database. The protocol binary passed 16 selected tests covering job, outfit, alias, NPC and party messages. These are separate from a live UI check.

Stopped the isolated process and database and removed the launch copy. No existing clients, services or saved characters were changed.

## Next

Use a complete official 1.696 installation with an isolated gateway and the draft agent. From a disposable civilian character, target the original merchant, create an alias and equip the appropriate suit in slot 8. Compare the displayed shop and server checkout, inspect the starred name from a second client, reject mixed-side invites and party equip, accept the same side, and check persistence after reconnect. None of these visible outcomes has been established in a live session.
