# Faults found with two official clients

Claude · Handoff · Eleven faults that a tester found with two iSRO 1.696 clients: recovery, return scrolls, party leader, join requests, walls outdoors, guild names and grades, gate prices, letters and alchemy texts.

**Branch and pull request:** `fix/live-findings`, not pushed yet

**Matching work in the other repository:** none yet. See "Rust client" below

**Files and packets:** [claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8062498037). 3057, 30BF, 3013, 3040, 3100, 3864 type 9, 706D, B023, the guild member list, mail lists

## Changes

| Seen in the client | Cause | Page |
| --- | --- | --- |
| HP and MP never came back alone | The server had no such rule | [Natural recovery](../docs/systems/natural-recovery.md) |
| A Return Scroll was used up and cancelled in a fight | The swing that was still running counted as a new action | [Inventory and travel](../docs/inventory-travel-1696.md) |
| The new party leader had no Banish button | 3013 carried the account number as the own ID | [Party proximity](../docs/systems/party-proximity.md) |
| The guild was empty in the join request | One byte of 706D was always 4, and only 0 shows the guild | [Party proximity](../docs/systems/party-proximity.md) |
| A run by direction went through walls on the server, and later stopped 4.8 m behind the client at a house | No wall check for players outdoors. Objects were turned by their yaw the wrong way round, which also moved their floors. Objects without a collision flag in the map were skipped, which the client does not do. The correction then put characters inside the wall, where they stayed | [Walls outdoors](../docs/systems/walls-outdoors.md) |
| The own name plate kept the guild after a kick | 3100 went to others only | [Guild extras](../docs/systems/guild-extras.md) |
| A member had the grade Master | The list knows the grades 0, 5 and 10, the server sent 1 | [Guild extras](../docs/systems/guild-extras.md) |
| A gate showed 0 gold and took 5000 | The client shows no fare up to level 72 | [NPCs](../docs/npc-1696.md) |
| Letters read "0 Minutes" | The dates are packed, the server sent seconds and 0 | [Mail](../docs/personal-mail-1696.md) |
| Alchemy printed "-1 pieces gained" | The rest of a stack was sent as a gained item. The same for quest items, shop tokens and used tickets | [Alchemy](../docs/alchemy.md) |
| Many riding scrolls were refused without a text | The server knew six horses only. Mule and camels stay refused, now with a text, because the client has no model for them | [Riding](../docs/riding-horses.md) |

No migration. The agent needs a restart.

## Verification

- Each fix has a test that failed on the old code. The walls also have tests with the data of the client.
- `cargo check --locked --workspace` passed. After the last change to the walls: 125 agent tests on movement, pets, riding and caves and 24 navmesh tests. Before it: 254 agent tests on items, quests, shops and guilds, and 173 protocol tests.
- With Media.pk2 and Data.pk2 all 75 tests that need only the archives passed. The 50 others stop at once without `SILKROAD_TEST_DATABASE_URL` or a local `configs/agent_server.toml`, so no test with a database ran.
- `tools/Test-Recovery1696.ps1` passed on a scratch server: default, `-MonsterSync`, `-Closed` and `-ReturnItems`. `-Party -Attendance -PartyLoot` passed before the last changes.
- **Official client:** a tester confirmed recovery, the leader, the Return Scroll in the own attack and gate prices. At three house walls in Jangan the clients and the server stopped together. The platform at the ferry, the way out of a wall and the other rows are not checked yet. **Rust client:** not run.

## Steps with two official clients (A and B)

1. A loses HP and MP, waits 10 seconds, then sits. Both bars rise every 5 seconds, four times as fast while sitting. B sees it.
2. A attacks a monster and uses a Return Scroll. The countdown runs to the end.
3. A leads a party with B and appoints B. B has the Banish and Appoint buttons and both work. B picks up an own drop.
4. A guild member asks to join over party matching. The window of the leader shows the guild.
5. A clicks above the horizon towards the wall at 6542,977 in Jangan, and from 6538,975 to the north. A stops at 6535,983, B sees A there, and A stands there after a new login. A character saved at 6534,987 is put beside the wall by the first click and can walk. Repeat riding, over a bridge and up stairs. At the Jangan ferry, a click above the horizon from 5047,1108 ends at the rim at 5037,1132, and up the steps at the tower at 5018,1140.
6. The master expels B, and later disbands. The guild name above B's own head goes at once.
7. The master stays online while a member signs in. The list reads Member.
8. Up to level 72 the gate from Jangan to Donwhang takes nothing. Above that it takes the fare in the list.
9. A sends B a letter. It shows days left in green, and the right arrival time.
10. A uses alchemy with a stack of elixirs. No "-1 pieces gained", and the stack shows one less. The same when a quest takes a part of a stack and when a shop takes tokens.
11. A rides an Ostrich or Pegasus scroll. B sees the same animal. A mule or camel scroll reads "The selected item is unusable." and stays.

## Rust client

- It reads `3040` only as a pet scroll. It has to read flag `0002` with an amount, or its count of a stack stays old after alchemy.
- It reads the own ID from `3013`, which is now the unique ID.

## Next

- The recovery scenarios of `tools/Test-Recovery1696.ps1` now accept what natural recovery can give in the time, in whole steps, and nothing else.
- `feature/job-trading-1696` merges without a conflict (`git merge-tree`). The merged tree was not compiled.
- Repeat each row above with two official clients. The pages list the steps.
- Commit b3fb72c alone never sends the new amounts: the registry has one encoder for each opcode. The commit "Send 3040 through one packet type" is needed with it.
- Silverclad and Goldclad (3910, 3911) have no model in Data.pk2 either. The server still accepts them, as before.
- `fix/world-gates-uniques` rewrites the gate travel. After a merge both the check and the charge must use `TeleportLink::fare`.
