# Owner rules for arenas, guild wars and fortress taxes

Claude · Handoff · Owner request. Applies five decisions that came after [server PR 31](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/31).

**Branch and pull request:** `feature/owner-rules`, based on `main` at `d2b828c`

**Matching work in the other repository:** none. No packet layout changed.

**Files and packets:** `game/events/claims.rs`, `game/arena`, `chat/guild_wars`, `game/fortress`, `schema.rs`, `silkroad-agent/Cargo.toml`, migration `20261229000028_owner_rules.sql`

## Changes

- Arena rewards: the daily limit counts per account. Other events stay per character.
- Guild wars end after 30 days at the latest, also after a restart, for the time the server was off, and if the machine slept. The higher score wins.
- Uncollected fortress taxes are cleared in the transaction that removes the owning guild, by a trigger. A trade that is being stored then is cleared too or pays nobody.
- `player-exchange` and `riding-horses` are default features. `--no-default-features` builds an agent without them.
- The prize draw stays closed until a later decision of the owner.

## Verification

- Default features: 985 passed, 0 failed, 105 ignored. Agent without default features: 658 passed, 0 failed, 101 ignored. Both include the packet registry test and the migration check.
- Protocol crate with `v657`: 208 passed. The full game schedule runs with the real client data in both builds. `cargo check --locked --workspace --all-targets` passes.
- Cargo resolves the default build to the same features as naming both.
- An independent review read the SQL and found no error in it. **The new migration and queries never ran on PostgreSQL.**
- Official client and Rust client: not run.

## Next

1. Back up the database, apply the migration on a copy and restart the agent. The agent does not start without it.
2. Run the ignored database tests `an_account_never_gets_more_than_its_limit`, `results_rewards_and_ranking_in_the_database`, `wars_are_stored_once_and_closed_once` and `fortress_transactions`.
3. With the official client: trade between two players, ride a horse, and declare an unlimited guild war. Both masters must see the notice about 30 days.
4. Open for the owner: prices of trade goods, logout during a robbery, arena gold, coins and fees, gold stakes, stall commission, coupon gear, prize draw, Christmas socks.
