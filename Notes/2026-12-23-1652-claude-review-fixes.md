# Fix the server review findings

Claude · Handoff · Owner request. Findings S1 to S40 from the [server review](CodeReview/2026-12-23-server-review.md) are worked through. Database and official-client checks remain.

**Branch and pull request:** `fix/server-review-findings`, [server PR 20](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/20)

**Matching work in the other repository:** none. No packet layout changed.

**Files and packets:** combat, login, gateway, shard, saving, quests, networking, guild, chat and mail code. Three new migrations.

## Before you upgrade a server

1. **Back up the database.** Test the migrations on an empty or disposable copy first. They have never run on PostgreSQL.
2. **Check for duplicate names.** `20261226000001_unique_character_names.sql` stops without changing data if two characters on one server share a name, ignoring case. Its error message contains the query that lists them.
3. **Apply all three migrations before starting the new agent.** Guild requests call a function from `20261226000002_guild_succession.sql`. `20261226000005_active_buffs.sql` adds the missing speed-drug table and leaves an existing one alone.
4. **Set private secrets.** The shard, game server and agent refuse to start with a missing or built-in cluster secret. Installs made with `tools/setup_local.py` have one. Otherwise set `SR_CLUSTER_SECRET`, or `configs/cluster/shard.toml`, to the same value for all of them.
5. **Optional settings:** `shutdown-grace` (30 s) and `shutdown-save-timeout` (60 s) under `[game]`, and `[login-control]` and `[passcode-control]` in the gateway config. The templates show them.

## Changes

| Area | Findings | Behavior now |
| --- | --- | --- |
| Combat | S1, S2, S5, S22, S23, S24, S26 | Later combo stages cannot be cast or learned directly. Moving or switching targets does not shorten attack recovery. Player targets are refused in `hostile_action_allowed` until PvP rules exist. Debuffs check range, town and living targets. Stun and root hold. Damage over time cannot kill during a teleport. Only HP actually lost gives EXP. |
| Loot and uniques | S21, S25, S27, S39 | Owned drops are reserved. Supplier gear matches its stored row. A unique kill is announced once, with the killer's name. A bad pickup target is refused once. |
| Accounts | S3, S4, S16, S19 | Four characters per account and server. New names use 1 to 12 letters, digits or underscores and are unique. A finished deletion is final. One session per account, and the newest sign-in wins. |
| Login | S8a to S8f, S36, S37, S38 | Attempt limits, hashed passcodes that upgrade on use, no passwords in logs, session tokens bound to their account, and no default secrets. Outdated clients get the existing wrong-version reply. |
| Saving | S9, S12, S13, S15, S18 | One ordered queue per account. Failed saves are retried, and a session that cannot be saved is closed. Shutdown warns, saves and exits within a time limit. A rejoin waits for earlier saves. |
| Rewards and quests | S10, S11, S28, S29, S40 | Chest and attendance rewards are stored with their claim. A kill counts for every matching objective. Quest payments use 64-bit gold. |
| Network | S6, S7, S20 | Bounded queues, 16 packets per client and tick (4 before entering the world), connection timeouts, and checked region arithmetic. |
| Guild, chat, mail | S14, S17, S30 to S35 | Guild creation does not block the game and is stored with its fee. A deleted master is replaced. Prompts expire. Chat and mail have rate and length limits. |

Also fixed: unknown save results in stack splitting, drops and mail claims, the berserk save, and three dependencies with published advisories (`rustls`, `rustls-webpki`, `serde_json`).

S8a was already fixed by server PR 15.

## Not finished

- **S37:** the gateway cannot serve patches. It only refuses outdated clients cleanly.
- **S40:** Magic Pop refuses every play and keeps the card, because the server loads no prize list to check the requested item against.
- **Starting gold** is still 5,000,000. That is a balance decision for the owner.
- **Crash window:** bag changes are stored at once, but skill points, EXP and skills every 60 s and on logout. A crash in between can lose the points from a used scroll. This is older behavior.
- The rate limits, queue sizes and timeouts are local choices, not official values.
- The missing systems from the [server plan](Plans/2026-12-23-official-client-server-plan.md) follow in a separate pull request.

## Verification

| Check | Result |
| --- | --- |
| Workspace library and binary tests, with trading and riding | 460 passed, 0 failed, 59 ignored |
| Agent tests with default features | 216 passed, 0 failed, 55 ignored |
| Ignored `packed_` tests with the official client's `Media.pk2` | 22 passed |
| `full_schedule` (all game systems, real archives, 20 updates, no players) | 1 passed |
| Launcher tests with the `service` feature | 4 passed, 1 ignored |

- Before the changes the first row was 340 passed, 0 failed, 51 ignored.
- **Not run:** any database test, any migration, `packed_quest_routes` (needs a local server config) and `silkroad-packet-display` (needs `wpcap.lib`).
- Two independent reviews of the combined change found six problems. All six are fixed.

- The compile-time SQL checks used query descriptions derived from the migrations, not a database.
- **Official client:** not run.
- **Rust client:** not run.

## Next

On the test-server PC, after the upgrade steps above:

1. Run the checks from the repository root. They verify the SQL against a real database.
2. Run the ignored database tests on a disposable database. New ones include `concurrent_creates_respect_the_limit_and_unique_names`, `plain_passcode_is_replaced_after_a_successful_login`, `succession_founding_and_audience` and the item chest claim test.
3. With the official client, check: sign-in and signing in twice, creating a fifth character, a taken name, normal combos, attacking while moving, debuffs from a distance, loot from another player, rejoining quickly, quest payments, chest and mail claims, guild creation and prompts, fast chat, and the shutdown notice.
4. Confirm which replies the official client shows for blocked logins, fast chat and refused loot. The server reuses replies it already had.
