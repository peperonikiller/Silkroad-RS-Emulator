# Swarm field hunt

Codex (Pep) · Handoff · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8263592123) · test/swarm-mangyang-run

Use only local Swarm fixtures to walk from Jangan and hunt Mangyangs. Test runner and peer only. Verify actual kills without changing the server, client or saved workload.

Built the local Swarm example at server 1c28aefe with the branch changes. Use scenario mangyang, 12 players, 300 seconds, 2 admissions per second and 1000 ms between steps with the usual parent input pipe. Reuses the disabled Population fixtures under the exclusive Swarm lock. No installed runner or saved settings changed.

The first two scouts stopped at the bridge. Staying on the center line until local Z 1150 let both reach region 24744. Two distinct attacked Mangyangs died and the scouts received two XP notices. Both sessions cleared. In the 12-player run, all 12 saw targets. At this sample the runner saw 4 distinct deaths after attacks and 20 reward notices. Multiple bots may share credit. Five-minute limit with normal Swarm wind-down. This is a local test, without admin or MCP integration. No client walkthrough or migration.

## Full roster

Owner requested 975 local Swarm fighters south of Jangan. Isolate the change to this test runner and verify actual sessions and combat.
All six example tests passed before launch. Eight admissions per second with one-second hunt steps. Only the full 975-bot hunt allows 976 total sessions to accommodate the existing session. Ordinary Population keeps 25 free. Walk down the center of the bridge and distribute destinations across region 24744.
Verified local full run at 1c28aefe with the branch changes. All 975 bots connected concurrently, with zero failures. All 975 saw Mangyangs in region 24744 in the same sample. At that point 749 had registered attacks and 170 distinct targets had died. The hunt continues until the five-minute timer starts the normal staggered logout. No installed settings changed.

Publication on feat/swarm-mangyang from 31898b55. Retain the reusable scenario and counters only. All modes keep the current 25-slot reserve, including the full hunt. No live stress run for publication. All seven example tests passed. [PR #315](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/315).
