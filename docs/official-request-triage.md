# Official client 1.696 request review

The [request index](official-request-review.md) covers **215 fixed IDs**. The sections below account for 34 newly indexed IDs, 68 earlier name matches and 113 earlier manual reviews. Each ID appears in one table. The tables use hexadecimal virtual addresses from the same executable as the index.

## Routing checks

At `be7a7770`, 185 IDs match a protocol type by name in [agent input](../silkroad-agent/src/input/system.rs). Of the 30 without a match, 21 go through separate classifiers, seven have known exclusions and two need a dispatch check.

- **21 delegated IDs.** The agent calls [exchange](../silkroad-agent/src/game/exchange/input.rs) for `7081-7084`, [stalls](../silkroad-agent/src/game/stall/mod.rs) for `70B1-70B5`, `70BA` and `7461-7463`, and [consignment](../silkroad-agent/src/game/consignment/mod.rs) for `7506-750D`.
- **Seven exclusions.** The console command `3555`, deferred F10 request `7121`, server merge rename `7450` and item locks `3585`, `7580`, `7581`, `7583` have no ordinary player route here.
- **Two possible gaps.** For `74DF` and `74E0`, [the protocol](../crates/silkroad-protocol/src/egypt_temple.rs) registers both packets and [the points window](../silkroad-agent/src/game/egypt_temple/news.rs) reads both events. I found no conversion from the received packets to those events in `dispatch_events`. The [temple test](../silkroad-agent/src/game/egypt_temple/tests.rs) injects events directly. Check opening and refreshing the points window through the network path.

## Newly indexed requests

These 34 IDs account for 68 sites. The first push and total come from the full executable scan. The handler column gives the registered reader for the candidate reply (`7xxx` to `Bxxx`, or the same `3xxx` ID). Shared IDs can have independent meanings in each direction. A dash means no registration under that convention. The notes identify alternate updates where known.

| ID | Sites | First push | Candidate handler | Purpose and routing |
|---|---:|---|---|---|
| 3555 | 1 | 00A8D7F1 | 00E09360 | [Developer console](systems/request-identification.md) command `nbot`. Incoming `MacroStatus` uses the same ID. |
| 355C | 1 | 00D3D451 | - | Close the [item chest](../crates/silkroad-protocol/src/item_chest.rs). |
| 3567 | 1 | 009A4D2D | 00DFC860 | Skip a [scripted scene](systems/test-arena.md). |
| 3585 | 1 | 00D3E2D1 | - | [Item lock](systems/item-extras.md), empty message. Excluded. |
| 7554 | 9 | 006EBEC5 | 00E08FC0 | Save [automation settings](automation.md) or toggle a section. |
| 7557 | 1 | 00D462B1 | 00DE5C90 | List an item chest page. |
| 7558 | 1 | 00D47211 | 00DE6210 | Claim an item chest entry or take all. |
| 7559 | 1 | 00D42141 | 00DE4F60 | List item chest claim history. |
| 755D | 1 | 00D3E830 | 00DE1550 | Open the [Silk Mall](systems/silk-mall.md). The agent declines the stock request. |
| 7568 | 4 | 00E1E8AA | 00DAA460 | [Awakening and rank upgrades](alchemy.md). Four checks, starting at `00E1E8AA`. |
| 7574 | 1 | 00D3E8D1 | 00DFAF10 | [Balloon event](systems/balloon-event.md) pump or tack. |
| 7580 | 1 | 00D480DB | 00DFD890 | [Item lock](systems/item-extras.md) tool, item and code. Excluded. |
| 7581 | 1 | 00887243 | 00E05C20 | [Item lock](systems/item-extras.md) bag slot. Excluded. |
| 7583 | 2 | 00F4AAF8 | 00DFA040 | [Item lock](systems/item-extras.md) empty request. Excluded. |
| 7586 | 2 | 00AA3705 | 00E08C20 | [Survey page](systems/request-identification.md). Unavailable route. |
| 7588 | 2 | 00866CB9 | 00E0A760 | [Battlefield of Infinity](systems/battlefield-of-infinity.md) start or return. |
| 758A | 1 | 00E7CB1E | 00DB97D0 | [Gem appraisal](systems/item-exchange.md). Refused pending verified rates. |
| 758B | 1 | 00E7C9BE | 00DBEF10 | [Equipment exchange](systems/item-exchange.md). |
| 7591 | 1 | 00EC5BDE | 00DBCE10 | [Coupon exchange](systems/item-exchange.md). |
| 7597 | 1 | 00D494AB | 00DB8DC0 | Create a [party union](systems/party_extras.md). |
| 7598 | 1 | 00D49A2D | 00DBCCF0 | Invite to a party union. |
| 7599 | 1 | 00D49C91 | - | Leave a party union. |
| 759D | 1 | 00D49731 | - | Confirm [transformation](systems/transformations.md). Watch for `320D`. |
| 759E | 4 | 00BAB0BE | 00DA3BF0 | Save a [Reverse Return position](inventory-travel-1696.md). |
| 759F | 4 | 00BAAAB6 | 00DA37F0 | List [party destinations](systems/party-guide.md) for Reverse Return. |
| 7600 | 1 | 00BAABCD | 00DA3990 | List [saved positions](inventory-travel-1696.md). |
| 7602 | 3 | 00A7413B | 00DDC930 | Wear or link [titles](systems/titles.md). |
| 7604 | 2 | 00D2F24F | 00E0D170 | [Survival Arena](systems/survival-arena.md) registration or cancellation. |
| 7605 | 1 | 00E318F2 | 00E0DA60 | Survival Arena ranking. |
| 7619 | 1 | 00D3D01A | - | Cancel [Berserk appearance](systems/item-extras.md). Watch for `30BF`. |
| 766A | 5 | 00866E6D | 00E05DE0 | [Vicious Shadows](systems/vicious-shadows.md) start, release or return. |
| 766C | 2 | 009C2B99 | 00DC7F70 | [Guild or alliance crest](systems/guild-crests.md). |
| 7679 | 1 | 0087F611 | 00D95E90 | [Prize table](systems/prize-draw.md). Availability depends on event configuration. |
| 7680 | 7 | 008873D1 | 00DCAB70 | [Open a box](systems/item-boxes.md). Support depends on the box kind. |

