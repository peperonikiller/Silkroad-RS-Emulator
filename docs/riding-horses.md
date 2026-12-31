# Riding horses in the 1.696 agent

Roadmap priority 3. The agent's `riding-horses` feature is on by default. `--no-default-features` builds an agent without it. Use an isolated shard for tests. The Rust client's main branch includes [vehicle rendering and controls](https://github.com/peperonikiller/Silkroad-Rust-Client#riding-horses).

## Evidence

The local REA image identification matches [the request review](official-request-triage.md). A read-only Ghidra pass on the 1.696 executable identified these fields. Addresses are virtual addresses.

| Operation | Code sites | Observed format |
| --- | --- | --- |
| Mount state | 00AC7440 calls 00D47EC0, reply 00DD4C60 | 70CB has a flag and vehicle ID. B0CB success has a rider ID, flag and vehicle ID. Failure has a 16-bit reason. |
| Companion movement | 00D89590, 00D87AB0 and 00D998C0 | 70C5 has the vehicle ID, operation and action-specific data. Operation 1 uses direction or surface coordinates. B0C5 reads status and operation, then a reason on failure and the vehicle ID. It reads the vehicle ID even when the reason is zero. |
| Stop and turn | 00D89883 and 00D89AC9 | 70C5 operations 3 and 4 take a u16 heading. The unmounted paths use 7023 and 7024. Only the live rider controls the mount. Turning requires idle state. Observers get B021 for the vehicle. |
| Pet charm | 0087B89A, 00DD9CFF | 70C5 operation 0B has no payload. The inferred broadcast is 3091 with the pet ID and action 1. The sender and reader select the same three pet types at 00754CF0 and 00754C80. The latter plays animation 0D/00 on that action. Confirm on two clients. |
| Owner information | 00DD4840 to 00AD2FE0, 00D8D260 and 00754ED0 | 30C8 has two IDs, two 32-bit quantities and an inventory size. Only size zero is supported. |
| Removal | 00DD3CD0 | 30C9 takes a vehicle ID and operation 1. |
| World spawn | 00DD91C0, 00DDD140, vehicle table 0144F6A0, 009D1E90, 009D27D0, 009D26C0 | Subtype 1 uses position, movement, entity state, interaction options and a spawn event. The rider link is separate. |

The server checks the actual slot, item code, type, level and vehicle data before consuming a scroll. It uses the player's path and visibility set, the horse's movement speed and a temporary world ID. For 20 seconds after the last blow that the player gave or took the scroll is refused with 1878 and kept (00CDECCF, "Cannot summon a vehicle or a pet to move or transport for 20 seconds after the end of combat."). The current design dismisses the horse on dismount, death or session end. No transport inventory, cargo, feeding, pet AI or database changes are included.

| Riding scroll | Item IDs | Horse | Minimum level |
| --- | --- | --- | --- |
| Red | 2137, 39012 | 2191 | 10 |
| Shadow | 2138, 39013 | 2192 | 30 |
| Dragon | 2139, 39014 | 2193 | 45 |
| Ironclad | 3909, 39015 | 3918 | 60 |
| Silverclad | 3910 | 3919 | 75 |
| Goldclad | 3911 | 3920 | 90 |

Every scroll of type 3/3/3/2 names its animal in column 119 of `itemdata`. The server follows that name and accepts only vehicles of type 1/2/3/1. Trade animals have type 1/2/3/2 and belong to [companions](systems/companions.md).

| Riding scroll | Item IDs | Animal | Sold by |
| --- | --- | --- | --- |
| Ostrich, Pegasus, tiger, scarab | 22622, 22623, 23320, 23322, the event, premium and support copies | `COS_C_*_5` to `_120`, by the level of the rider | Item Mall |
| Wild pig | 23321, 35182, 35591 | `COS_C_WILDPIG_5` to `_120` | Nobody in the client data |
| Rudolph, unicorn, Draco | 19571, 35185, 22631, 35186, 24343, 35593 | One model each | Nobody in the client data |
| Mule, camels | 2136, 2140 to 2142 | Refused | Nobody in the client data |
| Sea horse | 35594 | Refused, no model in the data | Nobody |

- The scrolls of the first two rows list the levels 5, 10, 20, 30, 45, 60, 75, 90, 105 and 120. That the rider gets the highest stage within their own level is inferred. All stages run at speed 150 and differ in health.
- The local Data.pk2 has no `res/cos/c_donkey.bsr` and no `c_camel1.bsr` to `c_camel3.bsr`. What the client does without them is unknown, and every player in view would be affected. So the server refuses these scrolls with `183E` "The selected item is unusable." (`00CDE6F9`). They stay in the bag. `1803` shows no text.
- Every other scroll that calls no animal to ride gets the same refusal.

The 1.696 stable sells Ironclad at zero-based slot 3 on its first tab. A level 110 character bought item 3909 but could not summon it with the original three-scroll list. The saved item was still present. The local Data archive contains the Ironclad resource and the shared armored rig. Individual Silverclad and Goldclad wrappers are absent from this pack and those two scrolls are absent from the standard stable. Their official rendering remains unverified.

## Verification

Run `cargo test --locked -p silkroad-protocol mounts` and `cargo test --locked -p silkroad-agent --bins`. With the local Media path set in `SILKROAD_MEDIA_PK2`, add `riding_scroll_consumption -- --ignored` to the latter command for the pack test. It checks under-level use, one scroll consumed, duplicate use, foreign commands, model, HP and speed. The isolated agent has also passed startup and shutdown with both trading and mounts enabled.

### Official 1.696 playtest

With the shop fix in `77d49cc` and agent `2a71769` running with both trading and riding, the tester reconnected and used the Ironclad scroll while stationary. The 704C type bytes were `30 0C 03 02` in hex. The server spawned model 3918 with 8,875 HP, accepted 15 mounted movement commands and handled 70CB for the same vehicle. The tester confirmed riding and dismount on screen. The saved quantity went from one to zero. No database migration was required.

Still to check live are post-use reconnect, a second player's view, a region crossing, other tiers, exact speed and HP display. For the low-level boundary, try the Red Horse at levels 9 and 10 on a disposable character.
