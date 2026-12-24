# Riding horses in the 1.696 agent

Roadmap priority 3. The agent's `riding-horses` feature is on by default. `--no-default-features` builds an agent without it. Use an isolated shard for tests. The Rust client's main branch includes [vehicle rendering and controls](https://github.com/peperonikiller/Silkroad-Rust-Client#riding-horses).

## Evidence

The local REA image identification matches [the request review](official-request-triage.md). A read-only Ghidra pass on the 1.696 executable identified these fields. Addresses are virtual addresses.

| Operation | Code sites | Observed format |
| --- | --- | --- |
| Mount state | 00AC7440 calls 00D47EC0, reply 00DD4C60 | 70CB has a flag and vehicle ID. B0CB success has a rider ID, flag and vehicle ID. Failure has a 16-bit reason. |
| Companion movement | 00D89590, 00D87AB0 and 00D998C0 | 70C5 has the vehicle ID, operation and action-specific data. Operation 1 uses direction or surface coordinates. B0C5 reads status and operation, then a reason on failure and the vehicle ID. It reads the vehicle ID even when the reason is zero. |
| Owner information | 00DD4840 to 00AD2FE0, 00D8D260 and 00754ED0 | 30C8 has two IDs, two 32-bit quantities and an inventory size. Only size zero is supported. |
| Removal | 00DD3CD0 | 30C9 takes a vehicle ID and operation 1. |
| World spawn | 00DD91C0, 00DDD140, vehicle table 0144F6A0, 009D1E90, 009D27D0, 009D26C0 | Subtype 1 uses position, movement, entity state, interaction options and a spawn event. The rider link is separate. |

The server checks the actual slot, item code, type, level and vehicle data before consuming a scroll. It uses the player's path and visibility set, the horse's movement speed and a temporary world ID. The current design dismisses the horse on dismount, death or session end. No transport inventory, cargo, feeding, pet AI or database changes are included.

| Riding scroll | Item IDs | Horse | Minimum level |
| --- | --- | --- | --- |
| Red | 2137, 39012 | 2191 | 10 |
| Shadow | 2138, 39013 | 2192 | 30 |
| Dragon | 2139, 39014 | 2193 | 45 |
| Ironclad | 3909, 39015 | 3918 | 60 |
| Silverclad | 3910 | 3919 | 75 |
| Goldclad | 3911 | 3920 | 90 |

The 1.696 stable sells Ironclad at zero-based slot 3 on its first tab. A level 110 character bought item 3909 but could not summon it with the original three-scroll list. The saved item was still present. The local Data archive contains the Ironclad resource and the shared armored rig. Individual Silverclad and Goldclad wrappers are absent from this pack and those two scrolls are absent from the standard stable. Their official rendering remains unverified.

## Verification

Run `cargo test --locked -p silkroad-protocol mounts` and `cargo test --locked -p silkroad-agent --bins`. With the local Media path set in `SILKROAD_MEDIA_PK2`, add `riding_scroll_consumption -- --ignored` to the latter command for the pack test. It checks under-level use, one scroll consumed, duplicate use, foreign commands, model, HP and speed. The isolated agent has also passed startup and shutdown with both trading and mounts enabled.

### Official 1.696 playtest

With the shop fix in `77d49cc` and agent `2a71769` running with both trading and riding, the tester reconnected and used the Ironclad scroll while stationary. The 704C type bytes were `30 0C 03 02` in hex. The server spawned model 3918 with 8,875 HP, accepted 15 mounted movement commands and handled 70CB for the same vehicle. The tester confirmed riding and dismount on screen. The saved quantity went from one to zero. No database migration was required.

Still to check live are post-use reconnect, a second player's view, a region crossing, other tiers, exact speed and HP display. For the low-level boundary, try the Red Horse at levels 9 and 10 on a disposable character.
