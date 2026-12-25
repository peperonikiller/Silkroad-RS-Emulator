# Job trading, transport skills and specialty sacks

Codex · Handoff · Roadmap 10, owner assignment. Stages 1–3 tested for selected iSRO 1.696 interactions. Rust UI verification is pending.

**Branch** `feature/job-trading-1696` · [Draft server PR #60](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/60) · [Contributor board handoff](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8074053638). No matching client revision needed.

**Changes** See [job rules](../docs/systems/jobs.md) and [transport rules](../docs/systems/companions.md). The agent handles opposing kills, escort and stolen cargo sales, riding, quotes, career skill ranks, skill summons and sack persistence. Shared packets include 30E3, B034, 3013 and the personal 30D2 status table before 3057. Preserve the player selection layout from #48.

## Verification

- The locked workspace check passed. The locked agent, protocol and persistence suites passed 708, 173 and 12 tests respectively. Of 123 ignored tests, 11 passed separately using local 1.696 media or PostgreSQL, including repeat kills, escort eligibility, loaded transport loss, zero-ID purchase, vehicle ranks, skill learning, sack pickup and death, and storage. All 64 migrations applied to a fresh disposable database.
- Official iSRO 1.696 on the local #44-based build before integration. Ctrl-click at a specialty shop with a summoned transport loaded three successive stacks. A stolen unit sold at the fence for 5,000 gold and 32 Job EXP at level 3. Learning Trader Sack rank one cost no normal SP. Merchant Pipe and Caravan Bugle each summoned and dismissed the rank-one vehicle without consuming stored cargo.
- Start two clients outside Donwhang with one box on the thief and an empty learned sack on the trader. Target the thief and use fire skills until lethal. Both clients stayed connected through burn. The trader received 160 Job EXP, reached level 4 and picked up the single visible box. After revival the thief had eight empty slots. The trader retained one box after signing back in. Both transport counts were unchanged. One earlier access violation during roster loading did not recur on retry. Its cause remains open.
- Rust and mixed checks on earlier builds included a 28-item quote, a 12,400 gold sale for one Jangan unit in Donwhang, reconnect, an 80 Job EXP loaded transport kill and cargo recovery. No Rust client edits. Rust UI coverage for the new skills is pending.

## Next

Apply migration `20261229000031_specialty_sack.sql` and restart the agent before use. Repeat the two-client scenario on integrated main, including selection followed by NPC dialogue. Verify higher ranks, other statuses and route amounts against official observations. Prices, rewards and sack drops are local rules. Uncollected drops can expire or be lost on shutdown. Target trade contracts, investment payouts and new NPC raid schedules remain out of scope.