## Earlier name matches

These 68 IDs already matched agent types before manual triage. The names identify where to follow each request. A single route can carry several operations. For example, `7034` covers inventory transfers across many windows, each with separate rules.

| ID | Agent input type |
|---|---|
| 3053 | RebirthRequest |
| 3080 | InvitationAnswer |
| 308D | PartyMatchingAnswer |
| 3091 | EmoteRequest |
| 30D4 | QuestDialogueSelection |
| 3303 | FriendAnswer |
| 34B6 | WorldResetReady |
| 34C6 | FinishLoading |
| 3537 | TradesAllowedResponse |
| 7001 | CharacterJoinRequest |
| 7005 | LogoutRequest |
| 7006 | CancelLogout |
| 7007 | CharacterListRequest |
| 7010 | GmCommand |
| 7021 | PlayerMovementRequest |
| 7023 | StopMovement |
| 7024 | Rotation |
| 7025 | ChatMessage |
| 7034 | InventoryOperation |
| 703C | StorageOpenRequest |
| 703E | ItemRepairRequest |
| 7045 | TargetEntity |
| 7046 | NpcTalkRequest |
| 704B | UnTargetEntity |
| 704C | ItemUseRequest |
| 704F | StanceRequest |
| 7050 | IncreaseStr |
| 7051 | IncreaseInt |
| 7059 | SetReturnPoint |
| 705A | GateTravel |
| 7060 | PartyCreateRequest |
| 7061 | PartyLeaveRequest |
| 7062 | PartyInviteRequest |
| 7063 | PartyKickRequest |
| 7069 | PartyMatchingPublish |
| 706A | PartyMatchingEdit |
| 706B | PartyMatchingDelete |
| 706C | PartyMatchingListRequest |
| 706D | PartyMatchingApply |
| 706E | PartyAppointRequest |
| 706F | PartyMatchingInspect |
| 7074 | PerformAction |
| 70A1 | LearnSkill |
| 70A2 | LevelUpMastery |
| 70A7 | BerserkRequest |
| 70D9 | AbandonQuest |
| 70DE | MailRequest |
| 70DF | ClaimMail |
| 70EA | UpdateGameGuide |
| 70F0 | GuildCreate |
| 70F1 | GuildBreak |
| 70F2 | GuildLeave |
| 70F3 | GuildInvite |
| 70F4 | GuildKick |
| 7103 | GuildTransfer |
| 7104 | GuildPermissions |
| 7118 | MagicPopPlayRequest |
| 7119 | MagicPopOpenRequest |
| 7156 | HotbarUpdate |
| 7302 | AddFriend |
| 7304 | DeleteFriend |
| 7310 | CreateFriendGroup |
| 7311 | DeleteFriendGroup |
| 7312 | MoveFriend |
| 7402 | AppearanceRequest |
| 747D | MentorPageRequest |
| 74DD | AttendanceRequest |
| 750E | ConsignmentList |

