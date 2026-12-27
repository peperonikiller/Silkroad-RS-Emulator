# Job outfit logout

Codex (Marsh) | Handoff | Priority 10, stages 1-3
[Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8129848882)

Codex (Marsh) · Server only · Priority 10 · fix/job-outfit-logout · game/logout.rs · 60-second countdown for any job outfit

Hunter and Thief outfits trigger the minute countdown whether or not a transport is present. Without an outfit the configured timer still applies. Combat refusal and cancellation rules stay unchanged.

In the official client, equip a job suit from the bag, start logout without a transport, check for 60 seconds and cancel. Repeat with loaded cargo and after removing the outfit.

On the local server the Thief wore a job outfit without a transport. Restart displayed 60 seconds and movement cancelled it. The character then called a transport successfully. Countdown completion with cargo and the unsuited control still need a live retest.

The combined server based on #153 passed cargo check --locked --workspace and 1,348 default agent, protocol and persistence tests. Four additional tests passed using local 1.706 media and the shared PostgreSQL instance. Those cover transport skills, duplicate logout, recovery across reconnects and the Jangan shop including theft and destruction. Two actual clients ran via Rusty Multi-client on the local gateway before the last boundary correction. Exact 1.696 compatibility remains pending. Server only. No Rust client test or migration. Restart the agent to deploy.
