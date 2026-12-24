# Requests identified after the triage

The [triage](../official-request-triage.md) scans the client up to `754F` and leaves several requests without a purpose. This page names them. It also covers the requests above `754F` that had no purpose. Addresses are in the executable named in the [overview](README.md). Everything here was read from the code. Nothing was tested with a running client.

"Read" means the layout comes from the code that writes it. "Inferred" means the purpose comes from nearby code, texts or resources.

## Built

| ID | Purpose | Layout | Trigger | Reply | Evidence |
| --- | --- | --- | --- | --- | --- |
| `30C4` | Target support | u32 player ID | key action 801B, `0086497C` | none of its own, `B045` | layout read, reply inferred. See [target support](target-support.md) |
| `7504` | Announces the item links of a chat line | u8 kind, text recipient (kind 2), u8 count, u64 each | sending a line, `00A745F9`, `00CFD0D8` | `B504` | read, receivers inferred. See [item links](item-links.md) |
| `7505` | Makes an item link | u32 bag position, text name | Ctrl and a click in the bag, `00C8ACB8` | `B505` | read. See [item links](item-links.md) |
| `759F` | Party members for Reverse Return | empty | window open and party changes, `00BAAA30`, `00DBFC00` | `B59F` | read. See [party guide](party-guide.md) |
| `7461`, `7462`, `7463` | Stall network: search, close, buy | see [stalls](stalls.md) | stall network window, `00D48AC0`, `00D48BA0`, `00D48990` | `B461`, `B462`, `B463` | read. See [stalls](stalls.md) |
| `7602` | Wears a title, or links titles in chat | u8 1, u32 title; or u8 2, chat kind, text recipient (kind 2), u8 count, u32 each | title window `00F63CB0`, `00F63DB0`, chat `00A74140` | `B602` | read. See [titles](titles.md) |
| `7539` | Party location pin | u16 region, three f32 | world map, `00F98A96` | `B539`, others get `3540` | read. See [party guide](party-guide.md) |
| `74D3` | Battle arena, register or cancel | u8 2 to cancel; or u8 1, u8 type, u8 rule and member IDs | NPC menu entry 3A, `00D2E32F`, `00E40350` | `34D2` | read. See [battle arena](battle-arena.md) |

## Belongs to a missing system

| ID | Purpose | Layout | Trigger | Reply | System |
| --- | --- | --- | --- | --- | --- |
| `3567` | Skips a scripted scene | empty | Escape during a scene, `009A4CE0` | none | Scenes. The server starts none |
| `705D` | Return to an owned fortress | u32 fortress ID | command in the main window, `00D3F980` | `B05D`: 2, u16 code. A success is only the teleport | Built. See [fortress war](fortress-war.md) |
| `70DB` | Cancels collecting a quest item | u32 | cancel of the progress bar, `00D3CE20` | `B0DB`: 1, u32; or u16 code | Quest collection. The start is not built |
| `7450` | Rename after a server merge | u8 1 or 2, text old, text new; or u8 3, text to check | character selection, `00FE6800`, `00FE8BE0` | `B450` | Server merge. Not useful on one server |
| `7451` | Opens the storage of the former server | u32 NPC, text server name | NPC menu, `00D2BBE5` | `B451`: 2, u16 code | Server merge. Not useful on one server |
| `74B2` | Capture the flag, register or cancel | empty | NPC menu entry 38, `00D2E18E` | `34B1`. See [capture the flag](capture-the-flag.md) | Flag event |
| `74DF` | List of temple points | u8 0, u32 NPC; or u8 1 | temple NPC, `00D47CD0` | `B4DF`: u8, two groups of nine u8, u32, u32; or 1, u8 | See [Egypt temple](egypt-temple.md) |
| `74E0` | Refreshes temple points | empty | temple window, `00D47C30` | `B4E0`: four u32 | See [Egypt temple](egypt-temple.md) |
| `7519` | Summons party members | u32 NPC | NPC menu entry 3D, `00D48EF0` | `B519`: 1, u8 count, rows of u32, u8, u8, u16; or u16 code | Party summon, with `751A` and `751C` |
| `751D` | Leaves a dungeon | u32 NPC | NPC menu entry 3E, `00D491B0` | `B51D`: 1; or u16 code | Dungeons |
| `7581` | Locks or unlocks an item | u8 bag position | item lock tool, `00885220` | `B581`: u16 1, u8 position; or u16 2, u16 code | Not wanted by the owner, see [item-extras.md](item-extras.md) |
| `7586` | Opens an information or survey page | empty | `00AA3630`, `00F57120` | `B586`: 1, text | Web pages. Nothing waits for it |
| `759D` | Confirms a monster transformation | empty | message box, `00D49700` | no handler found | Transformation event |
| `766C` | Asks for a guild or alliance crest | u8 kind, u32 guild for both kinds | crest file missing, `009C2970` | `B66C`: u8 1, u8, u32, 256 bytes, text | Guild crest, see [guild-crests.md](guild-crests.md) |
| `7679` | Asks for the table of a seasonal event | empty | click on an NPC while event flag 40 is set, `0087EF60` | `B679` | Built. The offers of the [prize draw](prize-draw.md) |
| `7680` | Exchanges or opens a special item | u8 kind, u8 bag position; three u8 from the exchange window | item use `00885220`, `00EC0260` | `B680`: u8 result, u8 kind, then u32 item or u16 code | Item exchange. The rewards are not in the client |

## Dead or for developers

| ID | What it is | Evidence |
| --- | --- | --- |
| `3555` | Console command `nbot` with a number, `00A8D760` | read. Not for players |
| `703F` | u32 NPC, u8 position, `00884D20` | read. No reachable caller was found |

## Not built, and why

No request in the second table leaves the client stuck today. Most start from an NPC menu entry, and the entries come from the menu bits in `B045`. The server never sets those bits. The rest shows no waiting window.

These six were looked at again. None of them is handled, and none needs a switch.

- **`3567`, skip a scene.** The client sends it only while a scene plays, and the server starts none. The server could end a scene with an empty `3567` (`00DFC860` calls `009997A0`). Missing: how a scene starts, and which scenes a server may start.
- **`70DB`, cancel collecting.** The server starts a collection with `30DA` (`00DE61B0`: u32, u8), which opens the progress bar (`00ADBD40`). `30DC` (`00DD9E30`: u32 object, u8) shows an effect at an object. `B0DB` (`00DE6090`) is u8 1 and the u32 of the running collection, or another u8 and a u16 code. `game/quest.rs` knows hunts, items that monsters drop, and deliveries. It has no objects in the world that a player gathers, so nothing starts the bar and nothing can be cancelled. Missing: the request that starts gathering, the meaning of the u32 and the u8 in `30DA`, and the objects with their quests.
- **`7586`, information page.** `B586` (`00E08C20`) is u8 1 and a text. The client then opens a web page in its own window. The address is a host name from the client data, a question mark and the text. The page of the former operator is not part of this server, so there is no useful text to send.
- **`759D`, monster transformation.** The message box sends it empty (`0087BDDF`, `00D49700`). The client registers no handler for `B59D` or `359D`. Missing: what opens the box, and the reply.
- **`7450`, rename after a server merge.** The client registers no handler for `B450`. A single server never merges, so no character carries a name that must change. The ordinary name change is in [renaming](renaming.md).
- **`7451`, storage of the former server.** It needs an NPC menu entry and a second server. `B451` (`00DE6DE0`) reads only a failure, u8 2 and a u16 code. There is nothing to open on a single server.
