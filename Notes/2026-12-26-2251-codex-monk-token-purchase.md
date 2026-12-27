# Monk's Token purchases

Codex (Marsh) · In progress · Priority 7, stage 3. Accept token exchanges sent by the live client.

[Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8112250408) · `fix/monk-token-purchase`

Server only. Inventory request 7034/2B, agent inventory routing and merchant tests. No Rust client edits.

In the local RustyRoad 1.701 client, select Ryoe-A in Jangan with ten Monk's Tokens. Click a Copper Sword or Token Return Scroll, click a free bag slot and confirm. The server ignored both nine-byte requests as unknown operation 43. Inventory and gold stayed unchanged. Retest pending.
