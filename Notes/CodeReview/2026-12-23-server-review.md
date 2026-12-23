# Server code review, 2026-12-23

Claude · Handoff · Owner request. Full review of both repositories. No code was changed.

**Reviewed revision:** server `80591ec`. Line numbers refer to it.

**Client findings:** [client review](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/docs/code-review/Notes/CodeReview/2026-12-23-client-review.md) (branch `docs/code-review`)

## How to read this

These findings come from reading the code. Nothing was reproduced in a running game or with the official client.

- **Checked:** the relevant code was read a second time and matches the finding.
- **Reported:** one reviewer traced it, with no complete second check.
- **Possible:** the gap exists, but the timing needed to trigger it is unproven.

Paths without a crate name are under `silkroad-agent/src/`.

## Fix first

| ID | Problem | Where | Suggested fix | Status |
| --- | --- | --- | --- | --- |
| S1 | A client can cast later combo stages directly. They cost no MP and usually have no cooldown. Example: skill 9062 instead of 9051, which costs 16,342 MP and has a 10.5 s cooldown. | `game/action.rs:255`, `:489` | Reject any skill ID that is another skill's `next_in_chain`. Check `LearnSkill` too. | Checked |
| S2 | Moving cancels attack recovery, so skills with no cooldown can hit almost every tick. Combines with S1. | `agent/state.rs:502`, `agent/system.rs:540` | Keep a server-side "next action allowed" time that movement does not clear. | Checked |
| S3 | There is no character limit, and each new character has 5,000,000 gold that can go into account storage. This allows unlimited gold. | `login/charselect.rs:74`, `:757` | Count characters inside the insert transaction. Reconsider the starting gold. | Checked |
| S4 | A client can ignore the "name taken" reply and create the character anyway. Names are not validated and the database has no unique index. | `login/jobs.rs:175`, `login/charselect.rs:83` | Store `checked_name` only when available, validate names, and add a unique index on server and lowercase name. Clean up duplicates first. | Checked |
| S5 | Any player can attack any other player, including in town. PvP is open on the roadmap (priority 5), but attacks work today. | `game/action.rs:462`, `agent/goal.rs:209`, `game/damage.rs` | Reject player targets until PvP rules exist. | Checked |
| S6 | Packet queues have no limit in either direction and there is no per-tick budget. One frame can hold thousands of one-byte 0x706C requests. Login requests can be queued the same way before sign-in. | `crates/skrillax-server/src/lib.rs:191`, `input/system.rs:211`, `game/party.rs:646` | Bounded queues, a packet budget per tick, and disconnect when the outbound queue is full. | Checked |
| S7 | Neighbour lookup subtracts from an unsigned byte. In a debug build, a player reaching region 0 or 255 panics the whole server. The README and SMC use debug builds. | `crates/silkroad-navmesh/src/region.rs:10` | Checked arithmetic, and reject movement into regions without a navmesh. | Checked |

### S8. Login security

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S8a | Login 0x610A and agent auth 0x6103 are not marked as encrypted, so the Rust client sends passwords unencrypted. **Being fixed in server PR 15 and its client counterpart, branch `fix/secure-login-and-potion-cooldowns`. Not merged at the time of writing.** | `crates/silkroad-gateway-protocol/src/lib.rs:322`, `crates/silkroad-protocol/src/auth.rs:72` | Checked |
| S8b | The gateway has no login attempt limit. `LoginControlConfig` is unused. PR 15 limits its new HTTPS sign-in route, not direct gateway logins. | `silkroad-gateway/src/client.rs` | Checked |
| S8c | Secondary passcodes are stored and compared as plain text. | `silkroad-gateway/src/login.rs` | Checked |
| S8d | The `Register` command writes the password to the log. | `silkroad-gateway/src/main.rs:128` | Checked |
| S8e | The agent accepts a session token without checking the username, and wrong guesses are unlimited. | `login/charselect.rs:440` | Checked |
| S8f | The shard and game server silently use built-in default secrets if their config is missing or invalid. | `crates/silkroad-cluster-proto/src/config.rs`, `cluster_router.rs` | Checked |

## Fix next

### Lost items or progress

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S9 | Failed inventory and skill saves are logged and dropped, never retried. | `persistence/mod.rs:253`, `:306` | Checked |
| S10 | An item chest claim is marked as taken before the item is saved. A crash or failed save between the two loses it. | `game/item_chest.rs:172`, `:277` | Checked |
| S11 | Attendance check-in and its gift are separate writes. A failure between them loses that day's gift. | `game/attendance.rs:208` | Checked |
| S12 | A quest reward recovered at login raises the level but skips the stat points. | `game/quest.rs:417` | Checked |
| S13 | Shutdown waits for players to leave, with no deadline or notice. Killing the server can lose up to 60 s of progress. | `management.rs:20` | Checked |
| S14 | Guild creation writes gold outside the ordered wallet saves, so an older save could restore the fee. | `chat/guild.rs:108` | Possible |
| S15 | A fast rejoin does not wait for every save from the previous session. | `persistence/mod.rs:281`, `login/charselect.rs:262` | Possible |
| S16 | A flood of character list requests can exhaust the database pool and make other players' saves fail. Worsens S9. | `login/charselect.rs:131` | Possible |

