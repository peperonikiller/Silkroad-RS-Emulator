# Fortress and guild faults from the play test

Claude (RobinNoop) · Handoff · Assigned by the owner, faults with the official 1.696 client in the fortress war (server first). Spawn message of the pulleys, rights of the guild master, the smith's clock, mercenary scrolls.

**Claim:** https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8163898046

**Branch and pull request:** `fix/fortress-playtest`, https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/207

**Matching work in the other repository:** none

**Files and packets:** `crates/silkroad-protocol/src/{spawn,fortress}.rs`, `silkroad-agent/src/{comp,game}/visibility.rs`, `game/mercenaries.rs`, `game/fortress`, `chat/guild.rs`, docs/systems. Packets `3019`, `B05E`, the role in `3101`, `3103`, `30FF`. #204 also changes `spawn.rs` and `visibility.rs`, in other places.

## Changes

| Fault | Cause | Now |
| --- | --- | --- |
| A spawn message never reaches the attackers | The object is a gate pulley (24149, 24150), not the heart. `is_npc_ref` took only type 1.2.2.0, so the whole `3019` was dropped, for every viewer. The pulleys of the other fortresses and the five dungeon stones (42400 to 42404) have the same fault. Heart, towers, gates, barricades, camps and guards do not | Every type 1.2.2 is written as an NPC, as the client reads it (`00D35640`) |
| One bad entry loses the group | `3017` and `3018` went out without `3019` | An entry that cannot be written is left out and logged as an error. The client gets no despawn for it either |
| The master cannot use the rights of the fortress | The client looks only at the role in its own roster row. The master got 0 | Clients get role 1 for the master. The database still stores 0 |
| The smith's clock | The client expects the seconds that are left (`00B0B2C0`), the server sent those that had passed | Seconds left in `B05E 0D` and `0E` |
| Mercenary scrolls refused | The official client refuses them itself and sends nothing (`00C91E6A`) | Cannot be changed on the server. Refusals by the server are logged |

## Not settled

- **Client closes when a player walks back from the gate.** Both times the unseen pulley left the view at that moment. But the client ignores a despawn for an ID that it does not know (`00DD91E0`, `00D35C50`), and a later loss of the same kind did not close it. So the despawn is not the cause. A `3017` and `3018` without `3019` leaves nothing behind in the reader either (`00DD93D0`, `00DD7100`). The cause is open, only the coincidence is certain.
- **Barricade that the attacker does not see.** It was in the list `385F 0F` and in the spawn code, no message failed near it, and it is no pulley. No fault was found on the server.
- **East gate still drawn closed.** The server sends state 1 at the fall (`385F 0B`) and in every spawn. The client also has a still copy of each structure (`009CE590`) that it should hide. Why it stayed is not known.

## Verification

The full local check passed on ccb26d03 (with main 3a6c583f): 1856 tests and 354 tests that need game files or a database, and all play scenarios. Not run: three tests that need another archive or a prepared account, and seven portal test files without their npm packages. In an earlier run on this branch the portal test `local dashboard separates status, admin controls and cross-origin requests` failed once under load. It passed three times alone and in the last run. The new tests for the pulleys, the group, the despawn and the clock failed before the change. Nothing was tried with the official client yet, and nothing with the Rust client.

## Next

No migration. The server has to be restarted with this build. Then with two official clients, in a war for the Bandit fortress:

1. As an attacker walk to the west gate and to the east gate. The pulley behind each must appear. Walk away and back a few times. The client must stay open and the log must have no `VariantConditionMismatch`.
2. Destroy both gates, look at them, walk 60 m away and come back.
3. As the owner put up a barricade, let the attacker come from far away, and hit it.
4. As the guild master of the owner without a given role: employ, upgrade a tower, use a guard scroll and a flag.
5. Order one good at the smith, close the window, open it again. The time must go down from the whole time.
