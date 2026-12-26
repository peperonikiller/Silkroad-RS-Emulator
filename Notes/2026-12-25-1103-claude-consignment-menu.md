# Consignment entry in the NPC menu

Claude · Handoff · Playtest fault. The consignment merchant offers the market again, the own list survives the loading screen, and items can be registered right after a sign-in. Confirmed with the official client

**Branch and pull request:** `fix/consignment-menu`, [draft PR 77](https://github.com/peperonikiller/Silkroad-RS-Emulator/pull/77). Claim: [contributor board](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8071070311)

**Matching work in the other repository:** none

**Files and packets:** `game/consignment`, `game/join.rs`, `game/recovery.rs`, `login/charselect.rs`, `input/system.rs`, `silkroad-protocol` (one constant and tests), `examples/recovery_probe.rs`, `tools/recovery/Test-Recovery1696.ps1`. Packets B045, 7046, B046, 750E, the position of 3020, and 350E as a new outgoing packet

## Changes

- **Menu entry.** NPC `33343` (Jangan and two other towns) gets menu bit 0x21 while `consignment` is on. The mask was 5 and is now `0x200000005`. The client turns the bit into the entry, sends `7046` with option 0x21 and opens the window on `B046` with the same option. The addresses are in [consignment.md](../docs/systems/consignment.md).
- **Own list.** The client asks for its list (`750E`) once per loading screen, right after `34C6`. The server dropped it for a player who was still loading, travelling or dead. It now waits until the player is ready. Without the list a seller could not see or settle old sales.
- **Registering after a sign-in.** The item went back to the bag and nothing was sent. The register page copies the player's own ID when it is created, one frame after `34A6`. The server sent that ID (`3020`) only after `34C6`, so the page held 0 or an old ID. `3020` now follows `34A6` directly, at sign-in and on every arrival. It is no longer sent after `34C6`. An ID that stays the same per character would not help a freshly started client.
- **Shown deposit.** The client showed a deposit of 0 because its percentages come from `350E`, which the server never sent. It now goes out before the answer to `750E`, with the 1 percent that the server takes. This is a different packet from the one that sets the player's ID.
- **Amount after a purchase.** The client reads its gold while it handles `B50A`, and the server sent the gold afterwards. The gold now goes first.
- **Remaining time.** No change. The end time is right. The client compares it with its own clock, which it reads as local time from the UTC time in `3013`. In New York that gives 9,960 minutes instead of 10,080.
- **Search by a part of a name.** No change. The client compares whole names itself and sends nothing for a part. It offers matching names below the field.
- **Requests.** The writers of 7506 to 750D were compared with the server types again: same fields and sizes. The server does not ask for a selected NPC, only for one nearby.

Everything about the client is read from its code. That `34C6` and `750E` arrive in one tick is inferred.

## Verification

- New tests cover the menu of the market NPC and of another NPC, the option with the wrong NPC, out of range and with the market off, a request with the NPC still selected, the waiting list and the exact bytes of B045, 7046 and B046. The three tests that depend on the change fail without it.
- New scenario `Test-Recovery1696.ps1 -Market` (real server, scratch database) passes: `34C6` and `750E` back to back, menu, option, register, new login, take back, search, close. Gold, item and listing are checked in the database. Buying and settling are not part of it.
- `-Closed` passes. Its first run stopped on a timeout of the control panel while other builds were running, before the agent started.
- `cargo check --locked --workspace` passes. Agent 702 passed and 116 skipped by default, protocol 173, persistence 12.
- `3020`: every login and arrival in the recovery scenarios now requires it directly behind `34A6`, with the right ID. This fails on the old order. The default run (gate, scroll, revival), `-ReturnItems`, `-Closed`, `-Proximity` and `-Market` pass. `-CityTravel` could not run, because its route file is outside the repository and missing here.
- Full run on `d9fa0da`: 1,023 regular tests, 125 opt-in tests with PostgreSQL and the client data, 19 control panel tests and 11 scenarios pass.
- Official client, two clients: registering right after a fresh start and after a new sign-in, the shown deposit, the amount after two purchases, taking back, an offline sale. One gate, one return scroll and one revival arrive correctly, and registering works after the revival. After a death during the own attack the first click only sends 7074 Stop, as it does when walking away from a fight alive. Rust client: not run. Its code reads `3020` in any state.

## Next

Nothing open here. The steps for a repeat are in [consignment.md](../docs/systems/consignment.md). The agent needs a restart. No new migration.
