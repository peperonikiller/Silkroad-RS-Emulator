# GuildTest world entry, official client 1.696

Verified locally on December 20, 2026. The official executable and saved character records required no edits.

## Failure and evidence

The 14-35-04 GuildTest minidump records an access violation reading address 0x58 at 0x00C4952C. The exception runs through the character-loading completion handler (0x34A6). The skill interface reads a missing skill reference while building its tabs. The server logs a connection reset a second later. Older dumps have other fault addresses and are outside this diagnosis.

REA identified the local executable as x86 PE with SHA-256 52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34. The full Ghidra import and auto-analysis exceeded the initial deadline. Targeted Ghidra decompilation and instruction inspection verified these reads.

| Official address | Observation |
| --- | --- |
| 0x009F6A12 | The character reader calls the inventory item reader before rebuilding Skills. |
| 0x010627A6–0x01062859 | The item reader consumes a two-byte count and an extra one-byte field for both stone subtypes. |
| 0x00741E80 | The type check distinguishes category 3, subtype 11. The caller checks the final subtype for 1 or 2. |
| 0x009F7354, 0x00C4952C | The skill window is built after inventory parsing. |

## Wire format and fix

GuildTest had item 6907 in slot 37, an attribute stone with TypeID (3,3,11,2). The old server sent only the count, so the official reader consumed the next inventory header byte. The shared v657 item serializer now includes the trailing byte for both stone types. The server writes zero because it does not store a separate assimilation value. The Rust reader accepts nonzero values. Materials such as item 7101 (3,3,11,4) still use a plain count. The item classification comes from each side's Media archive.

## Verification

- The shared protocol suite passed 54 tests. The regression test checks both stone subtypes, a material and a potion, including the exact remaining bytes after decoding.
- Both Rust builds compiled. The optimized NVIDIA suite passed 125 tests.
- The official client entered Grassland as GuildTest with the stone retained. The player confirmed Skills opens. The agent recorded skill 951 draw, 230 arrows remaining, 452 lethal damage and recovery. See logs/agent-stone.err under the workspace root.
- A separate unhandled 0x70DE request arrived after loading. Its sending sites include mail UI paths. Its full contract remains unverified. No guessed reply was added.
