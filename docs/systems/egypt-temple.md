# Egypt temple points

Not built, so there is no switch. `74DF` and `74E0` are not handled, and the server never sets the NPC menu bit `3C` that leads to them.

## Messages

| ID | Direction | Layout | Evidence | Client address |
| --- | --- | --- | --- | --- |
| `74DF` | Request | u8 0 and u32 NPC, or u8 1 | Read | `00D47CD0`, `00A80E70` |
| `B4DF` | Reply | u8 0 and two groups: u8 side, four u8 of a first time, four u8 of a second time (month, day, hour, minute), u32, u32 points. Or u8 1 and u8, where 1 shows text `1C26` | Read | `00E05240` |
| `74E0` | Request | empty | Read | `00D47C30` |
| `B4E0` | Reply | Two groups of u32, u32 | Read | `00E051B0` |
| `34E1` | Push | u8 1 shows and 0 hides the point icon | Read | `00E05450`, `0088EF90` |

The layouts are complete. The meaning is not: the client shows the points of two unions and two times for each.

## What is missing

- What earns a point, for whom, and how many. The texts belong to a war between the job unions around the temple.
- When a period starts and ends, and what the two times announce.
- Sphinx, Sekhmet, Nephthys, Horus and Osiris (32752 to 32766) are no field bosses. Their regions belong to `Pharaoh_Novice`, `Expert` and `Master`, and `gameworlddata` makes these instance worlds behind gate 164. See [Pharaoh's Tomb](pharaoh-tomb.md).
- Quests 552 to 557 need the gods of the shrines. No gate leads to the shrines, and Haroeris (26681) has no place in the data.
- What points buy or allow. No request that spends them was found.

Sending zeros would show a contest that nobody can take part in. The requests therefore stay unhandled. The owner has to decide first whether job unions may fight there at all.

## Test with the official client

There is nothing to test. The temple NPCs must not show the entry for temple points.
