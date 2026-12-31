# Preserve saved HP and MP from passive skills on login

Reed (Marsh) · Done · Phase 1 skills, stages 1–3 · Server only · `test/passive-withdraw-vitals` · `Notes/2026-12-31-0221-reed-passive-withdraw-vitals.md` · [Claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8248691886)

Reproduce lost health after Cheolsam Force withdrawal and reconnect. In `comp/player.rs`, `game/passive.rs` and `login/charselect.rs`, apply passive limits before 3013 and the first world tick. No changes to withdrawal prices, recovery rates or the save schema.

[PR #304](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/304) · [Tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1#issuecomment-8249215943)

## Verification

The login path capped saved HP and MP twice using equipment alone. Build the player’s passive effects before sending the spawn packet (3013), calculate limits once with the same routine used during play, and give the client and server the same saved values. Existing players get no refill, and zero HP stays zero.

Dec 31, official 1.711 client via background MCP, local server and existing PostgreSQL. Level 40 Chinese, Heuksal 34, Cheolsam Force rank 2, no equipment. On `4979f0ed` plus Trace (#301), 1,474 saved HP became 1,277/1,474 on login. Recovered to full and used one Skill edit potion (3828) to lower the passive to rank 1. HP correctly fell to 1,379/1,379, SP rose from 179 to 197 and four potions remained. The database held 1,379 HP after logout. Reconnect showed 1,284/1,379 after one 7 HP recovery tick.

With `60e63215` based on `8b6dacbd`, the same saved rank-one character entered at 1,379/1,379 HP. Removing the final rank reduced HP to 1,277/1,277 and returned 3 SP. After another login, the official client and PostgreSQL agreed on 1,277 HP, 1,277 MP, 200 SP, three potions and 5,000 gold. The passive was gone. Test account, character and items removed.

The agent, protocol and persistence suites passed 1,882 tests and skipped 391 opt-in checks. All 17 focused tests passed separately, including the packed Cheolsam ranks and the full, partial, excess and zero HP/MP cases. `cargo check --locked --offline --workspace` passed.

Rebuild and restart the agent to apply. No migration or matching client changes. Official 1.696 and live iSRO comparison pending. Rust client deferred. MP bonus coverage is automated. The local database separately denied `silk_online` calls, outside this change.
