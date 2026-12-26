# Official iSRO 1.696 compatibility roadmap

> [!IMPORTANT]
> **Start here before choosing work.** Check the [pinned progress tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1) for active work, completed steps and blockers. Start with the highest-priority open feature unless the owner has assigned another task. Verify it on the server with the official client, then integrate it in the Rust client.

[Server roadmap](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/ROADMAP.md) · [Rust client roadmap](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/ROADMAP.md) · [Agent rules](AGENTS.md)

## Current progress

The next priority is still a live repair and buyback comparison. The server already implements those operations. Capture any difference between the price shown, the amount charged and the saved state before changing the rules.

| Area | Implemented or observed | Next verification |
| --- | --- | --- |
| Access and updates | Each server has a separate pack installation. Remote Rust sign-in uses the [HTTPS launcher service](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/launcher-service.md#remote-sign-in). The agent consumes a session reservation. | Check a fresh remote install, registration, roster and reconnect from a second machine. |
| 1 · Equipment | Single repair, Repair All, five-entry buyback and slot validation have automated coverage. Local tuning removes one point per 100 direct hits dealt or received, counted separately. | Run the checklist below, then compare paired rings, off-hands and broken equipment bonuses. |
| 2 · Trading | `player-exchange`, on by default, handles offers, gold, cancellation and atomic settlement. The owner-side slot display and inventory refresh have been corrected in code. | Repeat the reported bow handoff with two official windows, then mixed clients. Confirm one item across both inventories after reconnect. |
| 3 · Mounts | The official client successfully summoned, rode and dismissed an Ironclad Horse. The Rust client renders riders. The agent feature `riding-horses` is on by default. | Verify a second observer, region crossings, reconnect, other horse tiers and remaining pet interactions. |
| 4 · Alchemy | The agent handles [six request families](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/alchemy.md). The official window submitted enhancement and stone requests. | Check that the result waits for the yellow progress bar and verify saved item changes. The [Rust alchemy window](https://github.com/peperonikiller/Silkroad-Rust-Client/blob/main/docs/alchemy-1696.md) supports reinforcement, stones, material processing and classic dismantling. |
| 5 · Combat | HP, MP and Vigor use independent [cooldown groups](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/auto-potion.md#recovery-item-cooldowns). Flat recovery uses level and effective STR/INT over five installments. Percentage grains act immediately. See [amounts and timing](docs/auto-potion.md#recovery-amounts). | Compare amounts and time grain and potion swaps on both origins, including Panic and Combustion, with the official client first. |
| 6 · Quests | The last audit counted 733 of 1,248 records available. | Re-run the audit after changes and test a blocked chain through turn-in. |

[Gameplay checks to add or complete](#gameplay-checks-to-add-or-complete) · [Development order](#development-order)

## Priority 1 playtest

**Make equipment wear and repair work from combat through reconnect.** The agent and Rust client now handle wear, paid repairs and NPC buyback. The [merchant notes](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/npc-merchants.md) separate packet tests from open gameplay checks. Start with one weapon and one repair NPC in the official client.

1. Record the weapon's current and maximum durability and the player's gold. Confirm the wear rule, perform the relevant action and verify that wear persists after reconnecting.
2. Repair one damaged item. Compare the quoted price, actual gold deduction, item durability and inventory update. Reconnect and check the same values.
3. Test Repair All with damaged and intact gear. Verify that intact items cost nothing. Repeat with insufficient gold and an invalid or expired NPC interaction. Verify that rejected actions leave gold and items unchanged.
4. Sell a damaged, upgraded item and buy it back. Check its upgrade, durability and gold. Try six sales, restore a middle entry and check the list after logout.
5. Repeat the verified scenario in the Rust client against the same server revision. Include the results and remaining differences in the linked work item.

## Gameplay checks to add or complete

Follow the [development order](#development-order). Start each check on the server with the official iSRO 1.696 client, then repeat it in Rust. Record the server revision, the result each player saw and any saved values that changed. Track results in the [shared issue](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1).

### Equipment and parties

- **1 · [Avatars](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/avatar-options.md).** Equip an avatar, add a stat bonus at the blacksmith and compare the fee, item options and character stats before and after. Verify the bonus applies once while equipped, disappears on removal and returns after re-equipping and reconnecting.
- **8 · Party invitations and XP.** Reproduce the invite problem with **XP Distribution** and **XP Share** separately. Check the mode shown to both players, accept and decline invitations, and retry after leaving. Compare XP per member for the same kills in range and out of range. Check when party monsters spawn, who gets credit and how XP and loot are divided.

### Guilds

- **9 · [Guild progression](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/guild-extras.md).** Players report that guild progress only increases after an SP donation. Record member XP, SP, guild points (GP) and guild level before and after ordinary kills, then after a separate SP donation. Verify which activities should advance the guild and whether all members see the same totals after reconnecting.
- **9 · [Guild wars](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/guild-wars.md).** Test a declaration, refusal, acceptance and end of war from both guilds. Check who can fight, how kills count, how the result is announced and when normal PvP rules resume.
- **9 · Guild alliances.** Form an alliance between two guilds, test invitation permissions and alliance chat, then have one guild leave. Check removal and dissolution separately. Verify both rosters and chat permissions after reconnecting.

### Trade routes and Academy

- **10 · [Job trading](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/jobs.md).** Buy goods at the origin NPC and sell them at the destination. Check each shop's catalog, prices, cargo and gold. Verify [road encounters and shipments](docs/systems/jobs.md#road-encounters-and-shipments) on 1.696. Check NPC targeting, town safety, sack refresh, Bugle loss and reconnect, and collect each payout once. Repeat the route solo and with a Hunter escort. Compare job XP for the seller and each Hunter in the party, including one out of range, and verify saved totals.
- **11 · [Academy](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/academy.md).** Create and list an Academy, recruit an apprentice through matching, test guardian and assistant permissions, and complete graduation. Check honor points and rewards on both sides, including a repeat claim after reconnecting.

### World encounters and matchmaking

- **12 · Dungeons.** List the accessible dungeons and test entry requirements, party access, instance separation, completion, rewards, re-entry and exit. **Does official iSRO 1.696 restrict any dungeon to a job or require a job suit?** Start with the [Egypt temple gates](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/caves.md). The menu reports job-union counts. Compare entry at the same eligible level as a civilian, a suited Hunter and a suited Thief before adding restrictions.
- **12 · Unique monster notices.** Tiger Girl has been seen spawning. Players report missing server-wide spawn and kill notices. Observe a full spawn-to-kill cycle with players in different regions. Verify everyone receives one notice per event, with the correct Unique name and the killer identified on defeat. Repeat for other Uniques and check that entering a region does not repeat a notice.
- **13 · All matchmade activities.** List every activity offered by the official matchmaking menus, including unavailable modes. For each, test eligible solo and party registration, rejection, cancellation, timeout, team formation, entry, disconnects, scoring, rewards and return to town or the original location. Record each mode separately, starting with [Battle Arena](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/systems/battle-arena.md).

## Development order

The rows describe remaining work in areas with varying levels of support. Use the tracker for current progress. Choose a specific player action within a row for each change.

| Priority | System | What to implement and verify |
| ---: | --- | --- |
| 1 | Inventory and equipment | Durability loss, repair costs, merchant buyback, equipment and avatar bonuses, slot and equip restrictions. Check item and gold totals after reconnecting. |
| 2 | Player trading | Invite, accept, exchange items and gold, confirm, cancel and disconnect. Verify both inventories and prevent duplicate transfers. |
| 3 | Pets and mounts | Summon, ride and dismiss horses and transports. Test pickup pets, feeding, pet equipment, inventory and revival. |
| 4 | Alchemy | Elixirs, enhancement, lucky powder, magic stones, blue options and dismantling. Check success and failure costs and saved item attributes. |
| 5 | Combat and skills | Damage formulas, status interactions, targeting, overlapping skills, hit timing, PvP and multiplayer synchronization. |
| 6 | Quests | Complete regional and dungeon chains. Resolve unreachable objectives and prerequisites. Add repeatable, daily and event rules with correct reset and reward limits. |
| 7 | Player economy | Stalls and consignments, listing fees, purchases, cancellation, expiry and collecting sale proceeds. Verify seller and buyer balances. |
| 8 | Parties | Invitations, recruitment, both XP modes, loot distribution and party monsters. Test distance, eligibility, leaving and reconnecting. |
| 9 | Guilds | Storage, guild progression, SP donations, emblems, alliances, wars and voting. Enforce permissions and synchronize changes across members. |
| 10 | Jobs | Hunter and Thief selection, aliases, progression, job equipment, trade shops, NPC thieves and Hunter escort XP. Check saved job state at character selection and in the world. |
| 11 | Academy | Recruitment, Academy roles, apprentices, graduation, honor points and rewards. Verify eligibility and prevent repeat claims. |
| 12 | World content | Dungeon access, possible job restrictions, Unique spawn and kill notices, instances, teleports and spawn accuracy. Verify region changes and return paths. |
| 13 | Endgame | All matchmade activities, fortress wars, capture events, arenas and progression. Verify entry, scoring, completion and rewards. |
| 14 | Server management | GM commands, configuration, monitoring and administration. Verify role checks and audit records. |
| 15 | F10 Item Mall | **Last and deferred.** Wait for the owner's official-client walkthrough before implementing. Preserve existing handling. |

## Evidence behind the priorities

The following baseline comes from the initial team snapshot. Update the linked audits when behavior changes.

- The [request review](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/official-request-review.md) found 181 candidate request IDs, with 109 needing manual routing review. These counts measure the scan's coverage. Check the [triage notes](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/official-request-triage.md) and the current handler before concluding that a feature is missing.
- The [merchant audit](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/npc-merchants.md) covers repairs and buyback. Pet and summon purchases and some currency rules remain open. The [consignment handler](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/silkroad-agent/src/game/social.rs) currently returns an empty list.
- The [quest audit](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/npc-quests.md) found **733 of 1,248 quests available (58.8%)**. 24 more wait behind a locked chain. The other 491 have no rule: 252 are above level 110, and the index has the reason for each. Use the [quest index](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/quest-coverage.tsv) to choose a chain.
- The [skill report](https://github.com/peperonikiller/Silkroad-RS-Emulator/blob/main/docs/skill-parity.md) separates packed-data coverage from observed behavior. Verify timing, damage, effects, audio and affected players during play.

## Tracking an individual feature

Link the issue or pull request to the [shared tracker](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/1). Copy these checks into that work item. Mark a check inapplicable only with a brief reason. Leave untested steps open.

- [ ] Reproduce the interaction on the local server and document the expected official behavior.
- [ ] Implement the server and shared protocol, including rejection paths and regression tests.
- [ ] Verify the visible result in the official 1.696 client and compare the server state.
- [ ] Verify persistence after reconnecting and both participants' views for multiplayer actions.
- [ ] Integrate the same behavior into the Rust client and repeat the scenario against the verified server revision.
- [ ] Link both revisions, record tests and outstanding blockers, and update the tracker.

## Dividing work among contributors

Suggested areas are protocol and official-client verification, inventory and the economy, NPCs and world content, and combat and multiplayer. Coordinate ownership in the tracker before editing shared packet or persistence code. Link dependent pull requests and merge server changes first.

Keep this file available in both repositories for agents working offline. The server roadmap is the reference for priority changes. Update the Rust copy in the same change and keep live progress in the shared tracker.
