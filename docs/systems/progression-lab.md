# RustyRoad progression lab

Local verification, 1 January 2027. Both worktrees use feat/progression-lab, based on server 1d3f67c1 and Rust client 1340d64. The tests used disposable characters, an isolated database and loopback endpoints. Nothing in this report implies a production deployment or live international server verification.

## Monster drops

Use **Admin → Monster drops**. Search a monster by ID or code, review the compiled base plan, and search items for an independent supplemental roll. Probabilities use millionths internally. Enter 0 to remove a saved addition. Saving requires write access and password confirmation. A stale previous probability, an invalid item or an excessive per-death budget rejects the change. The agent validates the full proposed definition set before replacing operator.drops in the configured loot directory. Keep that file private and back it up. Restart the agent to apply saved changes to gameplay. A preview uses the saved version immediately.

The simulator rolls 1 to 50,000 kills with the loot compiler and generator. Match killer level, region, summoned status and respawn time to the encounter. Ordinary loot can be blocked by the configured level difference. Personal and ground awards are separate. Empty counts refer to ground drops. Quest progress, seasonal awards, market value, player inventory capacity and actual delivery are outside the simulator. Running a test never awards anything. In isolation, Tiger Girl at 10,000 kills returned 10,000 guaranteed additions, while an overlevelled attacker got no ordinary drops. The browser exercise added and removed a 0.1234% roll.

Run the ignored all_monster_coverage test with SILKROAD_MEDIA_PK2 pointing to the desired archive and SILKROAD_DROP_REPORT pointing to a new local JSONL file. Use a clean loot directory for baseline comparisons. The report contains candidate pools including conditional items. Never publish the private pack or full extracted report.

| Scope | Result |
| --- | --- |
| Enabled MOB_ records | 8,393 in each archive, identical structural outputs |
| General records | 1,877 compiled plans with gold, equipment and consumable sources |
| Other records | 6,516 outside the ordinary plan, including job, fortress, quest and event actors |
| Unique-flagged records | 780 of 781 have plans. Review MOB_FW_MUJIGI_140 in fortress context before assigning ordinary loot |
| Jupiter, Arabia and Sky Temple code families | 107/107, 65/65 and 75/75 respectively |

Matching the same compiler against two archives does not establish the official server's hidden probabilities. [SRO Codex mechanics](https://srocodex.com/mechanics/drops) and its [drop calculator](https://srocodex.com/guide/calculators/drops) are comparison aids. Keep locally inferred boss pools marked as estimates until comparable kill samples establish the rates.

### Collection quests

In [game.loot] set community-quest-rates = true to opt in and restart the agent. The default is false. Nineteen matched quest, monster and item combinations cover 14 quests. The local overrides apply only where the current chance is 100%, preserving other explicit rates, eligibility, party rotation and completed objective handling.

