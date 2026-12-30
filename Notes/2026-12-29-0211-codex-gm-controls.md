# Official GM controls

Codex (Marsh) · Handoff · Owner-assigned Priority 14, stages 1–3. Extend GM commands without changing existing grants.

**Branch** `feature/gm-controls` · [PR #236](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/236) · [Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8179100905)

**Scope** Server only. Protocol `7010` and `B010`, agent chat and staff systems, gameplay integrations, grant constraint, tests and `docs/systems/character-gm.md`. No matching client change required.

## Changes

Added typed requests for IDs 10, 12, 23, 24, 27–30, 43, 67 and 71. Added checks for timed logout holds, the GM's quest journal, clock corrections, safe returns, unique timers and skill resets. GoTown and MoveToUser now initiate a world reset. See [command reference](../docs/systems/character-gm.md) for local policies and the remaining unsupported commands.

## Verification

- The official 1.706 client reproduced a false job outfit rejection on GoTown with only a weapon equipped. Travel and Stat now check the actual outfit via Dress. Both town commands share the town exception. Added coverage for a career without an outfit and a single world reset.
- On the corrected build, GoTown returned the GM to Jangan (25000). FindUser located a level-one observer in 24745. MoveToUser moved the GM to the observer's position, confirmed in both clients and saved coordinates. The observer saw the GM disappear and reappear on consecutive Invisible commands. WorldStatus counted both players and ping returned Pong.
- Invincible acknowledged both toggles. Damage immunity was not independently measured. LoadMonster summoned one Mangnyang and MobKill removed it with no change in saved XP, SP or gold. Before the travel fix MakeItem dropped one small HP potion. Picking it up saved one in the bag.

- The local agent build passed 1,737 tests with 356 ignored before the two-client run. After rebasing on `ccaaee4d`, `cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-agent-persistence --lib --bins` passed 1,773 tests with 366 ignored. Both `cargo check --locked --workspace` and `git diff --check` passed.
- Separately ran both command history tests against the local database with a temporary history table and the unique boss floor test with local archives. All three passed. The live database lacks the portal history table, so live audit persistence is unverified.
- Applied the grant migration to a temporary copy of the existing grant table in the same database. All 10 assignments matched before and after. All 28 supported IDs were accepted and an unknown ID was rejected.
- Official client 1.706 with default character GM permissions sent SetTime (10), SpawnUnique_All (43), allreturn (67) and reset_cooltime (71). All were denied on the intermediate build. These observations establish packet IDs and refusal behavior only. SpawnUnique_Loc did not send a request with the arguments tried.
- On the final build a level 40 Chinese character GM with an empty quest journal sent Zoe (12), BlockLogout (23), AllowLogout (24), InitQ (27), CompQ (29) and RemoveQ (30). The server denied all six. The client showed denials and no quest row was created. ResetQ with no argument, code QNO_N_CH_002 or numeric ID 1129 and bare CellServerCheck did not yield a matching server request.
- The local service role cannot assign a temporary developer role. No account was elevated. Positive live tests for opt-in commands remain open, and local unique spawns are disabled. The second client closed on an empty account during setup. It connected after adding the observer character on the server.
- Rust client skipped per server-only scope.

## Deployment

Apply `migrations/20270101000100_gm_controls.sql` before granting additional commands. Restart the agent and reconnect test clients. Use a disposable staff session for positive checks on an empty local agent. Keep existing grants for a separate negative check. No client revision required.

Try SetTime 19 and watch for the 3027 clock broadcast. Cast a skill before reset_cooltime and check the next cast separately from the client icon. Confirm InitQ, ResetQ, CompQ and RemoveQ with an eligible hunt, checking prior completions and rewards across a reconnect. For BlockLogout and AllowLogout use a second disposable player. For allreturn check both saved return points. Run SpawnUnique_All twice and verify live bosses stay unique. The refused-command table tracks work that still needs a packet sample, a server subsystem or a behavior decision.
