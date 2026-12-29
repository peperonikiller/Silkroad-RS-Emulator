# Consignment departures

Additional owner reports cover Hotan stair height during movement and the client closing on a notice during reverse return. Inspect the agent's movement and server broadcast systems, including 3026. No executable edits.

Codex (Pep) · In progress · Priority 10 stages 1–3 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8173523878)

Follow-up in game/jobs/caravans.rs, tests and job documentation. Limit shield and vulnerability notices (3026) to suited players in view of any transport. Keep departure, arrival and destruction server-wide.

Installed server gameplay revision d853c680 and guide revision 2c7067f3 on Rusty. The 60, 30 and 15 second warnings were acknowledged. Both game services returned healthy. No migration or PK2 change.

Final agent suite passed 1,474 tests with 356 opt-in checks skipped. Ran seven additional checks on the local packs and a disposable migrated database. All passed, including Hotan dash and ascent, Ghost Walk observer, two Jangan wall checks, new departure visibility, single payout after reload and route replay across six timing profiles. No post-deploy official client or Rust client run. Check the next actual departure, target motion with a second observer, a notice during a reverse scroll, Hotan stair ascent, and the in-game guide. No new PR for these local changes.

Server only, fix/caravan-town-departure. At the start of a Hunter run the observer beside Trader Yusun in the official client saw no caravan. Check spawn visibility and move new departures to the town job NPC, keeping saved cart positions and cargo. Covers game/jobs/caravans.rs, route.rs, tests and job documentation. No intended wire changes.

Reviewed [#213](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/213) and [#214](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/214). #213 passed 1,470 agent tests. Combined #214 tree passed 1,472 agent, 17 persistence and 234 protocol tests. Also checking monster motion synchronization for priority 5, server agent and sync tests. Owner added the embedded Genie guide in tools/smc/community/index.mjs and guide.css.

Both PRs merged. Based on 0475ff65. The embedded guide uses a separate stylesheet. Rendered the served page with Windows WebBrowser at 800 by 568 and verified the public classic-browser redirect and stylesheet. 27 community tests passed on disposable data, three unrelated fixture suites skipped.

The official 1.696-based client closed while loading after a reverse scroll with Devil Spirit. The recorded failure is in 3026 source 7 during chat window lookup. The original message text is unknown. Skip caravan, shutdown and server notices until the recipient finishes loading. This differs from the berserk spawn fixed by #214. At Hotan X 252 Y 50, running uphill after Ghost Walk repeatedly triggered a position correction below the stairs. Use the validated dash trace's final height. Test by dashing uphill near the east stair and running on to the plaza.

At a new departure stand beside the announced town job NPC, wait for all three animals, walk away and return. The official client originally showed none near Yusun while the server had already placed the animals down the road. Automated checks exercise new spawns and re-entry at eight NPCs. The route test originally caught snagging on a Smuggler turn, corrected by changing the approach. Movement sync refreshes a monster's current route or stationary position after loading, without replaying stale movement. Test a moving target at the edge of attack range and observe from another client.
