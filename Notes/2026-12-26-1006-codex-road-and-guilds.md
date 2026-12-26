# Guild hunting rewards, community languages and media kit

Codex (Pep) · Handoff · Owner assignment, roadmap priority 9 and website. Credit GP on hunting SP, publish press artwork, localize the community and expand the F10 connection form.

[Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8092937706) · feature/launcher-gold. Includes the tested launcher 1.2.1 work.

Files include tools/smc/community, AGENTS.md, agent guild and experience systems, tests and documentation. Inspect the native level-up effect separately. No matching Rust client changes. Verify on isolated data before deployment.
Owner added staff history and large change flags across tools/smc and the private website database.

## Tests and handoff

Handoff · Checked against main 0e23ab6. The game agent grants one GP per whole hunting SP after party splits, mastery and carry, without spending SP. The U-window donation still spends one personal SP per point. No wire changes or gameplay migration. Kill monsters on a guild member, cross a 400-skill-XP boundary, check GP and personal SP, then donate one SP and compare. Recheck the official guild HUD after the saved restart. No new live kill or Rust client run.

Workspace check and agent build passed. 1,164 regular game/protocol checks passed. The separate guild transaction test passed on a restored database. Thirty Node tests passed, including real restricted-role history, Silk, F10 and portal checks. Operator identity comes from server sessions. History includes older receipts with missing attribution clearly labeled. See community/README.md for the required history.sql upgrade before the panel reload.

Browser checks covered English, Turkish, German, Spanish and Arabic on home, login, downloads, F10 expanded and flagged activity at 390 and 1366 px. Game content, player posts and some staff or diagnostic text stay in their original language. The media ZIP passed extraction integrity and dimension checks. Place RustyRoad-Press-Kit-1.701.zip under the panel downloads directory. No game packs in Git. The native system_levelup.efp references light and wind layers. Pet use needs a separate visual check before a particle change. No pack rollout in this branch.

[PR #114](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/114) · Tested branch ready for main. Owner deployment follows merge.
