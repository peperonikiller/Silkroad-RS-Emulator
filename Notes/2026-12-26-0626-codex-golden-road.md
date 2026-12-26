# Community presentation and store integration

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8092937706) · Stages 1–3 · Owner priority

Codex (Pep) · Owner assignment · Server feature/golden-road. Website art, character previews, GM News, Markdown, downloads, gateway notices and panel (tools/smc, gateway). Then evaluate 1.696 Item Mall, Silk ledger and management, PK2 compatibility on a separate branch. Coordinate shared inventory paths with pet, avatar and event work. No Rust client edits planned.


**In progress** [PR #110](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/110) deployed. Continuing owner assignment on server feature/silk-mall after local F10 and launcher rollout. Check stock launcher exit fault and report UI, build opt-in owner configuration utility (archive connection settings and 400×300 panel), handle timed Premium services and rewards, and improve shop metadata, icons and session persistence. Server tools/smc, agent item use, buffs and reward paths. Coordinate with avatar recovery, Carnival and Fellow pets at shared inventory boundaries. No Rust client edits.

Previous checks. [PR #110](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/110) merged and deployed. Stage two is deployed for local testing from feature/silk-mall, separate from main. Agent 755D/B55D, gateway 6100/A100, Silk migration, tools/smc and system docs cover the account ledger, hourly rewards, checkout to Item Chest, launcher mount paths and a script-free game shop paired to the same signed-in web account. No Rust client or executable changes.

Verified 954 ordinary agent tests, three separate data checks, 18 gateway tests and 27 web tests. Native launcher updated both F10 settings on 1.699. The game redeemed a ticket but its embedded browser rejected modern JavaScript. The replacement shop passed pairing and checkout with JavaScript disabled against a disposable world. Server archive, download and loopback gateway offer verified for 1.700 including the localized Silk Charge destination. Remaining owner checks are the 1.700 launcher install, Silk Charge button, F10 rendering, pairing and Item Chest collection. Keep the native rollout on loopback until client compatibility is confirmed. No game files in the repository.
