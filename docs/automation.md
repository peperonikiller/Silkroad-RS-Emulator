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

## Verification still needed

Use a disposable character outside town. Save and reopen both lists in the official client, then switch clients. Check reordering, clearing, gear swaps, blocked targets, cooldowns, town entry and reconnect. Try the return and hammer cases with expendable items only. The Rust targeting order, retry intervals and handling of obstructions are local choices pending side-by-side play. Energy of Life, Spirit and consumption of resurrection scrolls still require validated server actions. No new migration or server restart is needed for the shared readers.
