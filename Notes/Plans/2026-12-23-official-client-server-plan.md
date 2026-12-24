# Server plan for the official iSRO 1.696 client

Written 2026-12-23 against server `6807a5b`. Goal: the official client can log in, stay connected and use every feature in scope, with the right result shown and saved. Rust client work is out of scope for this plan.

This plan orders the work and gives each unhandled request a place. The [roadmap](../../ROADMAP.md) still sets priorities, and the [tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) still holds live progress.

## Where the server stands

| Measure | Count |
| --- | ---: |
| Request types the official client can send | 215 |
| Accepted by the default server build | 86 |
| Accepted only with `riding-horses` (`70CB`, `70C5`) | 2 |
| Accepted only with `player-exchange` (`7081` to `7084`) | 4 |
| Not handled at all | 123 |
| Incoming message types the official client handles | 421 |
| Of those, used by the agent today | 143 |

- **Accepted does not mean finished.** For example, `750E` always returns an empty consignment list and `747D` an empty guardian matching page.
- **Unhandled requests get no answer.** The server logs a warning and ignores them, so the player stays connected. 111 of the 123 have a paired reply handler in the client. A window that waits for that reply may appear stuck. This has not been tested.
- **These counts are not a to-do total.** Some messages belong to old events or the Item Mall.

These figures replace the ones in the Rust client's gap note of the same date. That scan missed handlers registered a second way. It listed 392 incoming types, and the correct figure is 421.

## How each item is finished

1. Record the official client's action, request bytes and visible result on a local test server.
2. Confirm the request and reply layout in the client by static analysis.
3. Implement the rule, its rejection paths and regression tests.
4. Check the result in the official client, then reconnect and check it again. Use two clients for anything that involves another player.
5. Update the triage document and the tracker.

A window that opens, or a success reply, does not close an item.

## Stage 0. A test setup everyone can repeat

Nothing below can be confirmed without this.

