# Build the remaining official-client systems

Claude · Handoff · Owner request. The systems that server PR 23 left out, see the "Not built" parts of [docs/systems](../docs/systems/README.md).

**Branch and pull request:** `feature/remaining-systems`, the pull request against `main` lists upgrade steps, limits and open decisions

**Matching work in the other repository:** none planned. The Rust client is updated separately.

**Files and packets:** new modules under `silkroad-agent/src/game` and `crates/silkroad-protocol/src`, small edits in `input/system.rs`, `game/mod.rs`, `config.rs`, `schema.rs`, migrations from `20261229000001`.
Job progress and robbery (3541, 7533), pet potions, revival and fellow pets (7421 7425 7427 7547 725A 70C7 70C0 715F), avatar options 34A9, item lock (7580 7583 3585 7581), stall network (7461 7462 7463), titles 7602, 3204, chat kind 18, 7160 7619 758A 758B 7591, guild wars (7110 to 7114), guild roles 70FF, crests (347F 74F8 766C), mercenaries 7259, events, arenas, dungeons and fortress (7574 70ED 74F6 74DF 74E0 74B2 7604 7605 74D3 7588 766A 751A 751C 7519 751D 705D 705E 7450 7451 7586 759D 7679 7680 3567 70DB).

Academy and honour (7478, 7483) belong to [server PR 25](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/25) and are not touched. The Item Mall stays deferred.

## Changes

- Every request above is built or documented with the reason and what it needs. The [overview](../docs/systems/README.md) lists the pages. The [triage](../docs/official-request-triage.md) and [request identification](../docs/systems/request-identification.md) list each ID.
- The owner does not want an item lock. It was removed completely, only the layouts stay in [item extras](../docs/systems/item-extras.md). The owner has not decided about the Christmas socks, see [events](../docs/systems/events.md).
- Eight migrations, `20261229000010` to `20261229000026`. The startup check names a missing one, including `20261227000019` from main.
- Main's pet health, death and revival (server PR 29) stay as they are. This work adds states, cures and the health of transports.
- `B045` for gates, transports, special NPCs and specialty traders follows the client's reader `00DC6520`. The Rust client reads the same shared types and needs the same server revision.

## Verification

- Full run at `c6c977e` with `player-exchange` and `riding-horses`: 974 passed, 0 failed, 103 ignored. This includes the packet registry test and the migration check.
- Agent tests at `52486ee` without these features: 649 passed, 0 failed, 99 ignored. Only one protocol test changed after that commit.
- Protocol crate with `v657`: 205 passed, 0 failed.
- The full game schedule starts and runs with the real client data, with all new systems on and with all of them off.
- `cargo check --locked --workspace --all-targets` passes. SQLx ran in offline mode.
- Independent reviews of layouts, item and gold safety and PvP. The confirmed findings are fixed.
- Not run: the ignored PostgreSQL tests, the official client and the Rust client. No new SQL was ever executed.

## Next

1. Apply the migrations to a copy of a database and start the agent.
2. With the official client, click a city gate first, then a shop, a specialty trader and a transport.
3. Follow the test list at the end of each page in `docs/systems`.
4. The owner answers the questions listed in the pull request.
