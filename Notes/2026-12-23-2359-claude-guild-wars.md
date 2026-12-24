# Guild wars, roles and crests

Claude · Handoff · Part of [the remaining systems](2026-12-23-2215-claude-remaining-systems.md). Build guild wars, guild roles and crests for the official client, and establish what guild mercenaries are.

**Branch and pull request:** `rs/guild`, merged through `feature/remaining-systems`

**Matching work in the other repository:** none

**Files and packets:** `chat/guild_wars`, `chat/guild_crests`, `chat/guild_extras`, `chat/guild.rs`, `game/renaming.rs`, `game/spend_item.rs`, `world/shop.rs`, protocol `guild_war.rs` and `guild_crest.rs`. Packets 7110, 7112, 7113, 7114, 3109, 38F5 kinds 19 to 32, 3080 kind 0A, 70FF, 3103, 766C, 3257 and item use of 9268 to 9271.

## Changes

- [Guild wars](../docs/systems/guild-wars.md): declaration, answer, fights between the two guilds, score, end. Only without a stake of gold.
- [Guild roles](../docs/systems/guild-roles.md): commander, deputy and engineer. Three more roles need a fortress of the guild.
- [Guild crests](../docs/systems/guild-crests.md): register, delete and show, for guilds and alliances.
- [Mercenaries](../docs/systems/mercenaries.md): not built, the known facts are listed.
- The roster is sent again after a teleport, because the client clears its guild window there.

## Verification

- Agent tests: 599 passed, 94 ignored. Protocol tests on the base `e0832e3`: one failure, `standard_merchant_target_has_shop_bit_without_flag_war_or_tax`, from the fortress merge and already corrected by `d21509a` on `feature/remaining-systems`.
- The SQL and the migrations `20261229000013` to `20261229000015` have not run against a database. The tests `wars_are_stored_once_and_closed_once`, `crest_and_item_are_stored_together`, `guild_transactions` and `succession_founding_and_audience` cover them and need one.
- Official client: not tested. Rust client: not tested.

## Next

1. Run the ignored database tests, then the migrations. The agent does not start without them.
2. Follow the test script at the end of each page with the official client.
3. Owner decisions: whether a war can have gold at stake, how many points a kill is worth, and whether an unlimited war ends by itself. Decided since: every war ends after 30 days at the latest.
