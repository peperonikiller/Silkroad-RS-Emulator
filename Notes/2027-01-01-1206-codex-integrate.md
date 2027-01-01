# Portal and graphics integration

Codex (Pep) · Handoff · [Shared claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8287503506)

Owner-assigned stage 4 integration. Server feat/admin-downloads-0101 and client graphics/world-light-0101. Resolve player lighting overlap, check portal, database and graphics, merge and update local installations. No wire changes.
Owner added Bevy HDR, Bloom, contact shadows, ambient occlusion and tone mapping. Reviewing src/options.rs and docs/graphics.md, and the portal's standalone launcher setup in extras.mjs.

The portal build passed 33 checks using a restricted website role against a schema-only copy of the local server database, plus 18 Discord and world-alert checks in that disposable database with fixture setup rights. Reproduced and fixed the launcher-only helper failing to load without a downloads directory. Desktop and narrow browser checks covered pinning, hiding, listing text, original credits and the source URL. The running server and bot were checked against the local installation. No new migration or wire change. F10 and manual gameplay checks are outside this change.

## Handoff

[Server PR #335](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/335) and [client PR #251](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/251) use the same server contract. Portal checks passed against the disposable schema. The NVIDIA suite passed 798 with 75 ignored and the standard all-target check passed. Verified the floating-point world in day and night renders, including native raster without bloom. Check the updated server agent while idle and verify portal availability and the installed client hash after merge. The owner retains the F10 walkthrough.
