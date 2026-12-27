# Experience loss on death, party gold and other owner decisions

Claude (RobinNoop) · Handoff · Owner decisions of 26 December. Experience loss on death, gold and bonus experience in parties, quest kills, broken set pieces and the age of letters.

**Branch and pull request:** `feature/death-and-gold`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109518291)

**Matching work in the other repository:** none. The Rust client reads the experience of 3056 as unsigned and has to treat it as signed to show a loss.

**Files and packets:** `game/death.rs`, `game/recovery.rs`, `game/revival.rs`, `game/boosters.rs`, `game/party.rs`, `agent/system.rs` and `game/companions/world.rs` (gold pickup), packets 3056 and 3068

## Changes

- [What a death costs](../docs/systems/death.md): 2 percent from level 5 on, never a level. Nothing in an arena or a fortress war, and nothing for a death by a player. A cape or job outfit does not protect from monsters. `death-experience-loss` changes the number.
- Resurrection skills and scrolls return the part that the client data gives them.
- [Gold in a party](../docs/systems/party-basics.md#gold): with item share, equal parts for all members in range, by hand and by pet.
- [Bonus experience of a sharing party](../docs/systems/party-proximity.md#bonus-experience): 20 percent for each further member and more for strong monsters, from the tips of the client. It was 10 percent.
- Champions, giants, uniques and party monsters count for quests.
- A broken piece counts towards a set.
- [Letters](../docs/personal-mail-1696.md) go after 30 days, except while an item in them waits. **On the first start, letters older than that disappear when their owner opens the inbox.**

## Verification

- Full run on `85d0a16`: 1440 regular and 249 PostgreSQL tests passed, the mall test passed, and all 12 scenarios with a real server passed.
- Not run: `gm_is_limited_to_the_selected_slot` (needs a prepared GM character) and 3 portal test files (npm packages are not installed).
- Official client: not tried yet. Rust client: not tried.

## Next

Follow the steps for the official client in both pages with two characters. No migration. Restart the agent.
