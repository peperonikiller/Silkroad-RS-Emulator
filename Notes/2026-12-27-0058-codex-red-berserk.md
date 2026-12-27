# Red Berserk movement and pet recall

Done · Codex (Pep) · Owner-assigned combat priority 5 and companion fixes.
[Board claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8114349366) · [Server #152](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/152) · [Client #60](https://github.com/peperonikiller/Silkroad-Rust-Client/pull/60)
Both branches use `fix/red-berserk-speed`. Server gameplay revision 6a7d1a6 on bca114d, client 4a8cdb9 on 1c410c8. Merge server first.

The official 1.696 client reads 30D0 at 00DCD950 as an entity ID followed by absolute walk and run rates. 30BF supplies body state. The third speed-like spawn field controls animation duration and stays at 100. The agent computes Red Berserk once after other speed modifiers, then publishes that rate for the player, peers and newly visible characters. The Rust client uses it directly. Physical and magical hit calculations already include the standard factor of two.

At a ground separation of 1,000 units (100 m), pickup pets, attack pets and unmounted Fellows reappear at the owner with a fresh world ID. Combat and XP ranges, mounts and trade tethers retain their existing rules.

Passed 1,397 server, protocol and game-base tests and 358 Rust client tests with local 1.696 data. Covered activation, expiry, death, a speed drug, late visibility, motion updates and pet distances of 99.9, 100 and 125 m for both owner and observer. The official client check was static plus packet tests. A live visual comparison is still useful.

Owner-approved 1.702 uses the Auto-play glyph in the existing 32 × 32 icon/etc/mecro_0.ddj. Only that texture and the version marker changed from 1.701. Checked all 255 compressed downloads over HTTPS and the installed archive. After 60/30/15 notices the world, agent and gateway were restarted. The gateway offered 702 to 696 and 701 and accepted 702. No game archives in Git.