## Earlier manual reviews

The original Ghidra pass covered 113 IDs at 173 send sites, with 147 candidate writers and 97 associated reply handlers. The writer addresses below use nearby function prologues. The reply column uses registered handlers. A dash indicates no paired registration. Text references can belong to adjacent paths. The routing notes record static evidence and prior testing where stated.

| ID | Sites | Candidate writers | Paired reply handler | Evidence or lead | Routing |
|---|---:|---|---|---|---|
| 30C4 | 1 | 00864140 | — | Selects the target of the selected player | Built, on by default. See [target support](systems/target-support.md) |
| 347F | 1 | 00D41780 | — | Answer of the client to an academy question | Not a crest request. Academy |
| 34A9 | 1 | 00D3E340 | 34AA 00DF83A0 | Avatar magic option grant · `CIFGrantMagicAttributeWnd` caller `00B33770` | Built, on by default. See [avatar options](systems/avatar-options.md) |
| 7031 | 1 | 00D404A0 | 00DE4C00 | Guild recall answer · `CIFGuildSummonReq` sends two u32 fields, then 0 or 1 from `00B3C6F0` or `00B3C740` respectively | Built, on by default. See [guild extras](systems/guild-extras.md) |
| 703F | 1 | 00884D20 | 00DC6230 | Mode 3 asserts false before writing NPC u32 and slot u8. The two direct calls at `00C89ABB` and `00BAAEF5` pass modes 1 and 2. No mode 3 action confirmed. | Refusal only |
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
| 70C0 | 1 | 00893BD0 | 00DB8990 | Interacted object ID (u32) from `0085E520`. No known caller | Refusal only |
| 70C5 | 16 | 00741120, 0075D5D0, 0087A5D0, 00880030, 00AA8410, 00AC7440, 00C0ADD0, 00C893D0, 00D89590, 00D89740, 00D89930, 00DCF190 | 00D998C0 | Companion commands | [Mount movement only](riding-horses.md), on by default |
| 70C6 | 1 | 00D3E1F0 | 00DD78F0 | Dismiss a horse or transport, see [companions](systems/companions.md) | Built |
| 70C7 | 1 | 00D3BF90 | 00DD4B60 | Sells the own transport to an NPC. Interacted object ID (u32) and byte 3 (00AD8670, 00AD8780) | Validated refusals only. No payout or scroll removal. See [transport sale](systems/transport-sale.md) |
| 70CB | 1 | 00D47EC0 | 00DD4C60 | [Mount state](riding-horses.md) | On by default, live check pending |
| 70D8 | 1 | 00D46F00 | 00DC1CF0 | Current quest confirmation · `snd_quest` | Implemented with checks |
| 70DB | 1 | 00D3CE20 | 00DE6090 | Cancels gathering with a quest item. Quest ID (u32) | Built. See [gathering](systems/gathering.md) |
| 70ED | 1 | 00D47DA0 | 00DC6290 | Seasonal red socks at So-Ok | [Dated exchange](systems/christmas-socks.md), closed by default |
| 70F6 | 1 | 00D3E120 | 00DB9630 | Older way to give guild points. Two u32. The dialog uses `7258` | Refusal only |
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
| 7160 | 1 | 00D3D4C0 | 00DF94A0 | Ends effects before a stall opens | Refusal only. See [item extras](systems/item-extras.md) |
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
| 7451 | 1 | 00D2BBE5 | 00DE6DE0 | Storage of the former server | Refusal only. See [request identification](systems/request-identification.md) |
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
| 74DF | 1 | 00D47CD0 | 00E05240 | List of temple points | Dispatch unconfirmed. See routing checks above and [Egypt temple](systems/egypt-temple.md) |
| 74E0 | 1 | 00D47C30 | 00E051B0 | Refreshes temple points | Dispatch unconfirmed. See routing checks above and [Egypt temple](systems/egypt-temple.md) |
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
