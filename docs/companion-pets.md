# Monkey and Grey Wolf

Both scrolls belong to the companion system. Its rules, messages and test plan are in [systems/companions.md](systems/companions.md).

| Pet | Scroll | Model | Kind |
| --- | --- | --- | --- |
| Monkey | 7489 | 7493 `COS_P_MYOWON` | Pickup pet |
| Grey Wolf | 7488 | 6106 `COS_P_WOLF_001`, first skill 3824 | Attack pet |

Client addresses found for these two:

| Address | Purpose |
| --- | --- |
| `00888357` | Writes the use of an item: slot and packed type |
| `00754ED0` | Reads `30C8`. The kind of the companion decides which fields follow |
| `009D27D0`, `009D2C25` | Read the spawn in `3015`. Only an attack pet has the state byte |
| `00AC7D4E` | The dismiss button. It sends `7116` |
