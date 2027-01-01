# Authenticated effective role

Finch · Handoff · Owner-assigned stage 2 and 4 · [Board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8268889547)

Review branch feat/finch-effective-role. Agent input, registry, GM protocol and user permissions. Only the requesting Rust client receives its own session role. Preserve the official character snapshot and existing per-command enforcement.

The client on 4d04d26 plus the local batch used the protocol from server b1e688b4 (312994b1 base). Seven server and protocol tests and five client tests passed. To avoid deploying unrelated migrations, the shared local agent runs the role-only backport 8ffe3f29 on 15d21404. Gateway unchanged. No schema or grant changes. Rebuild both components together when publishing.

MCP reproduction on the shared local server after both characters reconnected. F11 stayed locked on the ordinary player. On the character-only GM with a player account, F11 opened, closed and reopened the menu. World / Ping server returned Pong. World status reported two players, matching agent status. The activity log also showed command 43 denied. No official client live test for this Rust-only exchange. Official 1.696 GM packet regression passed. The existing silk_online permission warning remains unrelated and unchanged.

Merge [server #317](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/317) before [client #180](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/180). The integrated client build used server revision c75eb3c0. The all-targets check and 146 focused tests passed.
