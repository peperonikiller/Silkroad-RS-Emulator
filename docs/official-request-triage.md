# Official client 1.696 request review

This review follows the original 113 unmatched request IDs from the [request scan](official-request-review.md). The scan now matches 72 of 181 IDs by name, with 109 still requiring review. A name match is only a routing lead.

The local x86 executable has SHA-256 `52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34`. REA confirmed the PE identity. The integrated analysis timed out. Ghidra 12.2 headless ran a focused read-only pass across 243 distinct candidate functions. The 113 rows account for 173 send sites, 147 candidate writer functions and 97 associated reply handlers. One function can handle multiple IDs or directions.

The follow-up [alchemy review](alchemy.md) also identified direct sends of `7568` for awakening and rank upgrades outside the original scan. The reply reader is `00DAA460`. The historical scan counts above are unchanged.

Addresses are image virtual addresses. The sender column uses nearby x86 function prologues. The reply column uses handler registration for the paired reply ID. A dash means the pass found no paired registration. Text references may belong to adjacent paths. Every unimplemented label is provisional. No generic success responses were added. F10 is reserved for a later walkthrough.

| ID | Sites | Candidate writers | Paired reply handler | Evidence or lead | Routing |
|---|---:|---|---|---|---|
| 30C4 | 1 | 00864140 | — | Selects the target of the selected player | Built, on by default. See [target support](systems/target-support.md) |
| 347F | 1 | 00D41780 | — | Answer of the client to an academy question | Not a crest request. Academy |
| 34A9 | 1 | 00D3E340 | 34AA 00DF83A0 | Avatar magic option grant · `CIFGrantMagicAttributeWnd` caller `00B33770` | Built, on by default. See [avatar options](systems/avatar-options.md) |
| 7031 | 1 | 00D404A0 | 00DE4C00 | Guild recall answer · `CIFGuildSummonReq` sends two u32 fields, then 0 or 1 from `00B3C6F0` or `00B3C740` respectively | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 703F | 1 | 00884D20 | 00DC6230 | Mode 3 asserts false before writing NPC u32 and slot u8. The two direct calls at `00C89ABB` and `00BAAEF5` pass modes 1 and 2. No mode 3 action confirmed. | No reachable caller identified |
| 705B | 2 | 00D3CE20 | 00D99A60 | Return channel cancellation · `UIIT_MSG_TRANSITION_CANCEL_RESULT` | Implemented with checks |
| 705D | 1 | 00D3F980 | 00DEB1C0 | Return to the own fortress. See [fortress war](systems/fortress-war.md) | Implemented, not tested with the official client |
| 705E | 4 | 00D3F1E0 | 00DA3E40 | Fortress management. All subcommands are in [fortress war](systems/fortress-war.md) | Taxes, applications and the gate pulley implemented, not tested with the official client |
| 7081 | 1 | 00D3EC60 | 00DBF6A0 | Trade window | On by default, two-window test pending |
| 7082 | 1 | 00D3EBC0 | 00DB9750 | Trade window | On by default, two-window test pending |
| 7083 | 1 | 00D3F000 | 00DC99F0 | Trade window | On by default, two-window test pending |
| 7084 | 1 | 00D3EB20 | 00DB6E40 | Trade window | On by default, two-window test pending |
| 70B1 | 1 | 00D45DE0 | 00DA30C0 | Stall management | Built, on by default. See [stalls](systems/stalls.md) |
| 70B2 | 1 | 00D3D380 | 00D9B4E0 | Stall management | Built, on by default. See [stalls](systems/stalls.md) |
| 70B3 | 1 | 00D41AA0 | 00D9E280 | Stall management | Built, on by default. See [stalls](systems/stalls.md) |
| 70B4 | 1 | 00D484D0 | 00D99810 | Stall management | Built, on by default. See [stalls](systems/stalls.md) |
| 70B5 | 1 | 00D41DD0 | 00DA27C0 | Stall management | Built, on by default. See [stalls](systems/stalls.md) |
| 70BA | 1 | 00D48580 | 00DA2AA0 | Stall management · `UIIT_STT_STALL_CONDITION_END` | Built, on by default. See [stalls](systems/stalls.md) |
| 70C0 | 1 | 00893BD0 | 00DB8990 | Interacted object ID (u32) from `0085E520`. Nothing calls this sender | Never sent |
| 70C5 | 16 | 00741120, 0075D5D0, 0087A5D0, 00880030, 00AA8410, 00AC7440, 00C0ADD0, 00C893D0, 00D89590, 00D89740, 00D89930, 00DCF190 | 00D998C0 | Companion commands | [Mount movement only](riding-horses.md), on by default |
| 70C6 | 1 | 00D3E1F0 | 00DD78F0 | Dismiss a horse or transport, see [companions](systems/companions.md) | Built |
| 70C7 | 1 | 00D3BF90 | 00DD4B60 | Sells the own transport to an NPC. Interacted object ID (u32) and byte 3 (00AD8670, 00AD8780) | Validated refusals only. No payout or scroll removal. See [transport sale](systems/transport-sale.md) |
| 70CB | 1 | 00D47EC0 | 00DD4C60 | [Mount state](riding-horses.md) | On by default, live check pending |
| 70D8 | 1 | 00D46F00 | 00DC1CF0 | Current quest confirmation · `snd_quest` | Implemented with checks |
| 70DB | 1 | 00D3CE20 | 00DE6090 | Cancels gathering with a quest item. Quest ID (u32) | Built. See [gathering](systems/gathering.md) |
| 70ED | 1 | 00D47DA0 | 00DC6290 | Seasonal red socks at So-Ok | [Dated exchange](systems/christmas-socks.md), closed by default |
| 70F6 | 1 | 00D3E120 | 00DB9630 | Older way to give guild points. Nothing calls this sender, `7258` replaced it | Never sent |
| 70F9 | 1 | 00D3FFE0 | 00DBC2A0 | Guild notice · `UIIT_MSG_GUILD_COMMON_KNOW_REMIND_UPDATE` | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 70FA | 1 | 00D3FF20 | 00DBC200 | Raises the guild level | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 70FB | 1 | 00D3D870 | 00DB9850 | Invites a guild into the alliance | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 70FC | 1 | 00D3FE80 | 00DBC1A0 | Leaves the alliance | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 70FD | 1 | 00D3FCF0 | 00DB97F0 | Expels a guild from the alliance | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 70FF | 1 | 00D3C070 | 00DE37F0 | Guild or fortress role · `UIIT_STT_FORT_GUILD_COMMANDER` | Built, on by default. See [guild roles](systems/guild-roles.md) |
| 7105 | 1 | 00D40160 | 00DBC320 | Guild vote · `UIIT_MSG_MRELEASEERR_NOTVOTETIME` | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7106 | 1 | 00D49E70 | 00DCB110 | Guild vote | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7107 | 1 | 00D49F20 | 00DCB0B0 | Guild vote | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7110 | 1 | 00D3DCD0 | 00DB8EE0 | Declares a guild war | Built, on by default. See [guild wars](systems/guild-wars.md) |
| 7112 | 1 | 00D3DB30 | 00DB8F60 | Gives up a guild war | Built, on by default. See [guild wars](systems/guild-wars.md) |
| 7113 | 1 | 00D40580 | 00DBC990 | Compensation of a guild war | Always refused, wars have no stake. See [guild wars](systems/guild-wars.md) |
| 7114 | 1 | 00D40630 | 00DBC9F0 | Refuses the compensation of a guild war | Always refused, wars have no stake. See [guild wars](systems/guild-wars.md) |
| 7116 | 1 | 00D3CD70 | 00DD3C10 | Dismiss a pickup or attack pet, see [companions](systems/companions.md) | Built |
| 7117 | 2 | 00ACA900, 00E587D0 | 00DD3C70 | Names a pet | Built, on by default. See [companions](systems/companions.md) |
| 7121 | 1 | 00D48D70 | 00E0A5B0 | F10 deferred | Deferred |
| 7150 | 3 | 00D47850, 00D47940, 00D47A90 | 00DA3320 | Reinforcement and elixirs | [Agent tested, official UI pending](alchemy.md) |
| 7151 | 3 | 00D3E450, 00D3E570, 00D47940 | 00D9B5A0 | Magic and attribute stones | [Agent tested, official UI pending](alchemy.md) |
| 7155 | 4 | 00D42550, 00D426B0, 00D42AB0, 00D42C30 | 00DA2870 | Material and tablet processing | [Agent tested, official UI pending](alchemy.md) |
| 7157 | 2 | 00D42860, 00D42940 | 00DA29E0 | Dismantling | [Agent tested, official UI pending](alchemy.md) |
| 715F | 1 | 00D3D590 | 00DF9E80 | Uses an item that a running package lends | Built for the berserk potion. See [energy of life](systems/energy-of-life.md) |
| 7160 | 1 | 00D3D4C0 | 00DF94A0 | Ends effects before a stall opens | Not built. See [item extras](systems/item-extras.md) |
| 7168 | 1 | 00884C40 | 00E050C0 | [NPC buyback](npc-merchants.md) by sale index | Agent and Rust implemented, official playtest pending |
| 716A | 4 | 00D482B0, 00D483C0, 00D48C40, 00D48E20 | 00DA5FF0 | Socket creation, insertion and removal | [Agent tested, official UI pending](alchemy.md) |
| 7202 | 1 | 00D481D0 | 00DCBAC0 | Takes back ranks of a skill | Built, on by default. See [item extras](systems/item-extras.md) |
| 7203 | 1 | 00D42DE0 | 00DCB890 | Takes back levels of a mastery | Built, on by default. See [item extras](systems/item-extras.md) |
| 7250 | 1 | 00D4A000 | 00DE5910 | Guild storage · `UIIT_MSG_GUILD_WAREHOUSE_USE` | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7251 | 1 | 00D4A000 | 00DE6BD0 | Closes the guild storage | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7252 | 1 | 00D3C140 | 00DE3190 | Guild storage | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7256 | 1 | 00D40210 | 00DE4590 | Title of a guild member | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7258 | 1 | 00D403F0 | 00DE4E40 | Guild contribution · `UIIT_MSG_GUILD_GP_SUBSCRIPION_RESULT` | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7259 | 1 | 00D2B060 | 00DE30A0 | Abilities of guild soldiers | [Permission checks and refusals](systems/mercenaries.md). No spending |
| 725A | 1 | 00D43260 | 00DE6CF0 | Dismiss guild mercenaries | [Owner checks and dismissal](systems/companions.md). Official summon remains unverified |
| 730D | 1 | 00D3CB10 | 00DF8BF0 | Block list · `UIIT_STT_BLOCKMAN_ENTRY` | Built, on by default. See [block lists](systems/block_list.md) |
| 7420 | 1 | 00D3D790 | 00DD48B0 | Pet settings, see [companions](systems/companions.md) | Built |
| 7421 | 1 | 00E56D40 | 00DD69B0 | Fellow pet: automatic use of a skill | Built. See [fellow pets](systems/fellow-pets.md) |
| 7425 | 1 | 00E5D5B0 | 00DD6930 | Fellow pet: remove a skill | Always refused with `4418`. No item does this. See [fellow pets](systems/fellow-pets.md) |
| 7427 | 2 | 00E5BC10, 00E5EFA0 | 00DD62C0 | Fellow pet: evolution and level transfer | Built. See [fellow pets](systems/fellow-pets.md) |
| 7450 | 3 | 00FE6800, 00FE8BE0 | — | Rename after a server merge | Not built. See [request identification](systems/request-identification.md) |
| 7451 | 1 | 00D2B060 | — | Storage of the former server | Not built. See [request identification](systems/request-identification.md) |
| 7461 | 1 | 00D48AC0 | 00DEB330 | Stall network: search | Built, on by default. See [stalls](systems/stalls.md) |
| 7462 | 1 | 00D48BA0 | 00DEB5F0 | Stall network: close | Built, on by default. See [stalls](systems/stalls.md) |
| 7463 | 1 | 00D48990 | 00DEB240 | Stall network: buy | Built, on by default. See [stalls](systems/stalls.md) |
| 7470 | 1 | 00D421C0 | 00E002B0 | Academy · `UIIT_MSG_TC_OPEN_SUCCESS` | Built, on by default. See [academy](systems/academy.md) |
| 7471 | 1 | 00D3DFC0 | 00E003C0 | Academy | Built, on by default. See [academy](systems/academy.md) |
| 7472 | 1 | 00D407B0 | 00DFD820 | Academy | Built, on by default. See [academy](systems/academy.md) |
| 7473 | 1 | 00D3C850 | 00DF5770 | Academy | Built, on by default. See [academy](systems/academy.md) |
| 7474 | 1 | 00D41C70 | 00DFE510 | Academy | Built, on by default. See [academy](systems/academy.md) |
| 7475 | 1 | 00D3FB90 | 00E004A0 | Academy | Built, on by default. See [academy](systems/academy.md) |
| 7476 | 1 | 00D3F0A0 | 00E00440 | Academy | Built, on by default. See [academy](systems/academy.md) |
| 7477 | 1 | 00D3C3D0 | 00E02740 | Academy · `UIIT_MSG_TC_COMMON_KNOW_REMIND_UPDATE` | Built, on by default. See [academy](systems/academy.md) |
| 7478 | 1 | 00D3C550 | 00E00500 | Academy | Handled, see [academy](systems/academy.md) |
| 747A | 1 | 00D47590 | 00DE68B0 | Academy · `UIIT_STT_TC_MACHING_ENTRY` | Built, on by default. See [academy](systems/academy.md) |
| 747B | 1 | 00D49D00 | 00DEBA40 | Academy · `UIIT_STT_TC_MACHING_CORRECT` | Built, on by default. See [academy](systems/academy.md) |
| 747C | 1 | 00D3DE60 | 00DE23C0 | Academy · `UIIT_STT_TC_MACHING_PULL_DELETE` | Built, on by default. See [academy](systems/academy.md) |
| 747E | 1 | 00D41860 | 00DE6A30 | Academy · `UIIT_STT_TC_MACHING_COMPLETE` | Built, on by default. See [academy](systems/academy.md) |
| 7483 | 1 | 00866070 | 00DFFCB0 | Academy · `UIIT_MSG_TC_RECIEVE_BUFF` | Handled, see [academy](systems/academy.md) |
| 74B2 | 1 | 00D2B060 | — | Capture the flag, register or cancel | Built, on by default. See [capture the flag](systems/capture-the-flag.md) |
| 74D3 | 2 | 00D2B060, 00E40350 | — | Battle arena, register or cancel | Built, on by default. See [battle arena](systems/battle-arena.md) |
| 74DF | 1 | 00D47CD0 | 00E05240 | List of temple points | Built, on by default. See [Egypt temple](systems/egypt-temple.md) |
| 74E0 | 1 | 00D47C30 | 00E051B0 | Refreshes temple points | Built, on by default. See [Egypt temple](systems/egypt-temple.md) |
| 74F6 | 1 | 00D3E950 | 00DFABC0 | Event entry · `UIIT_MSG_ENTER_FOR_EVENT_SUCCESS` | Built, closed until the owner sets dates and offers. See [prize draw](systems/prize-draw.md) |
| 74F8 | 1 | 00885220 | 00DE4DE0 | Scroll of Skill Restore, absolute bag slot | [Validation and refusals](systems/skill-recall.md). Full reset pending |
| 7501 | 1 | 00D40340 | 00DBC6D0 | History of spent guild points | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 7504 | 2 | 00A728C0, 00CFCC50 | 00DBDE10 | Announces the links in a chat line | Built, on by default. See [item links](systems/item-links.md) |
| 7505 | 1 | 00C893D0 | 00DBDFA0 | Makes a link to a bag item | Built, on by default. See [item links](systems/item-links.md) |
| 7506 | 2 | 00F25BC0, 00F25DA0 | 00E02CA0 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 7507 | 1 | 00D452B0 | 00E02C40 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 7508 | 3 | 00D45360, 00D45410, 00F103F0 | 00E03F30 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 7509 | 3 | 00D45510, 00F10160 | 00E042B0 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 750A | 1 | 00D451A0 | 00E02A40 | Consignment market · `UIIT_STT_OPEN_MARKET_SELL_COMMODITY` | Built, on by default. See [consignment](systems/consignment.md) |
| 750B | 2 | 00D455E0, 00F07FF0 | 00E04460 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 750C | 1 | 00D45C80 | 00E04570 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 750D | 2 | 00D45690 | 00E04570 | Consignment market | Built, on by default. See [consignment](systems/consignment.md) |
| 7515 | 1 | 00D47060 | 00DC3260 | Offer-bound reward selection · `UIIT_STT_QUESTREWARD_ERROR` | Implemented with checks |
| 7516 | 1 | 00D3FA30 | 00DE2920 | Free PvP · `UIIT_MGS_ERR_FRPVP_ON` | Built, on by default. See [free PvP](systems/free-pvp.md) |
| 7517 | 9 | 00D29F20, 00D2A770, 00D2B060 | 00DB7560 | Rename · `UIIT_MSG_ITEM_CHANGE_NAME_CONFIRM` | Built, on by default. See [name changes](systems/renaming.md) |
| 7519 | 1 | 00D48EF0 | 00E0B0D0 | Lists party members for a dungeon call | Built, on by default. See [dungeon calls](systems/dungeon-calls.md) |
| 751A | 1 | 00D48FA0 | 00E054B0 | Party summon into an instance dungeon | Built, on by default. See [dungeon calls](systems/dungeon-calls.md) |
| 751C | 1 | 00D3C2F0 | 00DF8620 | Party summon into an instance dungeon | Built, on by default. See [dungeon calls](systems/dungeon-calls.md) |
| 751D | 1 | 00D491B0 | 00E0DE00 | Leaves a dungeon | Built, on by default. See [dungeon calls](systems/dungeon-calls.md) |
| 7533 | 8 | 00D41050, 00D41120, 00D41210, 00D412E0, 00D413B0, 00D41510, 00D415E0, 00D416B0 | 00DC89C0 | Job and alias · `UIIT_STT_CONFLICT_SECESSION_SUCCESS` | Built, on by default. See [jobs](systems/jobs.md) |
| 7534 | 1 | 00D42430 | 00DFE1E0 | Learn recipe · `UIIT_STT_MK_RC_LEARN_CONFIRM` | Built, on by default. See [crafting](systems/crafting.md) |
| 7538 | 2 | 00D42270, 00EE1460 | 00DFF680 | Ultra Smith · `UIIT_MSG_ULTRA_SMITH_PRODUCT_FAIL` | Built, on by default. See [crafting](systems/crafting.md) |
| 7539 | 2 | 00F98560, 00FB0980 | 00DC1CB0 | Pin on the map | Built, on by default. See [party guide](systems/party-guide.md) |
| 7547 | 1 | 00884D20 | 00DDA240 | Repairs one worn piece of a fellow pet. Mode 1 with window `7C` sends three u32 fields for NPC, window value at `+75C` and item index. `0088B8D0` looks up that window in both COS management (`00AD4110`) and the separate durability update (`00DC34C0`, kind 9, flag 10 hex). Reply 2 reads an error u16. | Built. See [fellow pets](systems/fellow-pets.md) |

## Senders with a variable message ID

Of the 582 calls of the packet constructor `006E1510`, three do not name a fixed ID. All three are tools of the developers, so the server needs no answer for them.

| Address | What |
| --- | --- |
| `0072F9C4` | Plays back a recording of messages from the file `RecMsg.dat` |
| `00AA0624` | A console command with a message number and an optional u32 |
| `00AB1C04` | Raw bytes with any number. No direct call of `00AB1BD0` was found |
