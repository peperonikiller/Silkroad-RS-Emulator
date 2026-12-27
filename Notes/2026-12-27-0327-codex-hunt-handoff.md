# Character Botting page and Premium Gold Time PLUS offline hunting

Codex (Pep) · In progress · Owner assigned server hunting and an Account page for each character.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8116914763) · `research/hunt-handoff` based on `263e1c37`. Server only. No companion wire change or client patch.

## Changes

See [Web hunting](../docs/web-hunting.md). Character-scoped website controls in `tools/smc/community`, `character_hunt` migration and schema check, `game/macro_settings/hunt.rs`, booster checks, input filtering and a transport close in skrillax-server. The web role can issue commands but cannot assert a ticket, heartbeat or current session. Ordinary logout never opts into detached play. Sessions keep the existing character and normal game action paths.

Global 1.696 macro guide and minimap resources refer to native handlers. No independent click action verified for adding a new minimap shortcut through UI data. The existing 0x7554 / 0xB554 skill and hunting switches own their loops and take precedence. Use saved skill lists with both switches off. SBot settings field names informed the feature groups. The protected program's internal implementation was not recovered. No account or bot settings imported.

## Verification

- Locked workspace check against a disposable migrated schema. All 26 regenerated SQLx records matched. A pre-existing unmatched legacy item mall query file remains untouched. No new compile-time queries.
- Agent, protocol and persistence suites passed 1,366 tests. 277 ignored in the standard run. Additional 1.696 PLUS ticket, combat pacing, pickup pacing and PostgreSQL macro persistence checks passed.
- Website tests passed 15, skipped one unrelated F10 commerce fixture. Isolated PostgreSQL exercised actual agent SQL with restricted web grants. Checked ownership, replay, expired and absent PLUS, online start, offline start, Stop, and forged status denial. Game simulation checked one retained entity, attack request, transport closure, expiry and disconnect. Desktop and mobile fixture checks covered all seven tabs and preset changes.
- Installed the migration, agent and portal on Rusty after isolated checks. Empty at restart. Verified server health, public assets, anonymous denial and in-world status sync. The regular scheduled restart also completed on this build. No Rust client changes or Rust client walkthrough.

- Official client walkthrough on Rusty confirmed live settings, bow attacks and pickups. The owner confirmed that Stop left the character idle. The PLUS run kept the character in the world with no established game socket, and continued to attack and collect. Web Stop retired the character, recorded logout, and released the world slot. Re-entry produced a fresh session with both modes off and empty counters.

## Next

Owner extension. Added an owner-scoped outdoor tile view, live markers, learned skill table, repeated attacks on a retained target, speed, imbue, Devil’s Spirit, Berserk and shared pickup radius. Added web stall orders with per-slot tokens and revalidation, optional offline seller without PLUS, and closing through normal stall settlement. No new packets or schema changes.

Isolated checks passed 1,140 enabled agent tests, the separate 1.696 repeated-target and tile tests, plus 16 portal tests with one unrelated fixture skipped. Browser fixtures covered eight tabs, offline controls, preset recovery and mobile sizing. Awaiting a live walkthrough. Next up is the town supply loop.

Per-item persistence and automatic medicine use still need a controlled inventory comparison. PLUS expiry was exercised with simulated time. Town routes and supplies, party control, automated quests and other separate SBot systems remain outside the current controller.
