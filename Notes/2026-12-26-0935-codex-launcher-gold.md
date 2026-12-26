# RustyRoad launcher branding and desktop icons

Codex (Pep) · Handoff · Owner assignment. Restyle the official launcher via the owner patcher and route its buttons to the configured website.

[Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8092937706) · Local branch `feature/launcher-gold` based on `0e23ab6`. No new PR. [PR #113](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/113) merged previously.

**Files and packets** · `tools/launcher-patcher` sources, Windows resources, original RustyRoad artwork, docs and package version. No packet changes or matching Rust client work.

## Changes

Patcher 1.2.0 replaces the launcher artwork and captions, five web destinations, executable icon and companion icon. It retains the existing server, panel and shop configuration and preserves originals for Restore. No game executables or retail artwork in source or ZIP. Published to the existing Downloads listing after owner approval.

## Verification

Nine release checks passed on Windows including a disposable official client and a direct upgrade from 1.1.0. Verified locked-file rollback, changing hosts, original records after Restore, absent and custom icons, both Windows icons and the downloaded ZIP hash. The separate 1.701 launcher reached Start with RustyRoad artwork, native controls and live notices. No game login or F10 walkthrough performed.

## Next

Use Apply once with the game closed. Existing server notice text is independent. Official update 1.701 was verified separately with all 254 files and enabled remotely with owner approval. The older Rust client still requests 1.696. Owner to check HUD in game and F10. No database or game restart needed for the patcher.
