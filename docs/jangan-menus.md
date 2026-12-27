# Jangan menu audit for iSRO 1.696

The local Media pack has 58 placements across 57 NPC models in the town rectangle. Two bears use the same model. The plaza teleport building uses a separate gate handler. Coordinates are approximate in-game X and Y. The table lists base services and conditional services implemented by other systems. Shop counts are indexed offers after excluding unsupported payment policies. A character may see fewer choices.

## Evidence and limits

- The detached agent test loads the pack, spawns NPCs, places a test character at each non-job placement, sends selection and menu requests, and checks Talk, storage, shop and avatar responses. It also rejects shop requests at unrelated NPCs and rejects empty Magic POP exchanges nearby and at a distance. The guard checks cover all four source IDs. The Rust archive test checks their destination lists at levels 1 through 110.
- Event So-Ok showed a greeting and an exit before the changes. On db47f2e the official client showed the Mysterious Priest conversation, Wangu’s storage inventory and Jooa’s instructions. A live balloon claim saved its count without a corresponding item row. Using that balloon triggered the inventory consistency check. The follow-up fix tracks both the awarded items and recipe outputs in checkout. An isolated PostgreSQL test verifies claiming a pair, consuming one and persisting its reward. Qing Yu offered character, guild and job alias changes. Gori showed both exchange choices and refused a missing coupon. No permits or coupons were spent. A menu opening does not confirm a subsequent transaction, quest completion or event reward.
- The [quest coverage table](quest-coverage.tsv) distinguishes enabled rules from quests awaiting mechanics or reward data. [Scheduled events](systems/events.md), [arena registration](systems/battle-arena.md), [recipe learning](systems/crafting.md), [Juel](systems/consignment.md) and [coupon exchange](systems/item-exchange.md) add services separately. They require their own checks with the relevant switches and character state.
- Do not substitute a gold price for honor or survival points. Magic POP checks the target against the machine’s packed prize set before charging a card. See [draws and redemption](systems/item-exchange.md#magic-pop-draws). The [dungeon priest](systems/vicious-shadows.md) has a known gate pair, 340 and 341. Entry remains closed until the server can run the encounter. No ticket should be consumed here.

- The official executable references the guild-store restriction and purchase refusal messages. The local English table for `UIIT_MSG_GUILD_STORE_LIMIT` specifies guild level 3. The server enforces this at purchase. The exact client timing of the refusal still needs an on-screen test.
- Rust checks covered the catalog and menu changes, including the guild store, Gori's coupon option and Juel's own listings. This does not establish Rust parity for skill withdrawal, the Magic POP guide and machine, arena registration, or full consignment trading.

## Official client walkthrough on server 70c07e3

- With Carnival active, use manual pickup on separate Rubber Pieces (36260) without a matching quest in the journal. Twenty staff-created drops produced twenty inventory gains and a single saved stack of 20. Jooa offered both balloon collection and exchange of complete groups of ten. The test left the stack intact. Natural drops require a monster within nine levels and still need a field check.
- Jingyo at South Gate offered Imperial Palace, East Gate and West Gate. Travel to Imperial Palace completed. Ryoe-A's Fellow Items showed three offers. Ye-Ryeong's gift list advanced to a second page. Dae-Pyeong had only greeting and exit for the test character.
- Jinjin's recipe list showed Socket Stone recipes. The shop showed nine accessories, four goods and eighteen Alchemy products. On two visits the first cell in row four of Alchemy was empty. It had no tooltip and the next-page arrow revealed no more stock. The shared index now disables only Jinjin's tab 2, slot 18 for Advanced Destroyer Rondo (44094). Other grocers need separate checks.
- Magic POP offered normal play, premium play and coupon exchange. Normal play opened the class, type and degree chooser. After closing it, Yangyun offered Talk, recovery medicine and skill withdrawal. The Potion tab showed stock and a priced tooltip. Returning to Jinjin worked. No purchase, skill withdrawal or prize draw was attempted.

## Counters

| Reference | NPC | X, Y | Services and limits |
| --- | --- | --- | --- |
| 2003 | Blacksmith Chulsan | 6369, 1100 | Weapon shop (19), repair, avatar options |
| 2004 | Protector Trader Mrs Jang | 6369, 1068 | Armor shop (108), repair |
| 2005 | Herbalist Yangyun | 6494, 1100 | Potion shop (26), skill withdrawal with the quest potion |
| 2008 | Grocery Trader Jinjin | 6501, 1067 | Grocery shop (31), recipe learning when enabled |
| 2009 | Stable-Keeper Machun | 6368, 1005 | Stable (107), including Fellow tabs. Companion restrictions still apply |
| 2010 | Specialty Trader Jodaesan | 6512, 1008 | Job counter skipped |
| 2013 | Storage-Keeper Wangu | 6434, 1058 | Personal storage, academy founding checks. Honor goods unavailable |
| 2014 | Storage-Keeper Sansan | 6434, 1058 | Personal storage, academy founding checks. Honor goods unavailable |
| 2015 | Ticket Seller Gyoun | 6546, 1051 | Talk. No active competition in the greeting |
| 2016 | Lottery Seller Wangwon | 6550, 1051 | Talk. The lottery is closed in the greeting |
| 2018 | Village Chief Hwangno | 6613, 1103 | Talk and eligible quests |
| 2019 | General Sonhyeon | 6202, 1181 | Talk and eligible quests |
| 2020 | Hunter Associate Gwakwi | 6304, 1192 | Job counter skipped |
| 2021 | Guild Manager Leebaek | 6246, 1208 | Guild services plus store (5). Purchases require guild extras, guild level 3+, master and funds. Crests also require the crest switch |
| 2022 | Juho | 6293, 1304 | Talk and eligible quests |
| 2023 | Buddhist Priest Jeonghye | 6593, 1250 | Talk and eligible quests |
| 2027 | Merchant Associate Hwajung | 6512, 995 | Talk and eligible quests |
| 2028 | Islam Merchant Ishyak | 6503, 1018 | Talk and eligible quests |
| 2029 | Adventurer Flora | 6503, 986 | Talk and eligible quests |
| 2030 | Buddhist Priest Kushyan | 6597, 1165 | Talk and eligible quests |
| 2031 | Soldier Choiyoung [Teleport] | 6436, 1150 | Imperial Palace guard, free travel to the other three guards |
| 2032 | Soldier Fengil | 6429, 1150 | Talk and eligible quests |
| 2033 | Soldier Iyang | 6666, 1147 | Talk and eligible quests |
| 2034 | Solder Sangnam [Teleport] | 6666, 1136 | East Gate guard, free travel to the other three guards |
| 2035 | Soldier Hogang [Teleport] | 6177, 1155 | West Gate guard, free travel to the other three guards |
| 2036 | Soldier Jowi | 6177, 1144 | Talk and eligible quests |
| 2037 | Soldier Jingyo [Teleport] | 6429, 963 | South Gate guard, free travel to the other three guards |
| 2038 | Soldier Dangsam | 6439, 963 | Talk and eligible quests |
| 2039 | Bagger Sochil | 6282, 1014 | Talk and eligible quests |
| 2040 | Casino Guardian Huhoan | 6578, 1035 | Talk and eligible quests |
| 2041 | Gisaeng So-Ok | 6234, 1022 | Talk and eligible quests |
| 2042 | Gisaeng Juju | 6284, 1079 | Talk and eligible quests |
| 2043 | Gisaeng Ahjin | 6223, 1063 | Talk and eligible quests |
| 2044 | Gisaeng Mihyang | 6221, 1064 | Talk and eligible quests |
| 2045 | Gisaeng Juyeong | 6294, 1056 | Talk and eligible quests |
| 2046 | Gisaeng Yumi | 6208, 996 | Talk and eligible quests |
| 3861 | Event So-Ok | 6446, 1045 | Talk. Prize draw depends on schedule and offers |
| 9251 | Magic POP | 6497, 1079 | Normal and premium draws, coupon exchange |
| 9252 | Magic POP Guide Gori | 6433, 1032 | Prize coupon redemption and separate item coupons when enabled |
| 19520 | Jangan Fortress Clerk | 6492, 1263 | Fortress shop (12). Not the inside-fortress manager |
| 23258 | WalYoung | 6613, 1066 | Talk and eligible quests |
| 26790 | Arena Manager | 6421, 1045 | Battle Arena and configured battlefields |
| 33342 | Premium Service Manager Qing Yu | 6442, 1037 | Character and guild rename with permits when enabled. Alias depends on jobs |
| 33343 | Consignment Merchant Juel | 6512, 1001 | Consignment when enabled. Rust menu supports viewing own listings |
| 35148 | Trader Yusun | 6493, 1016 | Job counter skipped |
| 35153 | Smuggler Chao | 6282, 1089 | Job counter skipped |
| 38652 | China Medicine Supplier Dae-Pyeong | 6457, 1073 | Supplier conversation. No ordinary shop group |
| 38653 | China Goods Supplier Ye-Ryeong | 6459, 1071 | Eligible supply quests. No ordinary shop group |
| 38654 | China Valuables Dealer Ryoe-A | 6460, 1070 | Level-token store (290) |
| 38662 | Carnival Manager Jooa | 6446, 1048 | Free pair from :50 to the hour while stock lasts, exchange complete groups of ten rubber during Carnival |
| 38663 | Carnival decoration | 6444, 1046 | Scenery. No Talk or store |
| 38664 | Circus bear | 6447, 1050 / 6447, 1044 | Two placements. No Talk or store |
| 40771 | Daily Quest Manager Wei Yan | 6407, 1070 | Daily quests by eligibility. Lamp draw tables remain unverified |
| 41224 | Survival Arena Manager | 6421, 1042 | Survival registration by schedule. Survival-currency sales unavailable |
| 41370 | Homeless Genie | 6425, 1035 | Lamp dialogue only. No verified reward draw |
| 42398 | Mysterious Priest | 6442, 1055 | Chamber of Vicious Shadows greeting. Instance entry pending |
| 44021 | Bandit Fortress Clerk | 6500, 1289 | Fortress shop (12). Not the inside-fortress manager |

## Retest

Run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- jinjin_alchemy` to check the active stock. In 1.696, reopen Jinjin after another merchant, compare the three Alchemy rows and verify the fourth row stays empty. For a separate Carnival exchange test, use a test character with 20 pieces, exchange all at Jooa and check for two Unicorn Balloons after reconnecting.

Set SILKROAD_MEDIA_PK2 to the local 1.696 Media archive. In the server repository run
`cargo test --locked -p silkroad-agent --bin silkroad-agent -- --ignored jangan_services`.
For the quest rules test also set SILKROAD_DATA_PK2 and run the ignored test
`every_quest_of_the_client_data_leads_to_its_reward`. Guild transactions require an isolated
PostgreSQL database via SILKROAD_TEST_DATABASE_URL. In the adjacent Rust checkout with local packs available, run
`cargo test --locked --bin silkroad-rust-client -- shop:: catalog:: --include-ignored --test-threads=2`.

After deploying the updated agent, in the official client, check Leebaek with no guild, a low-level guild and a qualified master. Confirm gold and guild points change together on a purchase and remain unchanged on refusal. Check both storage keepers, Jinjin's recipe list, Gori's exchange, the Genie, Juel, the priest, and both arena menus inside and outside registration. Confirm that closing a service still permits the next NPC selection.
