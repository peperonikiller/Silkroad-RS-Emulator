# Discord account and bot integration

Codex (Pep) · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8265051808) · feat/discord-portal

[Server PR #314](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/314) combines this with the deployed winter and slot changes. Website 9c3724e2 and ed71327b deployed. Public terms and privacy GET and HEAD verified. Optional role sync uses the Server Members Intent and Manage Roles. Confirmed live membership sync and protected channel overrides. Verify Player and [GM] with real link and staff changes. Workspace check passed, 1,905 Rust tests passed with 393 ignored and 73 web and panel tests passed with 12 skipped. No further restart required on Rusty.

Follow-up 88335d7f deployed with a website-only reload. Public GET and HEAD passed for /community/discord-privacy with links from the footer and account controls. Reproduced null Origin in isolated Firefox and verified the updated callback sends its own origin after clearing the query. Public HTTPS rejected null and unrelated origins, rejected expired state separately and returned the expected Discord authorization URL. Community rerun passed 27 tests with 12 skipped. Live Firefox authorization remains for the owner.

Owner priority. Website account linking and optional sign-in, private /stats, live status and restart notices, public Global scroll relay. Agent 934f0080 and test a374d355, site 496d703a. No game protocol or Rust client changes. Installed the integrated agent on the local winter and slots build 09005592, after checking migration 20270101000400 and the portal discord.sql against a disposable schema. Database archive and prior deployment preserved privately. The game and website restarted successfully. No players at restart. Confirmed Discord commands, status post and relay lease. Production settings and tokens stay outside Git.

The integrated agent passed 1,630 tests with 393 ignored. The community suite passed 31 with 3 skipped plus 4 Discord tests against the restricted role and disposable database. Confirmed the public OAuth redirect, invalid callback rejection, fresh login health and correct join channel. Test database removed.

Live verification remains for a consenting user's authorization and /stats, desktop yellow display after a real Global scroll, and the next occupied restart countdown. Follow tools/smc/community/README.md. Counters start with migration and do not infer earlier activity from capped achievements.
