# Discord Supporters and Silk

Codex (Pep) · Handoff · Owner assignment · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8277539945)

Branch `feat/discord-supporters`. Server portal and Discord sync in `tools/smc/community`, admin navigation in `tools/smc/ui/local.html`, `migrations/20270101000500_silk_rewards.sql` and Silk documentation. No packet or client source changes.

## Changes

The portal lists Discord subscription members, link and reward status. Admins can select the managed tier and Premium Silk amount. Fresh role scans pay linked accounts once per UTC calendar month and protect both identities against duplicates. Hourly Silk can be Normal or Premium. See the community README for installation order and payout semantics.

## Verification

- All 50 portal tests passed against isolated fixtures. Twelve concurrent attempts yielded one monthly credit. Checked the admin page rendering and access restrictions.
- Installed the migration and portal updates on the host after a backup. Reloaded the web service only. Checked health, live Discord role tags and membership lookup. The selected listing belongs to the new managed tier. Removed the manual role at owner request. Verified a single matching subscription role. Discord lists Supporter on the private supporter-general chat and also Developer and Lead Developer on talk-with-the-devs. No subscribers or live credits at verification.
- No official client changes or live purchases. Separately built the local NVIDIA release from client ad57532 and server 171527d6 with DLSS, Reflex and MCP. Six offline 1024 × 768 skill previews passed. Verified the installed launcher target and rollback copy by hash. No online test.

## Next

Discord Supporter is saved as a draft with free trials off. The owner should review Discord eligibility before publication. Check the first real subscriber in Admin → Supporters after launch. Confirm the linked account receives one journal entry and the next scan leaves the balance unchanged. No game restart required.
