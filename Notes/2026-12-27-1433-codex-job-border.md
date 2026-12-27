# Thief transport town boundary

Codex (Marsh) | Handoff | Priority 10, stages 1-3
[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8129849181)

Codex (Marsh) · Server only · Priority 10 · fix/thief-town-boundary · agent/system.rs and companions/world.rs · Keep loaded Thieves and their transports out of town safe zones

Check ordinary town entry for walking, mounted movement and follower destinations. Stop an old follow order when cargo is collected. The existing Thief Village exception keeps the stolen-goods dealer accessible. Hunters and empty transports keep normal movement.

At the south edge of Jangan, approach from outside as a loaded Thief, first walking and then mounted. Check the animal and rider from both clients. Repeat as a Hunter and after unloading.

At the south gate of Jangan a mounted Thief with 40 White Silk repeatedly clicked into town. Server positions stayed in Grassland region 24744 at local Z below 1920. The rider displayed Jangan at Y 961–962. The follow-up sends the vehicle correction and returns a road destination with a source even on short rejected clicks. A destination at 1919.8 is sent as 1919 to prevent rounding into town. Retest this correction mounted and on foot, with a second observer.

The combined server based on #153 passed cargo check --locked --workspace and 1,348 default agent, protocol and persistence tests. Four additional tests passed using local 1.706 media and the shared PostgreSQL instance. Those cover transport skills, duplicate logout, recovery across reconnects and the Jangan shop including theft and destruction. Two actual clients ran via Rusty Multi-client on the local gateway before the last boundary correction. Exact 1.696 compatibility remains pending. Server only. No Rust client test or migration. Restart the agent to deploy.
