# Auto-Skills and Auto-Hunt

The game agent already accepts the two sections from iSRO 1.696. The Rust client uses the same packets. The agent persists options per character and validates individual combat, movement, pickup, equipment and inventory requests. The client chooses what to request next. Logging out ends the run.

## Contract

- On entry, `0x3555` contains the availability mask and the saved sections. Only the Auto-Potion switch survives reentry. A missing section is a fresh configuration.
- `0x7554` action 1 saves settings. Section 1 uses version 2 and a sequence of tagged edits. Tags 0, 1 and 2 select the attack weapon, shield and skill list. Tags 3, 4 and 5 select their buff counterparts. Weapons and shields refer to bag slots, with 255 for no assignment. Each list has a little-endian byte length followed by ordered pairs of one slot byte and a little-endian 32-bit skill ID. Clearing a list sends a one-byte payload of zero. Omitted tags retain their old values.
- Section 2 uses version 2, one header option and 12 bytes of settings. Preserve fields that the UI does not edit. The login snapshot uses a length in place of the request header option.
- `0x7554` action 0 switches a section on or off. Wait for the corresponding `0xB554` success before starting. The agent rejects new runs in town and can send its own off response on arrival. A failed save leaves the old configuration in force. The client sends no private opcodes for hunting.

## Local evidence

Static inspection of the 1.696 executable and the local macro configuration resources identified the save path at `006EBD30` and hunting readers at `00ECA2A0` and `00ECA530`. Existing saved sections confirmed the ordered list format. The byte offsets below start at the first byte of the 12-byte payload.

| Offset | Meaning | Observation |
| --- | --- | --- |
| 0 | Radius | In place, 30, 50, 70 or 100 m at `006E5A80` |
| 1, 9 | Preserved fields | Offset 1 also supplies the request header |
| 2 | Berserk | All, champion and above, giant and above, unique |
| 3, 11 | Energy of Life, Spirit | Saved only in Rust |
| 4 | Death | Scroll, town or wait at `006DC070`. Without a scroll, `006E5CA0` calls `006E3BD0` for town rebirth. |
| 5 | Return timer | Hours multiplied by 3,600,000 at `006DCF60`. Zero disables the timer. |
| 6 | Return with low potions | `006E1F30` requires a matching stack and a combined count below 11. |
| 7 | Broken gear | Hammer or return. A missing hammer falls back to a Return Scroll at `006E5B30`. |
| 8, 10 | Pickup and pillar exclusion | Follow the options on the hunting page. |

## Skill lists on world entry

The character stores one learned rank per skill group. On login and return to the world, the agent sends just that rank in the acquired list. Linked combo hits and revival effects are internal actions. Previously, a level 9 skill could contribute nine separate entries before counting linked hits.

For the same snapshot, skill hotkeys and both Auto-Skills lists resolve earlier ranks to the current learned ID. Attack and buff lists keep their own slot numbers, order and gear assignments. If earlier ranks map to the same skill, the first valid entry wins. Unlearned entries, extra hits and conflicting slots are omitted from the displayed lists. The agent leaves the database row untouched until a successful save. The usual tagged updates still preserve omitted fields.

To check occupied slots in 1.696, use a disposable Chinese character with Heuksal group 196 learned to rank 9 and four saved attack slots containing other skills. Reconnect, open SRO Macro → Auto-Skills → Configure Attack Skills, then drag Wolf Bite Spear Lv 9 (ID 708, 94 MP) over the first occupied slot. Check that the client stays open, save, reopen and reconnect. Compare the visible list and stored skill IDs. Repeat with an empty target slot and with Cancel.

## Pace

The gap between two targets or two items has a part of the server and a part of the client. Neither changes cooldowns, cast times or the attack speed.

`pickup-delay-ms` under `[game]` is how long a character stands still for one pickup, 550 by default. The server keeps it between 100 and 1000. The pickup animation of the 1.696 client (`chinaman_pickup.ban` and `chinawoman_pickup.ban`) lasts 533 ms, and 550 is that length rounded up, a local choice. Before, the server held the character for a fixed 1000 ms, which was a guess too. Requests that arrive during the hold replace each other and the last one runs afterwards, so a flood of requests picks up nothing extra. One request is one attempt. Only a bag that is busy with a save, a trade or a stall is tried again after the hold.

`packed_pace_of_ten_drops_and_three_monsters` in `game/pace_tests.rs` sends requests through the real systems in steps of 10 ms and prints these numbers. The client in the test has no delay of its own and there is no network.

| Case | Before | After |
| --- | --- | --- |
| Ten items or gold piles within reach | 10.1 s | 5.6 s |
| Ten drops, 1 m apart | 11.0 s | 6.5 s |
| Ten drops, 3 m apart | 14.6 s | 10.1 s |
| Within reach, asked for once a second like the official macro | 10.1 s | 9.6 s |
| 1 m apart, once a second | 11.0 s | 9.8 s |
| 3 m apart, once a second | 14.6 s | 11.5 s |
| Three monsters in a row, 3 m apart, one blow each with a sword | 0.2, 1.4 and 2.6 s | The same. One swing takes 1.2 s in the game data |

The server adds nothing between two monsters. A request for the next one is queued and starts as soon as the swing of the last one is over, which has to stay. A drop appears within two frames of the death.

The rest is in the macro of `sro_client.exe`, found by static inspection. A server cannot change it.

| Wait | Where | Length |
| --- | --- | --- |
| Before the first item, on each change to picking up | `006DF920` | 1500 ms |
| Between two pickup requests | `006DF920` | 1000 ms |
| Between two searches for a target | `006DC4E0` | 1000 ms |
| After a skill | `006DE280` | Its preparation, cast and duration, at least 500 ms |
| Without any progress, before it gives up on a target | `006DDB40` | 10 s |

The macro lets go of a dead monster by itself (`006DB870`), so the five seconds that a corpse lies there cost nothing. With the old hold a walk to the next item came on top of the 1000 ms, now it mostly fits inside. For items within reach the official macro stays at about one per second.

## Verification still needed

Use a disposable character outside town. Save and reopen both lists in the official client, then switch clients. Check reordering, clearing, gear swaps, blocked targets, cooldowns, town entry and reconnect. Try the return and hammer cases with expendable items only. The Rust targeting order, retry intervals and handling of obstructions are local choices pending side-by-side play. Energy of Life, Spirit and consumption of resurrection scrolls still require validated server actions. No new migration or server restart is needed for the shared readers.
