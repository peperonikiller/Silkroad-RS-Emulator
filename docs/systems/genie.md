# Daily Quest Manager and Homeless Genie

![Gold lamp guide shortcut](genie-guide.svg)

## Official data and server choices

Global 1.696 and 1.697 provide 35 town quests, seven hunting bands, the localized conversations and the lamp items. The first five Daily Quest Managers offer their own entries. Turn-in uses the shared manager list. One character can have one active lamp mission, with a shared daily completion limit at midnight UTC across all quests. The accepted quest determines the monster band. The character's current level determines the reward degree at exchange.

| Level | Degree |
| --- | --- |
| 71–80 | 8 |
| 81–90 | 9 |
| 91–100 | 10 |
| 101–110 | 11 |
| 111–120 | 12 |
| 121–125 | 13 |
| 126–140 | 14 |

Global stops at 130. The extension through 140, the one percent Dirty Lamp roll and the one percent rare equipment roll are local rules. The remaining 99 percent of exchanges award a magic or attribute stone. Only active pack entries of the matching degree qualify. Gear respects race and sex. The available rare tiers vary by degree.

A successful roll commits item 41436 and journal credit together. The manager exchanges that lamp for 41440. A character with an unspent winter boss cleaning credit and spare space may receive an additional Dirty Lamp at completion. So-Ok consumes the spare and one credit in a separate exchange after the mission ends. A full bag preserves the credit. See [seasonal events](seasonal-events.md).

Homeless Genie takes one lamp per confirmation, preferring earned lamps over 41385 (10 Normal Silk) and 41401 (10 Premium Silk). A changed lamp type invalidates the offer. Each lamp occupies a slot until redeemed. An exchange replaces it in place.

## Magic Lamp web shop

The lamp below the minimap opens `/genie`. Serve the page directly over HTTPS so the embedded browser can exchange the ticket appended to the private Media fragment. The script replaces the game link in browser history and posts the ticket once to `/community/lamp`. An opaque window ID plus a separate HttpOnly cookie identify the active character. Each read checks the current game session, and each spend checks again at the database. A missing or expired game ticket cannot fall back to another website login. The Rust client and ordinary browsers without the game fragment continue to use the website account. Both flows keep the Premium Silk wallet, Item Chest and single-use order confirmation. The daily guide remains available from the room via `/community/lamp-guide`.

Apply `tools/smc/community/lamp.sql` as the schema owner after `silk.sql` and before restarting the website. Sync the Media item lookup for the configured shard. Check that `road_lamp_pool(1)` returns seven rows on Rusty. The new functions and tables are additive. Reverting the web files preserves all balances and receipts. No game process restart or new packets are required.

The [2011 guide](https://www.silkroad4arab.com/vb/showthread.php?mode=threaded&p=3967715) describes Premium Silk, lamp rooms, storage and NPC coupons. RustyRoad uses 10 Premium Silk per account-bound Cleaner and one Cleaner per wish on its single shard. Local odds are 1% for the selected degree 12 rare equipment coupon, 9% for an enhancer coupon, and 45% each for HP+1000 and MP+1000. No official odds were verified. Each draw creates one Web Gacha entry (source 2). Use the [Gori exchange](item-exchange.md) for coupons. The daily lamps and Magic POP cards have their own rules.

Test purchases with the restricted website role on a disposable database. Set `LAMP_TEST_OWNER` only for the isolated QA database with a name starting with `qa_lamp` and run `node --test lamp.test.mjs` from the community directory. With local `SILKROAD_MEDIA_PK2`, run `cargo test -p silkroad-agent web_lamp_rewards_reach_the_bag_once -- --ignored`. Verify the UI separately in both clients.

## Daily guide

Publish a pinned Help & Guides post with a staff character byline and the title **Genie's Lamp and the Daily Quest Manager**. Keep that title stable. The portal finds this public topic by title and falls back to Help & Guides when unpublished. The older browser gets the same topic rendered on the server. The shortcut uses the existing client mount point and no new packets.

For the private 1.706 media delta, render the original SVG at 32 × 32 in the existing webgacha2_0 texture format. Set WebMagicLampAddr to the portal hostname followed by `/genie#guide`. The fragment keeps client-appended parameters out of HTTP requests. Use fixed HTTPS shop settings matching the launcher. Translate UIIT_STT_MAGIC_LAMP in textuisystem_5500. Preserve all unrelated entries. The optional plain HTTP compatibility redirect to HTTPS must drop all query parameters. Keep game data and launcher payloads outside Git.

## Verification

Run the default agent tests, then the lamp and genie tests with the private Media and Data packs and disposable PostgreSQL. Run the full schedule tests serially with both packs in the same directory. Verify both Silk orders and repeated order rejection in a disposable shop. Check the guide as a public visitor and a legacy browser. The final player check starts with the launcher, then the guide shortcut, one daily hunt, manager turn-in, relog and one free exchange. Leave live F10 transactions for the owner.
