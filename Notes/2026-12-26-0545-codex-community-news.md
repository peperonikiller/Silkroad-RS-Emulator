# Community news, guilds and launcher compatibility

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8092155169) · Stages 1–3

Codex (Pep) · Owner assignment · Server feature/community-portal · Review official launcher artwork, updates and weather. Expand tools/smc/community with news, profiles, staff forum and guild crest operations. Coordinate crest inventory with game guild logic. No changes to fortress, transformation or pet work.

**Handoff**

[PR #109](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/109) · Includes the existing website, account linking, operator tools, name rules and character-level GM work. Adds a staff board, News and comments, public bylines from the highest listed character, signed-in profiles, guild and union crests and offline scroll transactions. Reviews weather 3809 on load, launcher 6100/A100 and an opt-in HTTPS PK2 release path. The native banner address is embedded. Only the server panel is prepared.

Passed 1,162 regular game, persistence and protocol tests, 22 gateway and protocol checks, 23 website checks and the additional offline agent round trip with disposable PostgreSQL and local media. Verified portal routes in a test browser, read-only release extraction, compression round trip, HTTP downloads and backup restore. No client changes. Native update installation and in-game weather still need visual verification. Keep native update promotion disabled until a disposable installation passes.
