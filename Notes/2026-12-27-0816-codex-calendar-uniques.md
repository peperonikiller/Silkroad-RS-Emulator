# Attendance clock and Unique announcements

Codex · In progress · Owner assigned official attendance calendar and roadmap 12, Unique notices. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8122387673). Server branch fix/attendance-and-notices.

Trace B4DD and 3013 against the official client, check public spawning, highest damage credit and death reports in game/unique, protocol and related tests. Inspect Rust client handling.

Official 1.696 inspection and owner walkthrough

- Public monsters use 0x300C, subtype 0x0C05 for spawn and 0x0C06 for death. The dispatch at 00D9E8FA leads to reads at 00D9EEBE and 00D9F36A. The latter takes a model ID then a player string. The stock language entries include special messages for individual bosses. Owner chose native localization. No extra chat message or client edit.
- Both Unique rarity classes now use the same filter as the tracker. A public encounter reaches every fully entered player on this world. A private encounter stays in its map copy. The announcement and the website read the same result. Rank present player entities by accumulated HP removed (including damage ticks), then final hit, then lower world ID. Fallback to a known finisher for a death without attributable damage. Preserve job aliases and the disappearance message for an unclaimed death. No loot, experience or quest rule changes.
- Calendar header reads year and numeric month, then abbreviated month. The observed December screen included a completed check-in on the 27th. The timestamp and the masks match the official client. No date override, migration or reset. See docs/attendance.md.
- Reproduce with two fully loaded clients in distant regions. Observe one public boss spawn, deal most damage with one player and finish with the other. Check one localized notice per player, compare the website after refresh and confirm the result after reconnect. Repeat in a private instance with an outside observer. Live multiplayer confirmation pending. The Rust client has a calendar reader but no 0x300C display found. Defer Rust display wiring until the official multiplayer walkthrough.

Tests on a61a49c7 with the changes here passed 1,154 agent tests and two v657 wire tests. Three additional opt-in tests passed with 1.696 archives and temporary tables (boss placement, reward catalog and check-ins and claims).

Owner also requested in-game GM command history in the same deployment. Scope includes chat/system.rs, cmd, tools/smc/community history and site. Only record server-selected metadata and outcomes for authenticated staff, no player chat or raw command input.
