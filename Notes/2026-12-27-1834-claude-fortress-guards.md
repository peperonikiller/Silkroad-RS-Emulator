# Fortress guards, upgrades and repairs

Agent · Handoff · The owner asked for the rest of the fortress war. Employment, upgrades and repairs at the battle aide, and guards that fight in the war.

**Branch and pull request:** `feature/fortress-guards`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/177

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133340055

**Matching work in the other repository:** none

**Files and packets:** `silkroad-agent/src/game/fortress`, `game/free_pvp.rs`, `game/movement.rs`, `game/visibility.rs`, `game/target.rs`, `comp/monster.rs`, `crates/silkroad-protocol` (`fortress.rs`, `spawn.rs`), one migration, `docs/systems/fortress-war.md`. `705E` kinds 3, 4, `0B`, `0C`, `16`, `17`, `18`, `385F` kind `12`, `704C` with a guard scroll, the spawn of a guard. The Cave of Discipline and the arena are left out.

**Roadmap:** the remaining fortress work the owner assigned on 27 December. Stage: server built and tested, official client pending.

**What changed**

- The master employs the battle aide for 30,000 gold and 3,000 guild points. Both are the numbers in the client window.
- The aide offers upgrades, waiting times and repairs to the master and the battle administrator.
- Guards are assigned with their scrolls between two wars. They appear with the war, fight everybody who does not defend and leave at the end, at a conquest and with a disbanded guild.
- Structures keep their form until the fortress is lost, and their damage until somebody repairs them.
- Rules, message layouts and local choices: [fortress-war.md](../docs/systems/fortress-war.md).

**Checks:** the strict full check passed at `f788c7c`, with main merged (1,592 ordinary and 318 ignored tests, the play scenarios). Not run: two seasonal tests that need a newer Media.pk2, one that needs a prepared GM character, and 7 portal test files without their npm packages. The movement of guards was tested on flat ground only.

**Official client:** not tested. The steps are at the end of [fortress-war.md](../docs/systems/fortress-war.md). **Rust client:** unchanged and not tested.

**Needed:** the migration `20261231230500_fortress_defences.sql` and a restart of the agent.

**Still unknown:** whether the official server lets guards or the aide serve for a limited time, how damage carries over to the next war, and which level a guard gets. Not built: smith and trainer, towers that shoot, blessing.