### Freezes and lockouts

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S17 | Guild creation blocks the whole game loop on the database. A rejected name costs nothing, so it can be repeated. | `chat/guild.rs:365` | Checked |
| S18 | Quests that pay or charge gold block the game loop the same way. | `game/quest.rs:986` | Checked |
| S19 | One account can open enough sessions to fill every player slot. | `population/queue.rs:104` | Checked |
| S20 | The handshake has no timeout, and dropped connections can leave their socket open. | `crates/skrillax-server/src/lib.rs:71` | Checked |

### Gameplay

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S21 | Drop ownership is shown to clients but never enforced. | `agent/system.rs:195` | Checked |
| S22 | Pure debuffs reach monsters at any distance and draw no aggro. | `game/action.rs:319` | Checked; aggro part reported |
| S23 | Stunned or rooted characters with an existing goal may keep moving. How often depends on system order. | `agent/goal.rs`, `agent/system.rs:925` | Checked; frequency unknown |
| S24 | Dying to damage over time during a teleport leaves the player at 0 HP, unable to act or revive until relog. | `game/status.rs:276`, `game/recovery.rs:397` | Reported |
| S25 | Supplier gear has variance 0 in memory and NULL in the database. Using it before relogging can disconnect the player. | `game/supplier.rs:43`, `game/checkout.rs:254` | Checked; disconnect reported |
| S26 | Overkill damage inflates the EXP share. | `game/damage.rs`, `game/exp.rs` | Reported |
| S27 | Unique kill announcements are never sent, because nothing writes `UniqueKilledEvent`. | `game/unique.rs:256` | Checked |

### Quests and guilds

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S28 | Quest 512 cannot be completed. Both objectives use monster 32809 and only the first is ever credited. | `game/egypt_data.rs:533`, `game/quest.rs:1258` | Checked |
| S29 | Quests that pay or charge gold fail if the resulting balance is above 2,147,483,647. | `crates/silkroad-agent-persistence/src/character/quest.rs:148` | Checked |
| S30 | If a guild master deletes their character while members remain, nobody can manage or disband the guild. Deleted members also keep their seats. | `migrations/20261219000002_guild_rights.sql` | Checked |
| S31 | Inviting someone already in a guild returns the wrong error code because two texts differ. | `chat/guild.rs:45`, same migration line 84 | Checked |
| S32 | Guild operations share one queue and reload every online player's guild. | `chat/guild.rs:109` | Reported |
| S33 | Guild prompts have no server timeout and block party, trade and revival prompts. | `chat/guild.rs:494` | Reported |

### Chat and mail

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S34 | Chat has no rate limit, length limit or control character check. Line breaks can fake messages from other players in the Rust client. | `chat/system.rs:34` | Checked |
| S35 | Anyone can fill another player's 30-message inbox, and one shared mail queue serves everyone. | `chat/mail.rs:85`, `:238` | Checked |

### Smaller robustness issues

| ID | Problem | Where | Status |
| --- | --- | --- | --- |
| S36 | Bad gateway input can panic that connection: a passcode length over 8, or a database error during login. | `silkroad-gateway/src/passcode.rs:45`, `login.rs:41` | Checked |
| S37 | Serving patches reaches `todo!()` when patching is configured and a client is outdated but still supported. | `silkroad-gateway/src/patch.rs:61` | Checked |
| S38 | The shard link can lose a frame when a heartbeat interrupts a read, and an old connection can unregister a new one. | `cluster_router.rs`, `silkroad-shard/src/cluster_server.rs:141` | Possible |
| S39 | Picking up something that is not a drop floods the error log. | `agent/system.rs:189` | Reported |

## Not reachable today

**S40. Magic Pop lets the client choose its own prize.** The server creates whatever item ID the client sends, with a 20% chance per card (`game/magic_pop.rs:100`). No source of cards was found in the shop list, drop config or attendance gifts, and Item Mall purchases are not implemented. Fix this before adding any source of cards. Also check bag space before taking the card.

## Project setup

- There are no automated checks on GitHub, and the Dockerfile provides no database for sqlx.
- `silkroad-protocol` does not compile without its `v657` feature.
- `silkroad-gameserver` is a placeholder. The agent runs the whole game.
- These dependencies are compiled in and have published advisories. Whether each advisory affects this project was not assessed.

| Package | Current | Fixed in |
| --- | --- | --- |
| `rustls` | 0.23.25 | 0.23.46 |
| `rustls-webpki` | 0.103.0 | 0.103.16 |
| `serde_json` | 1.0.140 | 1.0.157 |

## Areas with no problems found

- Shop, storage and trade transactions, alchemy commits and mail attachments: no item or gold duplication found.
- GM and developer command permissions.
- Character ownership checks for list, delete, restore and join.
- Party state, friends and guild rank checks.

## Verification

- 13 packages that need no database: 223 tests passed, 0 failed, 2 ignored. `silkroad-protocol/v657`, `silkroad-gateway-protocol/v657` and `silkroad-launcher/service` were enabled.
- **Not built or tested:** `silkroad-agent`, `silkroad-gateway`, `silkroad-shard` and `silkroad-agent-persistence`. They may need a migrated database, and the review PC has none.
- Official client: not tested. Rust client against a live server: not tested.
- Not reviewed: `silkroad-smc` GUI, `silkroad-rpc`, most of `silkroad-packet-display`, `silkroad-data` parsers and PK2 shop prices.

## Next

1. Set up a disposable development database so fixes to the agent and gateway can be compiled and tested.
2. Start with S1 to S4. They are the easiest to abuse.
3. S4 needs a migration and a duplicate-name check first.
4. When fixing a finding, use its ID in your task note and pull request.
