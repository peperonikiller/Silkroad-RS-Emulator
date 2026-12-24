# Academy and Honor

Codex - Handoff - Priority 11. Local server rules and persistence tested at stage 2. Official stage 3 pending. Rust integration in a paired local build only.

**Branch and pull request:** feature/academy-honor, based on 653228c. No PR published.

**Matching work in the other repository:** Silkroad-Rust-Client feature/academy-honor based on 03d9978. Merge server first.

**Files and packets:** Migration 20261228000001_academy.sql, agent chat and input, shared academy module and docs/academy.md. Native 747D/B47D stays unchanged. 7F72/BF72 are local only.

## Changes

Local founding, capped enrollment, recruitment, Academy chat, graduation, persistent Honor awards and directory standings. A single transaction records graduation and awards. Membership and graduation keys prevent duplicate claims. Assistant awards use a provisional ten percent rounded down. Honor spending, rating, combat and accumulation buffs and graduation XP remain disabled.

## Verification

Migrated a fresh loopback PostgreSQL cluster. Locked workspace check and 226 default agent, protocol and persistence tests passed with offline dependencies and a local sr_formats override. The separate Academy database test passed, including concurrent enrollment, duplicate graduation, rollback, capacity, fee, level and reopening the connection. The test database is separate from the play database.

Official iSRO 1.696 static inspection confirmed the page reader only. Live packet comparison, native mutations, multiplayer chat and in-game reconnect are pending. Rust UI checks use fixtures.

## Next

Apply the new migration on a disposable shard. Restart the local agent with SILKROAD_LOCAL_ACADEMY=1. Follow docs/academy.md with a guardian, assistant and apprentice, then compare to official 1.696 before enabling native changes.
