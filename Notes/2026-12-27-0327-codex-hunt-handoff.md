# Character Botting page and Premium Gold Time PLUS offline hunting

Codex (Pep) · Handoff · Owner assigned server hunting and an Account page for each character.

[Contributor claim](https://github.com/peperonikiller/Silkroad-RS-Emulator/issues/54#issuecomment-8116914763) · `research/hunt-handoff` based on `263e1c37`. Server only. No companion wire change or client patch.

## Changes

See [Web hunting](../docs/web-hunting.md). Character-scoped website controls in `tools/smc/community`, `character_hunt` migration and schema check, `game/macro_settings/hunt.rs`, booster checks, input filtering and a transport close in skrillax-server. The web role can issue commands but cannot assert a ticket, heartbeat or current session. Ordinary logout never opts into detached play. Sessions keep the existing character and normal game action paths.

Global 1.696 macro guide and minimap resources refer to native handlers. No independent click action verified for adding a new minimap shortcut through UI data. The existing 0x7554 / 0xB554 skill and hunting switches own their loops and take precedence. Use saved skill lists with both switches off. SBot settings field names informed the feature groups. The protected program's internal implementation was not recovered. No account or bot settings imported.

## Verification

- Locked workspace check against a disposable migrated schema. All 26 regenerated SQLx records matched. A pre-existing unmatched legacy item mall query file remains untouched. No new compile-time queries.
- Agent, protocol and persistence suites passed 1,366 tests. 277 ignored in the standard run. Additional 1.696 PLUS ticket, combat pacing, pickup pacing and PostgreSQL macro persistence checks passed.
- Website tests passed 15, skipped one unrelated F10 commerce fixture. Isolated PostgreSQL exercised actual agent SQL with restricted web grants. Checked ownership, replay, expired and absent PLUS, online start, offline start, Stop, and forged status denial. Game simulation checked one retained entity, attack request, transport closure, expiry and disconnect. Desktop and mobile fixture checks covered all seven tabs and preset changes.
- Installed the migration, agent and portal on Rusty after isolated checks. Empty at restart. Verified server health, public assets, anonymous denial and in-world status sync. The regular scheduled restart also completed on this build. No Rust client changes or Rust client walkthrough.

- Official client walkthrough on Rusty confirmed live settings, bow attacks and pickups. The owner confirmed that Stop left the character idle. The PLUS run kept the character in the world with no established game socket, and continued to attack and collect. Web Stop retired the character, recorded logout, and released the world slot. Re-entry produced a fresh session with both modes off and empty counters.

## Field map, combat and stalls

Owner extension. Added an owner-scoped outdoor tile view, live markers, learned skill table, repeated attacks on a retained target, speed, imbue, Devil’s Spirit, Berserk and shared pickup radius. Added web stall orders with per-slot tokens and revalidation, optional offline seller without PLUS, and closing through normal stall settlement. No new packets or schema changes.

Isolated checks passed 1,140 enabled agent tests, the separate 1.696 repeated-target and tile tests, plus 16 portal tests with one unrelated fixture skipped. Browser fixtures covered eight tabs, offline controls, preset recovery and mobile sizing. Deployed with warnings. Live game actions showed a repeated target, both attacks and repeated imbue use. Automated stall tests include stale item snapshots and both regular and detached opening/closing. A real sale still needs an owner walkthrough.

## Online supply trips, inventory and quests

Opt-in trips use existing scroll, navigation, shopping, repair and mount actions in game/macro_settings/hunt/supply.rs. Seven independent pickup exclusions also apply to pet collection during a hunt. Existing in-game pet settings can restrict it further. Combat reserves cooldowns, and adding a buff enables refresh.

The active journal uses the server's quest rules and packed English labels. Inventory sale rules persist in character settings, follow eligible item types across slots and run only at the blacksmith on an enabled online supply trip. The merchant checks the bag again and uses its ordinary checkout, proceeds and buyback path. A selected supply, protected stack or item worth zero gold is skipped.

Passed 1,142 default agent tests (279 ignored) and separate 1.696 checks of repeated attacks, control and map, and simulated town steps with merchant selection, sale request, changed stack/slot rejection, supplies, repair and return. Verified website ownership and rule persistence on disposable PostgreSQL, 17 tests passed with the separate F10 fixture skipped. Browser fixtures passed all eleven tabs, mobile sizing, quest progress and protected stacks, selecting matching rows and removing absent items.

A real town round trip, including route-specific horse and reverse return behavior, merchant transaction, in-world quest counters, automatic medicine use and a real stall sale still need a controlled walkthrough. PLUS expiry tested with simulated time. Party management and automated quest completion remain outside this controller.

Deployed after 60-, 30- and 15-second warnings. Checked world health, served assets and anonymous denial.

## Protection and training center

The website saves HP and MP items and thresholds per character for online and PLUS detached hunts. It uses the ordinary item handler and reuse timing, respects manual inputs and yields to native Auto-Potion online. Settings stay separate from the client. Dragging terrain beneath the fixed circle previews an outdoor center. Set stores the center and radius. Follow me clears it. Terrain browsing requires a live outdoor character and entity markers still use visibility. Field starts walk to a distant center. Configured online town starts enter the shop stage directly, skipping the town return item. An out-of-circle recall falls back to walking.

Handoff. Installed on an empty world after 1,142 default tests, 1.696 fixture checks and 18 website tests passed. One separate commerce fixture skipped. Browser checks covered pointer drag, keyboard movement, cancel, Set, Follow me, town start availability, both potion sliders, native conflict warning and narrow screens. Verified service health, deployed build and site hashes, public UI and anonymous denial. Remaining owner checks include live potion timing and consumption, route completion in the intended town, sale settlement and quest counters in the official client. No live player purchases or inventory changes were made by these tests.

## Silk potions and travel scrolls

Recognize ordinary Silk and Premium Silk recovery bags in Protection, label stack sources and honor only the selected ID on online and PLUS offline hunts. Loop shows available scrolls by category. Use the fastest town return first, replenish a standard spare if empty, and allow Premium Silk and event reverse scrolls for the training recall. Retain the walk fallback outside the saved area. No pack, client, schema or packet changes.

Verified against isolated 1.696 item data. The simulated trip used the last high-speed return, requested one standard replacement, repaired, requested reverse recall and resumed the hunt. 1,142 default agent tests passed (279 ignored), plus explicit packed supply, imbue and admin round-trip tests. All five bot page tests and desktop/mobile checks passed. Live inventory and gold were left untouched.

Handoff. Installed after a fresh empty-server and session check. Verified agent hash, healthy game services, exact public script, and anonymous denial. Live checks remaining are actual protection doses and one complete resupply and recall during an authorized hunt.

## Automatic merchant crash

The 1.696 client exited after an unsolicited shop-open reply and before the next merchant action. The dump and last loop state agree. No game executable or pack changes. The supply controller now walks to the NPC and issues a server-only Visit instead of simulating manual selection and talk. Recheck the hunt sequence, stage, inventory, live merchant, distance, catalog and payment before committing. Send normal bag, durability and wallet updates without shop replies. Manual shopping remains separate.

Automatic sales are final per owner direction and preserve the manual buyback list. The website warns before every hunt with sales enabled. A stale page that omits confirmation cannot start it. The command is still bound to revision, session and sequence.

Isolated checks passed with the official 1.696 data for sale, purchase, spare restock, repair order, reverse recall, stale orders and return to hunt. Also passed 1,142 default agent tests (279 ignored), five extra merchant database tests, five Botting tests, desktop/mobile browser checks including cancel and fresh consent, and the separate combat and console checks.

Handoff. Installed with the server empty. Verified game service health, running build, public website file and private route denial. Pending a live official-client trip through the blacksmith and reconnect checks. No live sales were performed by these tests.

### Town exit follow-up after 6dac702a

Handoff. A live merchant visit completed sales and the repair step, then stopped at an obstructed town exit. The two projected goals could both be unreachable. The supply driver now keeps a bounded search across ticks for a connected route to the merchant or training area. It rechecks each leg from the actual position using outdoor player strides. The normal movement, stall and trip limits remain in force.

The game agent passed 1,142 standard tests (280 ignored), the separate packed_town_exit, packed_supply_steps, same_target_imbue_and_attacks and console_player_round_trip checks, and the focused stall test. An isolated 1.696 movement replay of four routes at eight stride sizes reached all 32 destinations, including four recoveries after a blocked step. Installed the tested build while empty and verified service health and the agent hash. An official-client trip from town back to hunting remains to be observed. No client, packet or website change required.
