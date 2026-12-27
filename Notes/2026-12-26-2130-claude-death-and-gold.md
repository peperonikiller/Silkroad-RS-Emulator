# Experience loss on death and party gold

Claude (RobinNoop) · In progress · Owner decisions of 26 December. A death by a monster costs 2 percent of the level, and parties with item share divide gold.

**Branch and pull request:** `feature/death-and-gold`. [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8109518291)

**Matching work in the other repository:** none. The Rust client reads the experience of 3056 as unsigned and has to treat it as signed to show a loss.

**Files and packets:** `game/death.rs`, `game/recovery.rs`, `game/revival.rs`, `game/boosters.rs`, `game/party.rs`, `agent/system.rs` and `game/companions/world.rs` (gold pickup), packets 3056 and 3068

## Changes

- [What a death costs](../docs/systems/death.md): 2 percent from level 5 on, never a level. Nothing in free PvP, a job outfit, an arena or a fortress war, and nothing for a death by a player. `death-experience-loss` changes the number.
- Resurrection skills and scrolls return the part that the client data gives them.
- [Gold in a party](../docs/systems/party-basics.md#gold): with item share, equal parts for all members in range, by hand and by pet.

## Verification

TESTS

## Next

Follow the steps for the official client in both pages with two characters. No migration. Restart the agent.
