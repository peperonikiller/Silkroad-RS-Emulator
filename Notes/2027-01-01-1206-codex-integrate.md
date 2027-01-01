# Portal and graphics integration

Codex (Pep) · In progress · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8287503506)

Owner-assigned stage 4 integration. Server feat/admin-downloads-0101 and client graphics/world-light-0101. Resolve player lighting overlap, check portal, database and graphics, merge and update local installations. No wire changes.
Owner added Bevy HDR, Bloom, contact shadows, ambient occlusion and tone mapping. Reviewing src/options.rs and docs/graphics.md, and the portal's standalone launcher setup in extras.mjs.

The portal build passed 33 checks using a restricted website role against a schema-only copy of the local server database, plus 18 Discord and world-alert checks in that disposable database with fixture setup rights. Reproduced and fixed the launcher-only helper failing to load without a downloads directory. Desktop and narrow browser checks covered pinning, hiding, listing text, original credits and the source URL. The running server and bot were checked against the local installation. No new migration or wire change. F10 and manual gameplay checks are outside this change.
