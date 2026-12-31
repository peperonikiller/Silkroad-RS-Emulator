# Server notices

The [local SMC](../tools/smc/README.md#server-notices) checks the cluster for an agent, then submits a message to the authenticated shard notice route. The agent drains the bounded notice queue on its world update. Server, shutdown and caravan broadcasts go to characters who have finished loading. A configured join notice also uses this chat source. Player chat requests cannot originate the notice channel.

During a map change the official client can still process a notice while the chat window is absent. A reverse return crash entered the notice handler at `00D9B373` and failed during its window lookup at `0088B14E`. Skip timed broadcasts for that recipient until FinishLoading. Replaying an old warning or caravan phase could give the player incorrect information.

The same holds for every message whose handler looks up the windows `0xB0` (`0088B130`) or `0xB1` (`0088B440`) without checking that they exist: guild (`38F5`, `3102`, `3109`, `30FF`), friends (`3B07`, `7302`, `B302`, `B310`, `B311`) and invitations (`3080`). On 30 December a client closed at `00511666` because a friend signed in while it changed maps. The client builds these windows (`0086BFE0`) right after it sends `34C6`, so `SpawningState::Finished` is a safe sign. Guild, party, mail and union messages already wait for it. The friends system does since then.

## Official client evidence

Static inspection of the Windows iSRO 1.696 executable identified the following path. Addresses are virtual addresses for that build.

| Location | Observed behavior |
| --- | --- |
| `0x00D91EF7`, `0x00D9A3D0` | Registration and receive handler for server chat packet `0x3026` |
| `0x00D9A95D`, `0x00A0BB40`, `0x005986D0` | Source `7` reads a length-prefixed byte string without a sender and converts using Windows code page 65001 |
| `0x00DB3C61`, `0x00DB3D5E` | Notice color `0xFFFFAEC3`, on-screen notification and a chat entry with localized `UIIT_MSG_NOTIFY` prefix |
| `0x00BE1DA0` | Display timer of 7,000 ms |

After the opcode the payload is one source byte `07`, a little-endian unsigned 16-bit UTF-8 byte count and that many bytes. For example, `Aé` encodes as `07 03 00 41 C3 A9`. Ordinary chat uses the same UTF-8 form after its sender: every source except the NPC lines goes through the same reader at `0x00A0BB40`, and the server writes one form for all of them. The console's 240-byte limit is a local display and validation choice.

## Verification

Run the protocol test `notice_has_no_sender_and_a_utf8_byte_count` and the agent test `notices_are_bounded_single_lines`. The Rust client has a matching incoming packet test and offline HUD preview. For a live test, use an isolated server with one consenting tester in each client and send a short line with accented text. Confirm both show the announcement for seven seconds, retain a single entry in general chat and still receive ordinary chat afterwards. Reconnecting should not replay the broadcast. A new notice replaces the Rust banner while keeping both entries in chat.
