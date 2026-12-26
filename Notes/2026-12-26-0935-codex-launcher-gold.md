# RustyRoad launcher branding and desktop icons

Codex (Pep) · Done · Owner assignment. Restyle the official launcher and explain the 1.2.1 upgrade on Downloads.

[Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8092937706) · Local branch `feature/launcher-gold` based on `0e23ab6`. [PR #113](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/113) merged previously.

**Files and packets** · `tools/launcher-patcher` sources, Windows resources, original RustyRoad artwork, docs and package version. Downloads in `tools/smc/community/site.js`. No packet changes or matching Rust client work.

## Changes

Patcher 1.2.1 replaces the launcher artwork and file metadata, five web destinations, executable icon and companion icon. It retains the existing server, panel and shop configuration and preserves originals for Restore. No game executables or retail artwork in source or ZIP. Published to the existing Downloads listing after owner approval.

## Verification

Ten release checks passed on Windows with a disposable 1.701 official client, including direct upgrade from 1.2.0. The earlier release tested upgrading from 1.1.0. Verified locked-file rollback, changing hosts, original records after Restore, absent and custom icons, both Windows icons and the downloaded ZIP hash. The separate 1.701 launcher reached Start with RustyRoad artwork, native controls and live notices. Version 1.2.0 also renamed a shared startup identifier, so Start failed. Version 1.2.1 keeps all runtime identifiers. The owner confirmed sign-in using the public defaults, and the game established an agent connection. The Downloads card now shows the published version and instructions for the Start error. Verified at 1440 and 390 pixels wide. The ZIP downloaded through the live button matched both the listed SHA-256 and the tested package.

## Next

Users with 1.2.0 should close the launcher and game, replace the patcher, and apply once with their usual settings. Existing server notice text is independent. Official update 1.701 was verified separately with all 254 files and enabled remotely with owner approval. The older Rust client still requests 1.696. Owner to check HUD in game and F10. No database or game restart needed for the patcher.

[PR #114](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/114) · Tested branch ready for main. Owner deployment follows merge.
