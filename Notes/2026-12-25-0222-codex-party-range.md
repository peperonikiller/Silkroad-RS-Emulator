# Party invitations, proximity and party monsters

Codex · Done · Priority 8 party proximity and spawns for official iSRO 1.696

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8060877955) · Server branch `fix/party-proximity` from `96878d2`. See [protocol findings and repeatable checks](../docs/systems/party-proximity.md).

- Updated party invites, roster coordinates, login world ID, per-viewer range, XP and skill XP, direct and pet loot rotation, spawn eligibility and rank HP. Packets include 7060/7062 and 3065/3864. Added recovery probe and regression coverage.
- The local test server runs the agent from this change after a warned restart. No migration. On the previous version both portraits were blank blue at 5 m. After login, select another player and press P then Invite without Set. Verified both distribution defaults. Reinvite with XP Auto Share and accept. Both portraits appeared around 26 m. Walking one player away hid both map dots around 83–90 m. Both returned around 72 m and portraits were clear by 52 m.
- 880 ordinary tests passed, 116 skipped by default. Separately ran the 1.696 Media.pk2 kill test for XP and skill XP at 75.0 and 75.1 m. Passed the two-player runtime fixture with a disposable database, including matching, invitations, party cleanup and persisted loot rotation.
- Verified two GM-summoned party Tigers outdoors on the official clients. Select the same fresh target before attacking, then alternate killers. Both clients showed full health, both selections reported 5,090 HP, and saved rewards confirmed sharing. The test GM logged out and its original position was restored.
- Separately sampled 40,000 natural spawn rolls. 1,026 of 10,000 eligible rolls at 75 m produced party monsters. None appeared at 75.1 m, in distribution or with item sharing alone. See the linked checks for reproduction. No natural nest was farmed live.
- Rust client deferred by owner. Review its HUD coordinate order against the updated roster when resuming that work.
