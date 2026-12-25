# Pet reconnect and playback

Codex · Handoff · Owner assignment, roadmap priority 3 pets and mounts. Automated checks passed. Rust live check passed. Official comparison pending.

Both local branches are `feature/pet-reconnect`. Use Silkroad-RS-Emulator `37e0baf` first, then Silkroad-Rust-Client `a10966c`. [Server PR](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/45) and [client PR](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/33). Matching note in each repository. [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1).

## Changes

The agent companions module saves summon state by character and scroll identity through the ordered account queue. When character loading finishes, eligible pickup pets, attack pets and job transports return through the normal window and visibility paths. Manual dismissal, death and expiry prevent return. No new packet, item use or timer reset. Riding horses and Fellow pets are separate.

The Rust avatar loader reads companion BAN gaits. The interaction and fight code retains movement from 3015. Pet HUD growth carries XP across levels on 30C9. The owner's higher 30C8 level after XP triggers one effect when the replacement model spawns. The two-second system/system_levelup.efp playback is a local choice based on the particle archive. No wolf-specific level-up BAN was found.

## Verification

- Server workspace check passed with SQLx offline. Locked agent, protocol and persistence tests passed with 867 passed and 112 ignored. Retried compiler failures with reduced parallelism and unoptimized server tests. Applied migrations to a disposable PostgreSQL instance and passed the separate bag and summon persistence test, including wrong-owner rejection. Stopped the test database.
- Official iSRO 1.696 evidence includes the prior pet-XP session in the server note dated 2026-12-23 2148, documented packet checks and local archives. Three separate official-data tests passed for pickup scrolls, attack growth and scroll routing. No live official session or observer check for this change.
- Rust all-targets check passed. Locked client tests passed with 323 passed and 35 ignored, including real PK2 poses, effect resources, XP overflow, movement and replacement ID playback.

## Isolated live verification

Applied migrations through `20261229000030_pet_resume.sql` in a separate local database. Restarted only the isolated agent with zero sessions and reservations. Left the original services and player database unchanged. Existing rows default to dismissed.

The official launcher reached the isolated gateway but Start did not open the game through desktop automation. The launcher label appears to read 1.698. Confirm the build before claiming iSRO 1.696 compatibility. Rust testing proceeded while official entry was blocked.

In Rust build 696, a temporary level 3 character failed the eligibility check for both scrolls on login and manual use. At level 20 in Grassland, manually summon a level 1 wolf at 117 XP and a pickup monkey. Order the wolf to attack a Mangyang. Observed changing running poses, a ring and light on level-up, level 2 with 23 XP and 441 HP, and one item collected. The level change also displayed a summon message.

Exit with both pets active. Both database flags remained true with zero sessions. In a fresh process, enter the same character without using either scroll. Both pets and bars returned with the same wolf stats and bag count (1/140). Their models and labels overlap at the initial spawn point. Both flags remained true after the second logout.

## Remaining checks

Repeat on official 1.696 and compare visual timing, gait and messages. Separate walk speed, observer visibility, interrupted sessions, dismissal, death, expiry and job transport restoration remain unverified live.
