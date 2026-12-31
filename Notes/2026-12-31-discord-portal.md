# Discord account and bot integration

Codex (Pep) · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8265051808) · feat/discord-portal

Owner priority. Website account linking and optional sign-in, private /stats, live status and restart notices, public Global scroll relay. Agent 934f0080 and test a374d355, site 496d703a. No game protocol or Rust client changes. Installed the integrated agent on the local winter and slots build 09005592, after checking migration 20270101000400 and the portal discord.sql against a disposable schema. Database archive and prior deployment preserved privately. The game and website restarted successfully. No players at restart. Confirmed Discord commands, status post and relay lease. Production settings and tokens stay outside Git.

The integrated agent passed 1,630 tests with 393 ignored. The community suite passed 31 with 3 skipped plus 4 Discord tests against the restricted role and disposable database. Confirmed the public OAuth redirect, invalid callback rejection, fresh login health and correct join channel. Test database removed. No PR.

Live verification remains for a consenting user's authorization and /stats, desktop yellow display after a real Global scroll, and the next occupied restart countdown. Follow tools/smc/community/README.md. Counters start with migration and do not infer earlier activity from capped achievements.
