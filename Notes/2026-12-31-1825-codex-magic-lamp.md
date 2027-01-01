# Magic Lamp

**Handoff** · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8269030054) · Codex (Pep) · feat/magic-lamp · Owner assignment, roadmap phase 2 economy, verification through stage 4 with live UI checks pending.

The native 1.696-compatible RustyRoad Media shortcut and the Rust button use /genie. Open the lamp below the minimap, check the website account, choose a room, buy a Lamp Cleaner and call the Genie. Reopen the Item Chest to take the reward and trade coupons at Gori. Legacy query and fragment parameters are discarded. The daily guide remains accessible. This leaves F10 alone.

Local rules are 10 Premium Silk per Cleaner, one per wish, 1% selected rare degree 12 coupon, 9% enhancer coupon and 45% each HP and MP. No official odds were established. Delivery uses the existing Web Gacha source on the single configured shard.

Tested server base 0c449fd4 and client base 545a5f7. Isolated PostgreSQL and HTTP tests plus Edge covered sign-in, all four rooms, Premium-only deductions, reload and sign-out. Duplicate and concurrent orders, full chests, interrupted delivery and 4,000 isolated draws checked. Community suite 44 passed, 2 skipped. Dashboard 2 passed. Rust all-target check and client suite 534 passed, 56 ignored. Related client PRs 155, 156 and 158 merged upstream during review.

Apply tools/smc/community/lamp.sql after silk.sql, then reload the website. No new game packets or game restart. Native and Rust in-game clicks, relog and NPC exchange still need a live walkthrough.

The agent test saved all seven actual Media rewards to the bag and rejected a second claim. Client PR [#160](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/160) at 0aedd67 and the lamp passed eight focused tests together with Lua enabled.

[Server #316](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/316) · [Client #162](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/162)
