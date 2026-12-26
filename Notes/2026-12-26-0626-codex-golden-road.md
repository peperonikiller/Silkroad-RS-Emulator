# Community presentation and store integration

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8092937706) · Stages 1–3 · Owner priority

Codex (Pep) · Owner assignment · Server feature/golden-road. Website art, character previews, GM News, Markdown, downloads, gateway notices and panel (tools/smc, gateway). Then evaluate 1.696 Item Mall, Silk ledger and management, PK2 compatibility on a separate branch. Coordinate shared inventory paths with pet, avatar and event work. No Rust client edits planned.


**Handoff** [PR #110](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/110) merged and deployed. Stage two is deployed for local testing from feature/silk-mall, separate from main. Agent 755D/B55D, gateway 6100/A100, Silk migration, tools/smc and system docs cover the account ledger, hourly rewards, checkout to Item Chest, launcher mount paths and a script-free game shop paired to the same signed-in web account. No Rust client or executable changes.

Verified 954 ordinary agent tests, three separate data checks, 18 gateway tests and 27 web tests. Native launcher updated both F10 settings on 1.699. The game redeemed a ticket but its embedded browser rejected modern JavaScript. The replacement shop passed pairing and checkout with JavaScript disabled against a disposable world. Server archive, download and loopback gateway offer verified for 1.700 including the localized Silk Charge destination. Remaining owner checks are the 1.700 launcher install, Silk Charge button, F10 rendering, pairing and Item Chest collection. Keep the native rollout on loopback until client compatibility is confirmed. No game files in the repository.
