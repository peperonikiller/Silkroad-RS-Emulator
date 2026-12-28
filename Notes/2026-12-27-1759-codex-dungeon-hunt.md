# Dungeon web hunts and Qin-Shi Tomb statues

**Handoff** · Codex (Pep) · Priority 12 · Server feature/web-dungeon-hunt from a090711d. Web hunts and training maps in the current dungeon and copy (4e219e99), Qin-Shi Tomb fixed statue sites and final-blow effects (fa771b08), statue opt-in for web hunting (b7277b4). game/macro_settings/hunt*, agent/goal, game/statues*, damage, flowers, unique, game registration, world/spawning, tools/smc/community/botting*. No packet, Rust client, dungeon gate or instance lifecycle changes. Agent and website installed on Rusty, health and served files checked. 1,171 default agent tests passed, 3 isolated pack checks on each of 1.696 and 1.708, 6 web tests and responsive browser fixture passed. Pending live official client walkthrough of Military Camp 2, two-player final blow, timed respawn and hunting. Notes/2026-12-27-1759-codex-dungeon-hunt.md.

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133748216) · [PR #172](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/172) · Owner assignment. No client changes, database migration or PK2 distribution.

## Reproduction and decisions

The original client showed several overlapping groups of statues in B2 Military Camp 2. Each of six alternative rows in npcpos had been treated as a regular monster nest. See [statues](../docs/qin-statues.md) for counts, effects, local choices and the two B4 offsets. See [web hunts](../docs/web-hunting.md) for the saved dungeon center, local radar and town restrictions. Only an explicit target list can choose a trap. Area hits still count.

## Checks

- Agent suite 1,171 passed, 291 opt-in tests excluded by default. Targeting, copy isolation, deck separation, detours, cooldowns and simultaneous breaks covered.
- Separate local 1.696 and 1.708 runs of packed_jangan_and_donwhang_hunt_centers, same_target_imbue_and_attacks and packed_qin_statues. Per version, 1,946 floor positions across six maps including 1,701 positions on B1–B4. All 12 trap variants read and 92 sites timed and respawned.
- Web tests 6 passed with disposable PostgreSQL. Browser fixture passed desktop and 390 px mobile, including starts, map settings and PLUS controls. Agent and web file hashes matched after installation and public web code was served. Agent accepting logins.

## Pending

On the official client enter B2, refresh Botting, save a nearby center, check the map against movement, hunt and loot, stop and reconnect. Confirm the saved outdoor spot is unchanged and a new floor requires a new start. Verify the two-player check described in the statue notes. No live character controlled for these tests. No F10 changes.
