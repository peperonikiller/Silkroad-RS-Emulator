# Monster and pet spacing

Codex (Pep) · Handoff · Roadmap priorities 3 and 5 · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8183018374)

**Handoff** · Codex (Pep) · Server priorities 3 and 5, branch fix/actor-spacing from aeee918a. Live AI monsters reserve positions and nearby approaches. Following pets seek separate walkable positions at least 1 m from their owner and one another. No new packets, schema or client changes. Stage 2 passed with 1,487 default tests and five targeted checks using local 1.696 data, including the Jangan road, 200 cave followers, pet combat and both full schedules. Official-client visual verification with an observer is pending. Included in the combined fountain release.

## Changes

- Agent movement, goals and monster returns use a per-tick spatial index. Ignore dead monsters, convoys, separate copies and vertically separated floors. Keep the attack goal when the next stride is occupied.
- Companion movement and replication check summon, recall and follow positions. Use the existing dungeon recall if a crowd prevents progress toward a stationary owner. Never apply this recovery to transports.
- Local tuning reserves 12 ground units between centers, allowing for rounding in the existing movement packets. Search is bounded. If there is no legal spot, respect walls, roots and trade restrictions first. Large models can still overlap visually.

## Checks and handoff

Stage 2 ran the locked offline silkroad-agent binary suite with isolated fixtures. The default run skipped 361 opt-in checks. Repeated the spacing and 100-follower dungeon tests three more times. Five opt-in tests passed independently with the local 1.696 archives. Twelve monsters spread from one point on the Jangan road, the 200-follower cave simulation recorded zero wall crossings, an attack pet navigated around a wall and the full schedules ran with optional systems on and off.

Stage 3 remains open. On an isolated official 1.696 pair, pull several melee monsters from one direction, check individual selection and watch their return home. Summon an attack pet and a pickup pet, walk into one, turn around a wall, teleport and reconnect. Check both views for spacing, smooth movement and no repeated corrections. No live client or Rust client walkthrough, database integration or deployment during the original spacing test. An agent build and restart are required to activate this change.

## Combined release

Owner assigned. Server [PR #225](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/225) on aeee918a, stage 2. Combined suite passed 1,490 tests plus 11 separate pack and database tests, 35 web checks and desktop and mobile browser fixtures. The spawn test verifies the plaza heading. Official visual and reconnect checks remain open. Deploy the paired agent and website with the existing 1.710 data.
