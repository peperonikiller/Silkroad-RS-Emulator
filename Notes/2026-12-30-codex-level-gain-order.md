# Level notifications in award order

Codex (court) · Handoff · Server phase 6, stage 2 · `fix/level-gain-order` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8243251245)

Check 1.696 packet 3056 for multiple gains in the same tick through the cap.

Each 0x3056 gain keeps the level reached before later awards or a death. The server records the actual point balance after first-time level awards. A single multi-level award still produces one gain. No changes to rates, caps or persisted rewards.

On 77f8151e plus this change, 1,582 default agent tests passed, including separate and combined level gains. Six offline 1.696 death and XP tests and the temporary-table PostgreSQL progress and gold rollback test passed.

Official 1.696 check pending. From level 138 on a test character, arrange two distinct awards in one tick. Expect 139 then 140, with each free point balance. Confirm a single award crossing both levels reports 140 once. Check SP-only gains at cap and verify totals on reconnect.

No migration. Deploy the agent for a live check. No Rust client changes.
