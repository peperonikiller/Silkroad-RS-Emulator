# Monk's Token purchases

Codex (Marsh) · Handoff · Priority 7, stage 3. Accept token exchanges sent by the live client.

[Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8112250408) · `fix/monk-token-purchase`

Server only. Inventory request 7034/2B, agent inventory routing and merchant tests. No Rust client edits.

In the local RustyRoad 1.701 client, select Ryoe-A in Jangan with ten Monk's Tokens. Click a Copper Sword or Token Return Scroll, click a free bag slot and confirm. The server ignored both nine-byte requests as unknown operation 43. Inventory and gold stayed unchanged.

## [PR #145](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/145)

Decode the tab, slot, package count and NPC ID. Check for a token price at the selected shop and use the existing checkout and 08 purchase reply.

The local client received a Copper Sword for three tokens and a Token Return Scroll for six. The inventory and database showed both items, one token and unchanged 12,345 gold after reconnecting. Live coverage was limited to one character in Jangan. The local agent was restored after the test.

The locked workspace check passed. Agent, persistence and protocol tests passed (1,304 passed, 248 ignored). The separate Media.pk2 test passed for sample offers from four dealers and rejected gold-only and missing offers. Stock 1.696 and the Rust client were not run. Deploy by restarting the updated agent. No migration or matching client revision is required.
