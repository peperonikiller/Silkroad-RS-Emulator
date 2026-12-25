# Faults found on a full local server

Claude Code · Handoff · Assigned by RobinNoop. Set up PostgreSQL and all four services on one PC and fix what stops or breaks there.

**Branch and pull request:** `fix/local-server-start`

**Matching work in the other repository:** none. No packet layout changed.

**Files and packets:** `silkroad-agent/src/game/{party.rs,exchange/control.rs}`, `crates/silkroad-loot`, `silkroad-agent/src/{main.rs,config.rs,agent/goal.rs,world/spawning.rs}`, `silkroad-gateway/src/config.rs`, `configs/cluster/region_bind_assoc.toml`, `tools/recovery`, `tools/smc/supervisor.mjs`, `silkroad-agent/examples/recovery_probe.rs`

## Changes

- A loot rate of 2 or more stopped the agent from starting. The output limit of a drop plan now uses the rate up to 1.
- `Thief Village` and `SURVIVAL_COLOSSEUM` were missing from `region_bind_assoc.toml`, so their regions never loaded. Both are listed now.
- `PGPORT` was ignored by the agent and the gateway, although the start script and the control panel set it. It counts when the config has no port.
- A monster behind a corner gave up the chase. It walked to a point just before the player, which can lie inside the wall. It now walks to the player until the way is clear.
- The control panel tries a connection when Windows does not list a listener.
- `Test-Recovery1696.ps1` lacked the cluster secret and the database port and needed PowerShell 7. It runs on Windows PowerShell 5.1 again. Its probe follows the present behaviour: a listing alone forms no party, the return scroll resets the world, a new sign-in closes the old session, NPCs greet without a quest, and attacks in town are refused.
- The client's position file repeats some instance NPCs (33345 and 33346) on one spot, and each copy was spawned. The agent now places one. The doubled trade merchants were fixed separately in #44.
- The agent often panicked at the very end of a stop, after all saves, and hung once. The web task could be the last owner of the runtime and drop it on its own thread. The agent now exits once the saves are confirmed. This is the panic the note of #48 asks about.
- Trades were refused beyond 10 metres, a local guess. The official client asks whomever it has selected, and two players 14 metres apart could not trade. The range is now that of a selection. Sent and refused trade invitations are logged.
- Party invitations are logged when they are sent, and with the reason when they are refused.

## Verification

PostgreSQL 16.14, main at 058d36e merged in, all migrations through `20261229000030` applied. 978 regular and 122 opt-in tests passed, including all database tests and those on the real PK2 archives. The recovery script passed in all nine modes: main, `-Closed`, `-Party -Attendance -PartyLoot`, `-Proximity`, `-Macro`, `-Quests`, `-Quests -Closed`, `-QuestItems` and `-MonsterSync`. The chase test failed in about 1 of 4 runs before and passed 299 of 300 after.

The official 1.696 client reaches the login screen against this server, two at once, each connected to the gateway and the ping responder. It starts only while the mutexes `Silkroad Online Launcher` and `Ready` exist, otherwise it asks for Silkroad.exe. A second one needs a different name for the mutex `Global\Silkroad Client GSRO`, changed in a local copy. Two players logged in with it. Confirmed by them: town, NPCs and the other player look right, joining through the party list works. A shop purchase, logout and relogin worked in the server's records. A direct party invitation between them failed at first, because the client got no answer for a selected player. I found and fixed that here too, and dropped my copy for the equal one of #48. The invitation then worked in both official clients. That test ran with my copy, whose `B045` bytes are the same. Leaving the party works, and NPCs open afterwards. A trade within 10 metres completed, and both characters kept the result after a relogin. The 50 metre range has not been tried in the client yet. The Rust client did not run.

## Next

- Try a trade beyond 10 metres and guild invitations with two official clients, then follow the lists in `docs/systems/`, first the job shops of #44.
- About 1 chase in 200 still ends when a step clips a wall corner. The monster walks home and can attack again.
- No migration. Restart the agent and the gateway.
