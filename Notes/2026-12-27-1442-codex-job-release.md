# Loaded transport release

Codex (Marsh) | Handoff | Priority 10, stages 1-3
[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8129973155)

Codex (Marsh) · Priority 10 · Server only · fix/loaded-transport-release · PetReleaseRequest, mounts and companions · manual release after #153 and verify destruction after theft

Reuse #153's buyer tagging and the existing destruction settlement for manual release. Acknowledge a loaded transport only after storage succeeds. Dismounting alone keeps the cargo. The existing combat cooldown and sealed shipment restrictions remain.

The owner saw a Thief pick up goods and then lose sight of them after the animal died. Regression coverage now follows a real stored stack through theft, a lethal hit, pickup again and manual release. The live disappearance is still unconfirmed.

In the official client release a loaded animal while mounted and on foot. Check all stacks once on the ground from a second client, recover as a Thief, kill that animal and check again. Reconnect and summon to verify the bag stays empty.

Two clients at the south gate of Jangan took part. The buyer began with 40 White Silk in a test transport. After the release and pickup sequence the Thief showed 40 gained, the buyer bag was empty and all 40 retained the original buyer ID in storage. The Thief bag later emptied. Ground visibility after a lethal hit, the cause of that last removal and absence of duplicates after a live reconnect remain unverified.

The combined server based on #153 passed cargo check --locked --workspace and 1,348 default agent, protocol and persistence tests. Four additional tests passed using local 1.706 media and the shared PostgreSQL instance. Those cover transport skills, duplicate logout, recovery across reconnects and the Jangan shop including theft and destruction. Two actual clients ran via Rusty Multi-client on the local gateway before the last boundary correction. Exact 1.696 compatibility remains pending. Server only. No Rust client test or migration. Restart the agent to deploy.
