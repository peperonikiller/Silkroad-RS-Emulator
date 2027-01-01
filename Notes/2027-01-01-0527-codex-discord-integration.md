# Discord integration settings

Codex (Pep) · Handoff · Owner-assigned website priority · feat/discord-integration-admin

[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8279965074)

## Changes

Add Discord configuration and operator setup instructions to the Server menu. Covers tools/smc/ui and tools/smc/community. Add a one-way 1:1 Premium to Normal Silk exchange to the Item Mall, including portal SQL, journal migration and tests. No game packets or live Discord changes.

[PR #324](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/324) · Release separately after merge.

## Verification

Tested ac7cc1ed based on fbb81024. Open /admin#discord as a website administrator to check application and channel access, optional role sync, the Setup guide and Supporter rewards. /admin#supporters keeps the subscriber list. In the website Item Mall open Convert Premium Silk → Normal Silk, enter a whole amount and review the resulting balances. The embedded shop has a script-free Convert Silk review and confirmation.

- Node portal and SMC suites passed 93 tests with 15 environment-dependent skips. Separate PostgreSQL 16 run passed 11 Discord, shop and supporter tests against a disposable copy of the server schema with synthetic rows. Tested the new migration and silk.sql with the restricted website role. Additional route checks confirmed anonymous and non-admin denials, password confirmation, conversion and retry behavior. Concurrent requests preserved combined value and prevented double spends.
- Windows credential protection round-trip passed with fake credentials. Discord API replies were simulated. Headless Edge checked both dashboards at 1440, 960, 390 and 320 px, including review, cancel and confirmation. Windows setup script parsed successfully.
- No live changes for this work. Release needs migration 20270101054500_silk_conversion.sql, updated community/silk.sql and a portal restart. No game server restart or Rust client updates required for the website. Official iSRO 1.696 shop route tested with simulated requests only. Leave F10 walkthrough to owner. Live Discord posting, sign-in, role hierarchy and credit checks remain for the operator.