- [ ] Choose a test machine and set up PostgreSQL 16 with the [README steps](../../README.md#2-create-an-empty-development-database). The PC used to write this plan has no Docker or PostgreSQL.
- [ ] Apply all migrations to an empty database. Build and test the whole workspace, including the agent, gateway, shard and persistence crates.
- [ ] Record which PK2 files the server and the official client use. The archives beside the official client differ from the Rust client's packs.
- [ ] Make unhandled requests easy to collect: one log line with the ID in hexadecimal and its length. Never log packet contents, because they can hold credentials.
- [ ] Extend `tools/official_requests.py` past `754F`. It misses 34 request types.
- [ ] Add a GitHub check that builds and runs the tests with a database.

**Done when:** a fresh checkout builds, all enabled tests pass, and the official client enters the world on that server.

## Stage 1. Log in, stay connected, lose nothing

IDs starting with S come from the [server review](../CodeReview/2026-12-23-server-review.md).

- [ ] Run the baseline: login, character creation and deletion, world entry, movement, region crossing, chat, death and revival, logout and its cancellation, reconnect. Repeat from a second machine.
- [ ] Fix crashes and lockouts: S7, S17, S18, S19, S20, S24, S25, S36, S37. Investigate the shard link in S38, and stop the log flood in S39.
- [ ] Fix lost progress: S9, S10, S11, S12, S13. Investigate S14, S15, S16.
- [ ] Close easy abuse before inviting more players: S1, S2, S3, S4, S5, S6, S8b to S8f, S34, S35. S4 needs a migration and a check for duplicate names first.
- [ ] Stop sending the private guild message `BF71` to official clients. The official client has no handler for it, and `AGENTS.md` rules out sending private messages to it.
- [ ] Find the cause of the null read during loading at `0072E1B1`. The gateway currently works around it with a delay of up to 20 seconds.

**Done when:** two official clients can play for an hour, disconnect without warning and return with the same items, gold, level and position.

## Stage 2. Confirm what is already built

This is the cheapest progress, because the code exists. Follow the roadmap order.

- [ ] **Equipment:** wear, repair, Repair All, buyback, paired rings, off-hands and broken equipment bonuses.
- [ ] **Trading:** two official windows, including the reported bow transfer. `player-exchange` is on by default since 2026-12-24, decided by the owner.
- [ ] **Mounts:** observer, region crossing, reconnect and other horses. `riding-horses` is on by default since 2026-12-24, decided by the owner.
- [ ] **Alchemy:** result timing against the yellow bar, saved attributes, then processing, sockets and upgrades.
- [ ] **Combat:** potion timers, skill timing and status effects. Fix S21, S22, S23 and S26.
- [ ] **Unique monsters:** kill announcements are never sent (S27).
- [ ] **Quests:** repeat the audit. 454 of 1,248 are available, 764 need rules, 18 lack a reachable objective and 12 wait on another quest. Fix S28 and S29.
- [ ] **Social:** friends, mail, party leadership, guide flags and appearance in the official windows.
- [ ] **Guild basics:** create, invite, leave, kick, transfer and permissions. Fix S30 to S33.
- [ ] **Messages defined but never sent:** weather `3809`, attendance icon `34E1`, moon event `34F2`, item chest update `355B`, guild matching list `385E`. Find out when the official client expects each one.

**Done when:** each line has a dated official-client result in the tracker.

## Stage 3. Build the missing systems

Each package below can be a separate branch. Packages A to H follow the roadmap order. The names come from nearby window classes and message text, so confirm each layout first.

| Package | Roadmap | Unhandled requests | Depends on |
| --- | ---: | --- | --- |
| A. Pets and transports | 3 | `70C6` `70C7` `7116` `7117` `7420` `7421` `7425` `7427` `7547` `725A` | Stage 2 mounts, pet storage in the database |
| B. Skills, items and free PvP | 5 | `7202` `7203` `7160` `7619` `7516` `34A9` `3585` `7580` `7583` `758A` `758B` `7591` | PvP rules (S5) |
| C. Stalls | 7 | `70B1` `70B2` `70B3` `70B4` `70B5` `70BA` `7461` `7462` `7463` | Stage 2 trading |
| D. Consignment | 7 | `7506` `7507` `7508` `7509` `750A` `750B` `750C` `750D` | New tables, mail or proceeds collection |
| E. Party extras | 8 | `7597` `7598` `7599` `751A` `751C` | Stage 2 social |
| F. Guild systems | 9 | `347F` `7031` `70F6` `70F9` `70FA` `70FB` `70FC` `70FD` `70FF` `7105` `7106` `7107` `7110` `7112` `7113` `7114` `7250` `7251` `7252` `7256` `7258` | Stage 2 guild basics |
| G. Jobs | 10 | `7533` | Package A transports for trade runs |
| H. Academy | 11 | `7470` `7471` `7472` `7473` `7474` `7475` `7476` `7477` `7478` `747A` `747B` `747C` `747E` `7483` | None |
| I. Crafting, renaming, block list | Not listed | `7534` `7538` `7517` `730D` | None |
| J. Fortress, arena, dungeons, events | 12, 13 | `705E` `7539` `7604` `7605` `766A` `7588` `74F6` `7574` `70ED` | Packages E and F |

Suggested split inside the larger packages:

- **A:** pickup pets and their bag, then feeding and revival, then transports, then evolution.
- **B:** skill removal and status display first. Item lock needs a decision on how an email step should work locally.
- **C and D:** build one safe item and gold transfer shared with trading. Test interrupted sales, full bags and both balances after reconnecting.
- **F:** notices and points, then storage, then alliances, then war, voting and crests.

The block list `730D` is small and affects chat, mail and party matching, so it can go early.

**Done when:** every request in the package has a tested success and rejection path and an official-client result.

## Stage 4. Identify the rest

These 30 requests have no confirmed purpose. Identify each by static analysis or by the window that triggers it, then move it to a package or mark it out of scope.

`30C4` `3555` `3567` `703F` `705D` `70C0` `70DB` `715F` `7259` `7450` `7451` `74B2` `74D3` `74DF` `74E0` `74F8` `7501` `7504` `7505` `7519` `751D` `7581` `7586` `759D` `759F` `7602` `766C` `7679` `7680` `7121`

`7121` is known to belong to the F10 Item Mall and stays deferred with S40. Work on both waits for the owner's walkthrough.

Useful leads: `7504` sits near the chat windows, although the triage document lists it as a companion command. `74DF` and `74E0` sit near reputation confirmation windows, `7450` near character selection, and `7581` and `7680` near the auto-hunting macro.

## Decisions needed from the owner

1. Which machine hosts the shared test server, and who has two official clients to test with?
2. Should trading and riding be on by default once they pass Stage 2?
3. What are the PvP rules, and where is PvP allowed? Until then the review suggests blocking player attacks (S5).
4. Which past events and endgame modes in package J are wanted?
5. How should windows for unfinished features behave: stay silent as today, or return a clear refusal?

## How sure this is

- **Observed in code:** the counts, the request list, and what the server accepts or sends.
- **Inferred:** most feature names in Stage 3, and the effect of a missing reply.
- **Not done for this plan:** no server or client was run, and no new tests were run.
- A message handler in the official client does not prove the feature was live in 1.696.
