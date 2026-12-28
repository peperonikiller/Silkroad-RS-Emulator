# Remaining gaps in combat and skills

Claude · Handoff · Priority 1, stages 1–3, assigned by RobinNoop. List every skill effect code with its state, fix what the client data explains, and check skills between two players by script.

**Branch and pull request:** `fix/remaining-skill-gaps`, [draft PR 174](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/174)

**Claim:** [Contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8133006747)

**Matching work in the other repository:** none

**Files and packets:** `docs/skill-parity.md`, `silkroad-agent/src/game` (damage, status, support, target support), `silkroad-agent/src/agent`, `crates/silkroad-data/src/skilldata.rs`. No new packets.

Not touched: recovery by avatar options and `3057`, knockdown and attack retargeting (Marsh), damage of monsters (decided by the owner).

## Result

- Every effect code of the player skills up to level 110 is listed with its state in `docs/skill-parity.md`.
- Shock, Darkness, Bleeding, Disease, Short sight, Panic, Fear, Bind, Frostbite and Dull do what the client text says. `apau` and `spda` add points, `spda` weakens the shield, `reat` and `bgra` weaken states.
- The target support key hands over players too.
- `game/two_player_skill_tests.rs` checks the skills that nobody had tried between players, with the real skill data.

**Checks:** the full local server run passed. Not run: seasonal bosses (newer Media.pk2), one GM slot test (prepared character), portal tests (npm packages).

**Official client:** not tried. **Rust client:** not touched. No migration, no new packet, a restart is enough.

**Open:** what the official client shows for each state, the avatar options of `34A9`, the numbers of Combustion, and the inferred and local values marked in the docs.
