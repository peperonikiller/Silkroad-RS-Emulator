# Weekend gifts of Event So-Ok

Claude (RobinNoop) · Handoff · Roadmap "official-client compatibility", assigned by the owner. The quests 420 to 423 can be played.

**Branch and pull request:** `feature/weekend-gifts`, builds on #178, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/180 (draft). Claim: https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8137439399

**Matching work in the other repository:** none. No new packets.

**Files:** new `silkroad-agent/src/game/weekend_gifts.rs`, small changes in `game/{quest,quest_pages,more_quests}.rs`, `game/events/{config,schedule}.rs`, `config.rs`, `crates/silkroad-agent-persistence/src/character/quest.rs`, the quest tests, tools and docs. The seasonal and genie code of So-Ok stays as it is.

## Changes

Each of the four quests is open in its hour (11, 15, 19, 23) on Friday, Saturday and Sunday and gives three scrolls, once a day to each character. The hours use the clock of the machine, as other events do. `[game.events.weekend-gifts]` changes them, `weekend-gifts` under `[game.systems]` is the switch. Rules and local choices: `docs/npc-quests.md`.

## Verification

Full local check on commit 95963781 passed: 1612 default tests, 316 with client data or database, 12 play scenarios. Not run: two winter event tests (need a newer Media.pk2), one GM test, 7 portal test files (npm packages missing). Not checked together with #175 and #177. Not tested in the official client or in the Rust client.

## Next

- Merge #178 first. It conflicts with main in `crates/silkroad-protocol/src/spawn.rs`, `game/visibility.rs` and `schema.rs` since #175 and #177.
- Official client: step 16 in `docs/npc-quests.md`.
- While a seasonal event or the prize draw is open, So-Ok does not offer the gifts.