The comparison used the [OpenSRO script catalog](https://github.com/opensro-dev/opensro/blob/4cecbf98c45f5e27dbc2ce0c25a4a48de08e7bf5/apps/server/internal/game/quest/catalog_generated.json) and [compiled catalog](https://github.com/opensro-dev/opensro/blob/4cecbf98c45f5e27dbc2ce0c25a4a48de08e7bf5/apps/server/internal/game/quest/.generated/compiled_quests.json). These are community estimates.

| Percent per eligible kill | Quest IDs, for the specific source pairs in quest_pages.rs |
| --- | --- |
| 10 | 39, 222, 223 |
| 20 | 40, 41, 42, 43, 127, 129, 221, 253 |
| 33 | 220, 252 |
| 50 | 125 |

## Level 140 and quests

The catalog still has 1,245 of 1,248 rules. The unmatched records are a guide (1) and tutorial notices (1121 and 1127). Inventing turn-ins for these would distort the count. The Chinese and European quest simulations passed against the local and 1.696 archives. Two known Sky Temple reward editions are selected by fixed signatures only when the ordinary reward row is missing. The revised edition grants 5,000 SP on 1803, and 15,400 SP plus 960,000 gold on 1805. Free-form text never supplies a payout.

The packed tests covered ground, NPCs and gates, Jupiter room unlocks, Arabia's party and level conditions, Kalia and Baal triggers, Sky Temple restrictions, equipment checks, cap XP and continued skill experience. A full unassisted playthrough with boss kills, treasure and repeat turn-ins across resets is still needed for each race.

### Repeating the Swarm crossing check

Use the swarm example against an isolated loopback agent. Keep the runner's standard input open. Run **entrances 8 45 2 1000** for solo checks or **entrances 9 45 2 1000** for the party case. These are synthetic level-140 fixtures with disabled credentials. They test the normal request and load sequence from a placed starting position. They do not demonstrate levelling, pathfinding to a gate or a dungeon clear. Compare entrances (visible references), accepted and rejected (server answers), arrivals (sources followed by a completed map load) and transfers (individual completions). A successful process exit alone does not establish passage.

| Source | Target | Observed on the isolated agent |
| --- | --- | --- |
| 207 | 208 | Western approach to Jupiter Field loaded |
| 209 | 220 | Jupiter Temple beginner route loaded |
| 239 | 240 | Baghdad local gate loaded |
| 249 | 246 | Kerim refused solo with 0x1C2A. An early follower saw 0x1C28. Both transferred when the party leader entered first |
| 348 | 349 | Sky Temple A loaded |
| 349, 350 | 348 | Both returns loaded |
| 351 | 353 | Return toward Baghdad loaded |

## Jobs and matches

In a non-instanced town, a trader and loaded transport both in a protected area retain committed cargo across disconnect without spawning a duplicate pile. Road disconnects still unload once. Long-distance reconnection while a cart is vulnerable, attack routes, upgrades and theft balance need further comparison. The database checks covered pet loads, one-time payout on a restored contract, both factions' kill credit, aliases and promotion. Public Hunter and Thief rankings use job aliases and honor character visibility.

The PvP status file retains the 100 latest aggregate outcomes. Zero finishers show as abandoned and produce no Discord result. A timed six-player Swarm run completed all 12 transfers and recorded six draws. It had no combat actions. The map and database checks cover walkable starts, flag and pole approach, fortress structures, results, rewards and ranking persistence. Contested victories, tower access, occupation through settlement and flag payouts still require play evidence.

## Operators

- Local SMC → Live outdoor map. Select a sector, filter, and inspect a marker. Samples refresh at most once per three seconds while requested and expire from active collection after 20 seconds. Marker detail is capped at 4,096 per sector. Player coordinates and rosters are excluded from the public world report.
- Local SMC → select a character → Inventory, account storage and GM history. The search shows saved items and the last 40 GM changes. Uncommitted inventory operations may not yet be visible.
- Operations graphs include aggregate on-character gold sampled every ten minutes over seven days. A 5% or greater hourly increase with the same character count prompts review. Storage and escrow are excluded. This is a money supply indicator. It cannot establish price inflation or fraud. Spawn editing and a complete creation and transfer ledger remain open.
- Portal deployment requires existing-role grants and the companion schema. Follow [website setup](../../tools/smc/community/README.md). No live migrations, restarts or bot messages were performed.

## Discord

World announcements are opt-in in the Discord admin panel. They use the server status channel. Alerts cover observed Unique transitions, credited defeats, seasonal countdowns, match registration and results, and new open parties. Party alerts are throttled and contain only party number, level range and capacity. Weekly reports use the first eligible poll on Monday after noon UTC and include recent logouts and current public leaders. Short events between polls can be missed.

- /parties lists open slots. /guilds displays active recruitment. /recruit requires exactly one guild master on the linked verified account on this shard. /recruit-stop withdraws the listing. Leadership is rechecked at read time.
- /sales opts in to private sale notices. /sales-stop or unlinking clears the preference and pending notices. A sale queues a receipt in the same transaction, so rollback cancels it and collection does not erase it. Notifications are grouped by recipient and claimed once. Closed DMs or delivery errors can lose a notice. Delivery never falls back to public chat. The queue discards entries over 24 hours old on processing.
- Verified with a temporary PostgreSQL instance and mock Discord delivery. Test real permissions, DM delivery and command registration in a staging guild before enabling production announcements.

## Rust client and test scope

On the companion client branch, terrain displacement fades at grazing angles and grass tilts with gentle slopes while skipping cliffs. Water uses viewing angle and the current sky for reflection fallback. Gear converts the packed highlight exponent and emissive fields to bounded material values. Weapon seal particles retain their own emitters. In crowds of at least 16 peers, unchanged distant idle poses sample at 20 Hz beyond 24 metres and 10 Hz beyond 50 metres. Movement, attacks, local characters and nearby actors remain on the normal update path. Confirm frame time and visual quality at peak population before claiming a performance improvement.

The skill reference inventory matched across both archive sets for 36,024 ranks, 18,158 effect layers and 18,848 markers. The original lookup runs first. Fallbacks resolve 11 Desert Snake clips and one Blue Tiger idle. Seven of 3,738 referenced clips remain unresolved, including Dark Guardian (4), Void Devil (2) and a heavenly gods attack (1). Inventory counts do not verify the appearance or timing of every cast.

### Local checks

Code under test was server ef51a4d3 and client efe4732, including earlier commits on the same branches. Database and archive checks were also run during implementation. These groups overlap.

| Check | Observed |
| --- | --- |
| Focused agent suite | 495 passed, 90 ignored by the normal runner |
| Loot crate and Swarm example | 55 and 8 passed |
| Selected archive and navigation checks | 19 passed |
| Level cap, jobs and competitive checks | 17 passed initially. Three missing-database cases passed on rerun with a fourth persistence test |
| Cargo database scenarios | 2 passed |
| Chinese and European catalog simulations | Both passed on each archive set |
| SMC and Discord | 39 passed with an isolated portal database |
| Client rendering, skills, material and equipment checks | 22 passed with MCP enabled |

Edge exercised the local map, saved inventory and storage views and the drop simulator against the isolated agent. The portal test supplied a mock login. Six Swarm players and 229 monsters were visible across 12 sectors. No living Unique was present during that sample. The original 1.696 executable and live iSRO service were not exercised. F10 is reserved for the owner.

Two MCP-enabled clients at levels 1 and 140 entered Jangan with zero reported packet issues. A second run separated the spawn positions and equipped the level-140 fixture with six armor pieces and a +9 glaive. The nighttime screenshot showed the equipped armor, the purple weapon particles and a tip flare. The screenshot is a local smoke check only. It does not establish full visual parity.
