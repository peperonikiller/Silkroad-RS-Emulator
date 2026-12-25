# Pet reconnect and playback

Codex · Handoff · Owner assignment, roadmap priority 3 pets and mounts. Automated checks passed. Live comparison pending.

Both local branches are `feature/pet-reconnect`. Use Silkroad-RS-Emulator `37e0baf` first, then Silkroad-Rust-Client `a10966c`. No PRs opened. Matching note in each repository. [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1).

## Changes

The agent companions module saves summon state by character and scroll identity through the ordered account queue. When character loading finishes, eligible pickup pets, attack pets and job transports return through the normal window and visibility paths. Manual dismissal, death and expiry prevent return. No new packet, item use or timer reset. Riding horses and Fellow pets are separate.

The Rust avatar loader reads companion BAN gaits. The interaction and fight code retains movement from 3015. Pet HUD growth carries XP across levels on 30C9. The owner's higher 30C8 level after XP triggers one effect when the replacement model spawns. The two-second system/system_levelup.efp playback is a local choice based on the particle archive. No wolf-specific level-up BAN was found.

## Verification

- Server workspace check passed with SQLx offline. Locked agent, protocol and persistence tests passed with 867 passed and 112 ignored. Retried compiler failures with reduced parallelism and unoptimized server tests. Applied migrations to a disposable PostgreSQL instance and passed the separate bag and summon persistence test, including wrong-owner rejection. Stopped the test database.
- Official iSRO 1.696 evidence includes the prior pet-XP session in the server note dated 2026-12-23 2148, documented packet checks and local archives. Three separate official-data tests passed for pickup scrolls, attack growth and scroll routing. No live official session or observer check for this change.
- Rust all-targets check passed. Locked client tests passed with 323 passed and 35 ignored, including real PK2 poses, effect resources, XP overflow, movement and replacement ID playback. No live Rust session.

## Next

Apply `20261229000030_pet_resume.sql` before restarting the updated agent with companions enabled. Existing rows start dismissed. The running agent and player database were left unchanged.

On an isolated server, start with a living wolf near level-up and a valid pickup pet with bag items. Summon both, log out and reconnect without touching either scroll. Expect one of each, unchanged bag, HP, XP and original expiry. Compare the owner's bars, stored flags and an observer's view. Repeat after dismissing one and after disconnecting unexpectedly. Verify expired and dead pets stay dismissed. Walk and run, then earn a wolf level and compare the effect and XP remainder. Run official first and repeat with Rust. Record actual visible results and any differences.
