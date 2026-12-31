# NPC merchants on 1.696

## Regenerating the shop catalog

Run `python tools/npc_shops.py <extracted-textdata-directory>` at the emulator root. The script reads the Media directory `server_dep/silkroad/textdata`. Both binaries embed `silkroad-agent/data/npc-shops-1696.tsv`, so rebuild both after changing the file.

The generator resolves each NPC's shop groups, tabs, goods, packages, component items and payment policies. The protocol addresses the tab by flattened file order and the slot by the explicit goods index. Filtering a row must preserve both numbers. For consumables the component's Data column gives units per package, with zero meaning one. On equipment it describes durability.

| 1.696 catalog rows | Count |
| --- | ---: |
| Gold | 3,448 |
| Level tokens | 1,680 |
| Gold and one or two other currencies | 672 |
| Coins of the survival arena | 4 |
| Excluded from purchasing | 371 |

The first five columns are NPC reference, tab, slot, product reference and primary price per package. The next five are tab label key, payment item reference, units per package, upgrade level and any additional payments. Currency 0 means gold. Currency -1 disables a row. Additional payments use comma-separated `item_id:amount` entries.

Policy bits 8192, 16384 and 32768 correspond to the three level token tiers. The token exchange NPCs 38655 and 38656 offer the next tier for three tokens of the prior tier. The assignments of policies 64–512 to the four SD token tiers, 1024 to arena coins, 65536 to the solo coins and 131072 to the party coins of the survival arena, as the Korean names of the four titles say follow the corresponding regional shops and item tables. Verify these assignments in a live trade before treating them as confirmed.

Transport scrolls and trade goods are enabled only together with the `companions` switch. Goods go into a transport and never into the bag. See [companions](systems/companions.md).

Unsupported rows include other summon layouts, and most guild point costs. The honor goods of the storage keepers cost gold and honor points, see [Academy](systems/academy.md#honor-shop). Five guild goods are supported. The recall scroll and four crest goods cost both gold and guild points. The purchase checks guild level 3 or higher and master rank. See [guild extras](systems/guild-extras.md). There is no fallback from a missing currency to gold. The agent accepts sales only from bag slots and checks the amount against the stack.

## Fellow Items

Machun (2009) uses tabs 0 and 1 for vehicles and pills. His separate Fellow Items entry exposes Aggressive, Defensive, Buff and Consumables at indices 2 through 5. Seven vendors share this group. The three gear tabs each contain 24 single-item offers, all priced in gold.

The 1.696 reader at `01062996` branches on item category 5. It reads the same data64, upgrade, variance, durability, magic and binding fields as equipment at `0106247D`. Use that inventory shape for the backpack and storage. Fellow gear has no player equipment slot. A pet wears it, see [fellow pets](systems/fellow-pets.md). The world-drop representation is separate work.

For a live check, buy a 495 gold charm in each gear tab, verify one new bag item per purchase, reconnect and open storage. Confirm the item and balance after each step. The packed catalog and purchase/reload tests cover the local logic. The purchase and storage steps still need a live check.

For first-degree Fellow items, the installed official client (1.706) shows different durability limits from the raw fields 63 and 64. The agent uses the observed ranges only for matching first-degree rows. The raw combat fields stay intact.

| Item | Raw fields | Durability at roll 0 | Durability at roll 31 |
| --- | --- | ---: | ---: |
| Charm | 100, 44 | 61 | 74 |
| Scale | 100, 133 | 183 | 224 |
| Tattoo | 100, 133 | 183 | 224 |

The Scale of Bravery shows 204 at roll 16, consistent with the ordinary five-bit interpolation. At roll 0 and 70 durability, a level 80 owner should pay 113 gold and see 183/183 after reconnecting. A second repair should cost nothing. Higher degrees need separate measurements.

## Packet checks

Ghidra's 1.696 inventory dispatcher at `00876440` selects `00876FE0` for purchase and `00877D00` for sale. The purchase fields are tab and slot bytes, a 16-bit count and a 32-bit NPC ID on requests. The reply has a destination list in place of the NPC ID. The sale reply adds one byte after the NPC ID. The byte gives the new sale history length, from one through five. The client at `00860AC0` drops the oldest entry at capacity and skips `FF`. The UI references the list by zero-based index (`0085F7A0`, `0085C810`).

### Stack totals and fixed packages

When payment empties a token stack, the agent sends `B034 01 0F <slot> 00` before reporting the purchase. Quest item removals use the same shape. In 1.696 `00D9C7A0` calls `00D97E60` in response mode. The `00876440` dispatcher selects `00877140`, which reads the source slot and a second byte. The old reply stopped after the slot. The game server uses zero to take the normal removal path in `00DAC660`. The exact native reason values for these two actions still need a live capture. Reason 3 triggers an extra handler.

Run `server_removal_includes_the_native_reason_byte` and `mixed_payment_spans_token_stacks_and_reuses_a_freed_slot`. Compare a full token payment, a partial payment and a quest turn-in in both clients. Verify the empty cell, any replacement product, remaining tokens and the bag after reconnecting. Partial payments still report the updated stack through the existing pickup response.

The 1.696 reader at `00D9C7A0` treats ordinary consumables with component Data zero differently from fixed packages. For the former it reads only the first destination. The shop branch of `00DAC660` passes the reply count to `01065F90`. The slot writer `00B53250` copies that amount through `0073FF70`. A purchase of three potions into 47 therefore sends 50. Only the three new potions are charged.

For positive Data the same reader iterates once per purchased package. `00876080` reads a byte count and all slot bytes. Each iteration then reads its own rent record through `01063120` and copies the fixed contents into the specified slot. The agent reserves a separate empty slot for each package after planning token deductions. One unavailable slot rejects the entire transaction. The existing limit of one stack's worth of units per order remains in effect. The two clients need matching server and Rust revisions for the changed response.

In the official 1.711 client at Herbalist Yangyun (NPC 2005, tab 0, slot 0), start with 10,000 gold, 47 HP Recovery Herbs in slot 48 and all 31 other bag slots filled with 50 Small MP Recovery Potions each. With every slot occupied, orders of four, three and one herb showed "The inventory is full." The saved count and gold stayed unchanged. Selling the stack in slot 17 for zero gold freed one cell. Buying three herbs then left slot 17 empty, raised slot 48 to 50 and reduced the balance to 9,820 gold. The client and database agreed after reconnecting.

The server test `potion_purchase_fills_the_last_stack_and_charges_only_for_new_units` checks that purchase with a free cell and with every cell occupied. A direct call to the merchant with a full bag accepts three, refuses four and refuses another three after the stack fills. The UI result alone does not establish whether the full-bag requests reached the server. Set `SILKROAD_MEDIA_PK2` and `SILKROAD_TEST_DATABASE_URL` for this opt-in check. It uses temporary PostgreSQL tables.

The 1.696 UI check is pending. Also test NPC 38655 tab 9 slot 4 with 14 tokens of type 38990. Buy two packages and check for two separate stacks of ten items of type 39019. Repeat with insufficient room after token deductions. Compare counts and costs after reconnect.

### Zero-gold sales and protected items

Transport cargo stays in the job trading system. Verify binding, NPC permission, quest exclusions and atomic buyback with the packed-data test 'bound_and_quest_sales_restore_the_exact_item_and_gold'.

For a bag sale (`7034/09`), Media column 17 must allow NPC sales and column 31 must contain a valid price. Zero is a valid price. Column 16 controls player exchange independently. A bound item can therefore be sold to a merchant without enabling player exchange. The agent refuses quest items at every price. Pet food and equipment follow the ordinary item rules.

A used pickup or attack pet scroll can be sold only with companions enabled, the pet dismissed and its bag empty. The agent verifies ownership, scroll and model, checks for pending changes and checks the saved bag again in the transaction that removes the pet and scroll. The sale is final. The agent sends the normal slot removal (`B034/0F`) after commit. The 1.696 client adds an icon to buyback even for a sale reply with index zero. Unused scrolls, transports, unreadable pets and pets waiting to resume stay protected.

An ordinary free sale takes a normal place in the five-item history. Buyback (`7168`) costs zero and still requires a free slot. Neither operation changes gold. The one-gold adjustment for repair restrictions applies only to positive prices. Transport cargo keeps its separate price checks.

Eligible pet sales use the same per-unit resale field as other items. In the local 1.696 test, the Grey Wolf Summon Scroll (7488) paid 350,000 gold after dismissal. The White Wolf (10123) and Rabbit (10366) each paid zero before the local resale floor below. None appeared in buyback.

At Balbardo, compare a Lacerta Bronze Staff (10960), bound HP potions (24610), ordinary HP potions (5) and a paid potion (7). Check the quoted price, wallet, stack, sale history and restored item. Try an unused rabbit scroll (10366) and a quest item (10128). Both must remain in the bag without changing the wallet or history. Try two used, dismissed rabbits, one empty and one carrying an item. Only the empty rabbit should disappear. Reconnect and verify the saved items and pet records.

### Saving purchases, sales, buyback and NPC repairs

The agent keeps the proposed bag, gold, sale list and replies private until PostgreSQL commits. It waits for earlier writes, checks the character owner, wallet and each affected slot, then saves all changes together. An empty destination must still be empty. Other requests that would change the bag are blocked while saving. A disconnect can save health and location without overwriting the wallet. The next login waits for the result. Sale history still expires at logout.

After commit the agent sends any token deductions before the purchase, the restored item before the buyback acknowledgement, or the durability changes before the repair acknowledgement. A known rollback leaves the session unchanged and uses the request's failure reply with busy code `181E`. A stale snapshot or an uncertain commit requires reloading the character. This recovery behavior is server policy. Native 1.696 uses `B168` at `00E050C0` and `3052` at `00DDB4C0`. The special unrepairable item response at `00C893D0` uses `B03E 02 11 1C`. It does not establish the message shown for a database failure.

Run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- inventory::checkout --include-ignored --test-threads=1` with disposable `SILKROAD_TEST_DATABASE_URL`. Tests cover held replies, occupied destinations, payment rollback, stale state, sale, buyback and a disconnecting character's queued save and reload. On an isolated host, delay the write and verify both clients see no gold or item change before commit. Reject a write and check the busy message, unchanged gear, tokens and buyback list, then reconnect. These live checks remain open.

### Buyback

The restore controls at `00B49F40` and `00B507E0` call `00884C40`. Request `7168` carries a 32-bit NPC ID and a one-byte index. The agent restores the sale with `B034 01 22` followed by destination slot, sale index and 16-bit amount. Dispatch at `00876440` leads to `00877C30`. Handler `00E050C0` reads `B168` success 1 or failure 2 with a 16-bit error.

The agent keeps the last five sales per player for the login session, oldest first. The player needs a free bag slot and pays the exact proceeds of the sale. Restoring a sale returns the original item, including quantity, upgrade, variance and wear. Reopening a shop or visiting another merchant retains the list. Price, cross-merchant availability and lifetime are local policy pending official-client tests. A stale index outside the current list is rejected. The wire index carries no item identifier.

The restore dialog at `00B49F40` starts with the u64 at item offset `A8`. The item reader `0072D940` fills it from column 31, the NPC resale value. Both the sale and buyback dialogs in 1.696 quote one gold for sellable equipment marked “Repair invalid” (`MATTR_NOT_REPARABLE`). The agent applies this price after checking sale eligibility and records the proceeds for buyback. The Honor repair option (`MATTR_REPAIR`) is covered below. Other adjustments at `00D1E3F0` still need live comparison.

At Balbardo, compare two +2 Sagittarius Long Swords (10775) with variance zero and seven durability. Give one option 65 with value 1. Starting with 9,832 gold, sell the restricted sword and check for 9,833. Buy it back and check for 9,832. Repeat with the ordinary sword for 10,259 and then 9,832. Reconnect and check both swords, their upgrades, options and wear. Run the opt-in `repair_invalid_sale_and_buyback` test with the local 1.696 Media archive.

### Non-droppable items

Rusty pays one gold per unit when a sellable item has a zero quote and its definition prevents public drops or ground loot. This includes character-bound equipment and account-bound Silk items, regardless of personal storage permission. Keep positive quotes and all existing restrictions, including the NPC sale flag, quest exclusions and supported item types. Where buyback is available it costs the amount actually credited for the stack. Neither operation changes binding.

For an official client check, sell two Reverse Return Scrolls (3795) from a stack of five at a regular merchant. Expect three left and two more gold. Buy back the sale with a free slot and expect five scrolls total and the starting balance after reconnecting. Check the wallet separately from the dialogs, which can still quote zero from the local Media archive.

### Honor weapon resale

Character binding prevents player exchange of Honor weapons. It does not prevent the NPC sale when Media enables selling and supplies a price. Keep the binding, magic options, upgrade, variance and durability on buyback.

At Balbardo, use a +2 Dame Blade (23388), variance zero, with seven durability points. Check both confirmations, the wallet after each operation and the item after reconnecting. The 1.696 price depends on whether the Honor repair option is present.

| Stored option 241 | Repairs shown | Sale and buyback |
| --- | --- | ---: |
| Absent | No repair count | 1,080,000 gold |
| Value 1 | 0 | 1 gold |
| Value 2 | 1 | 1,080,000 gold |

Run `honor_weapon_vendor_value` in silkroad-data and `honor_weapon_sale_and_buyback` in silkroad-agent with `SILKROAD_MEDIA_PK2` and `--include-ignored`. This check covers merchant pricing only. Repair charge consumption is a separate operation.

### Repair and wear

The official shop reads capability 4 from the selected NPC before showing Repair and Repair All. The store handler at `00DC776A` tests the option through `00DB6480`, then `00CCAFE0` updates both controls. Send bit 4 in the standard `B045` menu for repair vendors with a shop. Balbardo previously sent `0x40000007` and both controls were missing. The smith mask is now `0x40000017` and the armor shop mask is `0x17`. This is a display capability. The agent still checks the open shop, target, range, vendor and wallet on repair.

Apply `migrations/20261222000001_equipment_durability.sql` before building and restarting the agent. Character and account storage use NULL for full durability and zero for broken equipment. A repair with no changes needs no database write.

Writer `00884D20` sends `703E` with the NPC ID followed by `81` and an absolute inventory slot or `82` for all. Quoting code at `00CC56B0` and `00CC9100` includes equipment slots 0 through 7 and bag gear (`00AE9890`, `00B4D520`). Companion repairs, `703F` and `7547` are separate and remain open. The agent validates the active nearby smith or armor shop and the entire bill before applying changes. A successful repair updates the affected slots with `3052` (slot byte and 32-bit current durability), reports gold and acknowledges the request with `B03E`.

NPCs repair equipment for free through the highest attained level of 72. Reaching 73 enables normal charges even after losing a level. Damage, repairability and the portable hammer still use the base quote. A zero final bill can therefore restore damaged equipment.

In 1.696, REA identifies `PARAM_REPAIRING_CHARGES` at VA `014876D0`. The single-item tooltip path `00C65DE0` → `00C7DD50` → `00C7DEC0` formats repair row 2 as zero below 73. Repair All opens confirmation type 16 for a nonzero base quote and `00BC0120` displays zero under the same condition. Both read the high-water level through `009F4FB0` (updated by `009FB460`). Billing follows those displayed quotes. A live check is still needed for the two dialogs, wallet and reconnect.

For each eligible damaged piece, `010636D0` uses the ordinary repair price divided by maximum durability, with a minimum rate of one. Multiply by the points missing above durability one, then truncate per piece using single-precision arithmetic. Broken gear includes an additional base fee. These prices come from zero-based PK2 fields 27 and 28. The server and Rust client use the same rolled maximum for repair quotes, wear and tooltips.

The 1.696 equipment path from `01060C00` through `0075E730` to `0075EF20`, `00760820` and `00760FB0` interpolates between zero-based PK2 fields 63 and 64 using the low five bits of the item variance. Truncate `low + (high - low) * ((variance & 31) / 31.0f)` after the single-precision calculation. For example, sword 10775 has a range of 47–70. Variance 95 at 63 current durability costs 19 gold to repair. NULL durability reconstructs the maximum including durability modifiers on reload.

The 1.696 “Repair invalid” option (`MATTR_NOT_REPARABLE`) increases maximum durability by 400% once. The item still wears and can break. Single repair rejects it, and Repair All and portable hammers skip it. If only restricted gear is damaged, no gold, hammer or Honor repair charge is spent.

At Balbardo, use a level 95 character with two +2 Sagittarius Long Swords (10775), variance zero and seven durability each. Give only the first sword option 65 with value 1. The tooltips should show 7/235 and 7/47. With 10,000 gold, Repair All should quote 168 gold, leave 9,832 and restore only the second sword. Try a hammer and reconnect to check the balances and durability. Run the `repair_invalid` tests with `SILKROAD_MEDIA_PK2` and `--include-ignored` for the corresponding archive check.

The server deducts one weapon durability point every 100 direct hits landed on the primary target. Every 100 direct hits received, one eligible armor piece or shield loses one point in rotation. These counters are independent and reset on logout. Periodic ticks, misses and additional splash targets do not increase weapon wear. Broken items lose their stat contribution and broken weapons block attacks. This interval is a local balance setting in `game/damage.rs`.

### Maximum durability with a penalty

For a rolled maximum of `base`, combine the signed durability percentages and add `trunc(base × net_percent / 100)` to `base`. In 1.696 a 15% penalty on 47 removes seven points. Applying the percentage to the final total and rounding down leaves the sword one point short even after reconnecting.

At Balbardo, use level 95, 9,832 gold and +2 Sagittarius Long Swords (10775) with variance zero and current durability 7. Set option 80 for the bonus and option 1 for the penalty. Leave the option absent for a zero modifier.

| Bonus | Penalty | Maximum | Repair cost in gold |
| ---: | ---: | ---: | ---: |
| 0% | 0% | 47 | 168 |
| 20% | 0% | 56 | 173 |
| 0% | 15% | 40 | 163 |
| 20% | 15% | 49 | 169 |
| 10% | 15% | 45 | 167 |

Repair the penalty-only sword. Check for 9,669 gold and 40/40 immediately and after reconnecting. Retrying must leave the balance unchanged. Run `durability_truncates_the_combined_change_toward_zero` and the opt-in `repair_penalty` test with 1.696 Media.

### Honor weapon repair limits

On Honor weapons, a missing `MATTR_REPAIR` option allows an ordinary repair. When present, the high word stores the displayed count plus one. A stored value of 2 permits one repair. Leave the option at 1 after restoring durability. The client then shows zero remaining repairs and blocks another repair. Single repair, Repair All and portable hammers share this check. Quoting a repair, insufficient funds and requests on intact gear consume no charge.

At Balbardo in 1.696, use a level 95 character with 100,000 gold and three +2 Dame Blades (23388) at 7/78 durability and zero variance. Keep all other gear intact.

| Slot | Option 241 | Single repair | After Repair All |
| --- | --- | --- | --- |
| 36 | 2 (one left) | 3,179 gold | 78/78, option 1 |
| 37 | Absent | 3,179 gold | 78/78, still absent |
| 38 | 1 (zero left) | Unavailable | 7/78, option 1 |

Check for 93,642 gold and inspect each slot after reconnecting. The old agent charged the same total while repairing slot 38 in place of 37. Run the opt-in `honor_repair` tests with local 1.696 Media for the mixed inventory, a short wallet, repeat requests and the hammer.

### Honor repair notifications

The 1.696 client displays a pickup notice for `B034/06`. After a repair, send the full item only when the Honor weapon's magic options changed. For durability alone, `3052` is sufficient. Check both the NPC and portable hammer paths. Repair a damaged Dame Blade without a limit and check that no item gained message appears. Repair a second blade with one charge left. Check that the tooltip falls to zero immediately. This second case still uses the full item update and can display a pickup notice. Check the same slots and item counts after reconnecting.

### Reconnect regression

For a database check without a game session, set `SILKROAD_MEDIA_PK2` to the local 1.696 Media.pk2 and `SILKROAD_TEST_DATABASE_URL` to a disposable PostgreSQL database. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent npc_repair_cutoff_persists_free_and_paid_gear -- --ignored`. The test uses temporary tables and reads back both item rows and the wallet after each commit. At level 74 the test first marks the dagger intact after the quote without changing gold. The stale quote must request a reload and leave the sword and wallet untouched. After resetting the dagger, the test rejects the 62 gold Repair All debit after both item writes. The equipped sword and bag dagger must retain durability 40 and 56, and the wallet must retain 62 gold. A fresh retry restores both items for exactly 62 gold. Replaying the stale database plan must request a reload.

| Highest level | Starting gold | Single +3 sword, 40/47 | Repair All, +2 dagger 56/66 | Final gold |
| --- | ---: | ---: | ---: | ---: |
| 72 | 0 | 0 | 0 | 0 |
| 73 | 62 | 29 | 33 | 0 |

At 73, Repair All with 61 gold must fail before changing either piece. Repeating each successful request must cost zero and return no durability updates. A saved NULL durability means full. The database check does not exercise a client dialog or a new login. Compare those separately with the same gear and highest levels.

Use an isolated migrated development agent and disposable characters near Balbardo. The `npc_menu_probe` example takes the agent address and a scenario as arguments, using the normal join-probe environment. Its trade scenarios change the fixture inventory and wallet.

The balances below describe earlier paid runs before the waiver was implemented. Set the fixture's highest level to 73 to check paid repairs. Repeat successful cases at a highest level of 72 and expect 100,000 for `repaired`, 99,938 for `fixed-weapon` and 101,900 for `repaired-rolls`. Both tiers should restore the same durability. Use only the paid tier for `poor` and `unchanged`.

- With 100,000 gold, a +3 weapon (10775, slot 6, 40/47) and a +2 dagger (10739, slot 17, 56/66), run `damaged`, then reconnect with `repaired`. Check rejection before opening and after closing the shop, sale and restore, duplicate rejection, single repair for 29 gold, Repair All for 33 gold, and a free retry. The final balance was 99,938 with both upgrades and full durability intact.
- For `broken-weapon`, use the same level 1 European fixture with 20 STR, a broken +3 sword (10775, variance zero), a full +2 dagger (10739) in slot 17 and 99,938 gold. Login maximum physical attack is 7. Repairing slot 6 restores 47 durability and raises maximum physical attack to 42. The probe repeats the repair and expects another success. Reconnect with `fixed-weapon` to check both values and a single deduction of 490 gold at highest level 73 (99,448 remaining), or no charge at 72.
- For `broken-poor`, use a separate disposable copy of the broken fixture with highest level 73 and 489 gold. Expect single repair to fail with `0x180F`. Run `broken-poor` again after reconnect to check for the same 489 gold, broken +3 sword, full bag dagger and maximum physical attack of 7 before retrying. The probe checks login state and acknowledgements. To check the exact payment boundary and empty replay update list in memory, set `SILKROAD_MEDIA_PK2` and run `cargo test --locked -p silkroad-agent --bin silkroad-agent broken_sword_repair_restores_attack_only_after_full_payment -- --ignored`.
- For `six-sales`, use 100,000 gold and a +3 sword (10775, slot 6, variance 95, durability 63). Put six daggers (10739, upgrades +1 through +6) in slots 17–22. Give +4 variance 528 and durability 77. Leave the others at variance zero and full durability. Sell all six, then recover the third and second entries of the remaining five. Reconnect with `restored-rolls` to check +4 and +3 in slots 17 and 18, a balance of 101,900, expired sale history, another sale and recovery, then two repairs. Reconnect with `repaired-rolls` to check 70/70, 83/83 and 66/66, all three upgrades and variances, and 101,866 gold.

For a database-only check of the six daggers, use the same disposable PostgreSQL and Media settings as the repair cutoff test. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent six_sales_middle_buyback_rolls_back_and_retries_once -- --ignored`. The test forces the first middle buyback to fail at the wallet update. Expect zero restored items and 102,850 gold after rollback. Retrying the +4 and then buying back the +3 should leave 101,900 gold. The test replays the same database write plan. A second client request with the same index can refer to a different sale after the list shifts. Use the live probe above to check the UI and logout behavior.
- With the same damaged items as the `damaged` case and one gold, run `poor`, then `unchanged`. Insufficient funds left both items and the balance unchanged through reconnect.

These checks used the native protocol against a local agent. Live 1.696 and Rust UI checks remain open. Verify the merchant quotes, sale list order after six sales, partial stack restoration and wear from combat on both clients.

### Portable Repair Hammer

For a legacy console grant, use a disposable character with a damaged weapon and three hammers (3784). Before login set only the hammer stack’s saved durability to zero. Confirm one hammer use. Expect two hammers, full condition on eligible gear, unchanged gold and no disconnect. Check those values again after reconnecting. The character inventory comparison accepts zero or `NULL` on consumables only. On equipment, zero is broken and `NULL` is full. The database regression is `portable_repair_packed_transaction`.

The hammer is a bag consumable. Use it while away from a merchant with a damaged weapon equipped and a damaged piece in the bag. Both should return to their rolled maximum at the cost of one hammer and zero gold. Check the remaining count and durability after reconnecting. Repeat with only damaged bag gear, with all items intact and with a broken weapon.

REA identified the same 1.696 executable as the request review and the message key `UIIT_MSG_STRGERR_THERE_IS_NO_ITEM_TO_REPAIR` at file offset `0108A540`. Focused read-only Ghidra inspection found the following behavior.

- The `00885220` item-use path for category 13, subtype 7 totals the equipped and bag quotes using `00AE9890` and `00B4D520`. Both exclude jewelry through `006E2B50`. Zero cost produces a local `B04C` failure with code `1888`. The agent also rejects such requests before consuming a hammer.
- For bag slot 17 the `704C` payload is `91 30 0C 0D 07`. The low four bits of the second byte are flags of the item, so the agent does not compare them. The agent accepts the earlier Rust client's unflagged slot too. The `B04C` handler at `00DAABA0` reads the plain slot, remaining quantity and type. Handler `00DDB4C0` applies each `3052` durability update using the absolute slot.
- On failure `00DAABA0` reads a 16-bit reason. It calls `008698B0`, then `00CD6ED0` with category 1, then `00CDE110`. REA confirmed the native labels for `181E` (busy, `01493A74`) and `1888` (nothing to repair, `0148B540`). Returning busy for a known database rollback is our recovery policy.
- Media lists four hammer variants. Quest objects can share their numeric type. Fortress kits belong to a separate type. Neither can repair personal gear. The native companion branch and magic option restrictions still need their own implementation.

The agent now reserves the bag while it commits the hammer and all affected equipment. A successful save starts the item cooldown, confirms the remaining count with `B04C` and sends each durability update. A failed write preserves the hammer, wear, gold and cooldown. The server never charges a repair fee for the hammer. The one-second reuse time is still a local default.

Run `cargo test --locked -p silkroad-agent -p silkroad-protocol --lib --bins -- portable_repair`. With local `SILKROAD_MEDIA_PK2` and disposable `SILKROAD_TEST_DATABASE_URL`, append `--include-ignored` to exercise real gear, duplicate submission, a failed write and a successful retry on temporary tables. On an isolated host check that a slow save cannot spend two hammers and that a failed save leaves the hammer available. Native UI and reconnect checks remain open.

### Personal storage gold

Static inspection of official 1.696 found the two directions reversed in the earlier server protocol. The writer at `00D43300` sends operation `0B` from storage (13 hex) to the backpack (46 hex) and `0C` in reverse. Both use one eight-byte amount with no NPC ID. The `B034` success reply uses the same operation and amount. The client subtracts from the storage balance on `0B` and adds on `0C` at `00DAC660`. The wallet receives its own absolute gold update.

The native send and receive paths at `00876300` and `00D97E60` clamp these amounts through `008799A0`. The agent rejects requests above one billion gold per transfer to avoid reporting a different quantity to the player. Larger total balances are allowed. Only send positive amounts while personal storage is open at a nearby storage NPC. Update any tools using the old directions before testing.

The agent holds the reply and both live balances until the database commits. It checks account ownership, character deletion status and both original balances. A second character with an outdated storage balance cannot spend it again. A failed write leaves both balances alone and returns Busy (`181E`). Stale data or an uncertain commit requires reconnecting to reload both balances. Closing the window does not cancel a submitted transfer or reopen the window on completion. These are server safeguards.

Run `test_chest_item_and_gold_operations_roundtrip`, `gold_deposit_and_withdraw_validate_bounds` and the `storage_gold` tests. The opt-in `storage_gold_transaction_and_reload` uses temporary tables on a disposable `SILKROAD_TEST_DATABASE_URL` to exercise duplicate requests, rollback, stale balances and reloading through the login loader. For live verification use a disposable character. With 1,000 in the wallet and empty storage, deposit 600, withdraw 250 and check for 650 in the wallet and 350 in storage after reopening and reconnecting. Check insufficient funds, leaving the NPC's vicinity and closing during a slow transfer. These live checks remain open.

### Moving items inside personal storage

Native 1.696 writes operation 1 through `00881020` and `00877FA0` with absolute source and destination bytes, a 16-bit count and the NPC ID. The reply omits the NPC ID. Storage uses 30 cells per page at `00CC2360`. The reply at `00DAC660` uses the same stack helper as the backpack. Whole stacks can merge up to capacity or swap with a full stack. A partial amount is safe only on an empty destination. The agent now rejects a partial transfer onto an occupied cell, oversized amounts and zero consumable counts before removing any item. Equipment still accepts a zero overlap count.

Run `move_within_supports_move_split_merge_and_swap` and `storage_reorder_cannot_truncate_merged_quantities`. Live verification is pending. Move a stored weapon across pages, swap it with another item, split and recombine a stack, and check both slots after reopening. Backpack items and both balances should remain unchanged.

### Choosing a bag or storage destination

In iSRO 1.696, `0072D940` loads column 19 into byte `+93` hex. `00CC2280` tests its high bit. The drag handler `00CC28D0` and error dispatcher `00CDE110` associate a failed test with `1843` and `UIIT_MSG_STRGERR_INVALID_TARGET_STORAGE`. This is independent of permission to drop or trade an item. The server checks the same bit on deposits and on withdrawals that swap an occupied backpack item into storage. It retains the existing quest-item restriction, including for event items classified as quests. Exact live exceptions still need verification.

The sender `00881020` maps an occupied deposit target through `00CC23C0` to the first empty cell on that 30-slot page, keeping the requested cell when the page is full. Personal storage treats the first cell of a full page as a quick deposit. If the item cannot merge there, the agent scans subsequent pages, wraps to earlier pages and rejects a full chest before charging. A manual deposit on that same cell is indistinguishable. Other targeted slots, guild deposits and rearranging stored items keep their original rules. The withdrawal path uses the selected bag cell with its offset of 17. Replies `B034/02` and `B034/03` carry the two slots without a quantity. The client computes the merge or swap from the original items.

The native confirmation at `00B4A530` stores a zero fee through level 72 and otherwise multiplies the item price at `+BC` hex (column 30) by the original stack size, at least one. `009F4FB0` and `009FB460` use the highest character level reached. The agent follows the confirmation value on successful deposits. Withdrawals stay free. Verify the actual charge at levels 72 and 73, after a level loss, and on a capped merge. Those live checks remain pending.

Use `packed_storage_rules_and_capped_swaps` with the local Media archive and `blocked_storage_items_cannot_enter_via_a_swap_or_leave_partial_changes`. On a disposable account, try depositing item 2200, swapping a stored item onto it, and depositing 24423. Expect rejection, rejection and success respectively. Then withdraw 35 of item 4 onto 30 in the bag. Verify 50 in the bag and 15 stored, reopen and reconnect. Try an occupied deposit on a full page and on a page with space. These native UI and reconnect checks are pending.

### Personal storage regression

The character must be alive and in range of the open storage NPC. Item requests must name that same NPC. An item request cannot reopen storage after untargeting. For the live rejection check, close the room and replay the last move, then repeat with a different NPC ID while storage is open. Expect an invalid target and no inventory or balance change.

The opt-in worn gear test below also forces a failed move from storage slot 2 to slot 63. It checks that the original survives the rollback, then repeats successfully and withdraws the same rolled sword from slot 63.

For personal storage operations `01`, `02` and `03`, the agent confirms only after both inventories and any fee commit. It checks account ownership, wallet, storage capacity, occupied cells and empty destinations before writing. The agent rejects overlapping requests with Busy (`181E`). A known rollback leaves the items and wallet intact. A stale snapshot or an uncertain commit requires a reload. A late result updates only the affected storage cells and preserves the current NPC selection. These are server safeguards. No extra packet is required.

Use a disposable database URL in `SILKROAD_TEST_DATABASE_URL` and set `SILKROAD_MEDIA_PK2` to the local Media archive. Run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- worn_gear_storage_transaction_and_reload --ignored`. The test operates on temporary tables, wears a rolled sword, forces a failed fee debit and a failed chest write, then checks rollback, retry, snapshot, withdrawal and a gear swap. It also checks changed capacity, changed rolls, duplicate submission and closing during a deposit. Repeat on an isolated host with both clients to verify visible timing and reconnect behavior.

For the network check, use a disposable European character near NPC 7503 in region 26959 with 99,938 gold and empty 150-slot personal storage. Equip a full +3 sword (10775, variance zero) and place a +2 dagger (10739, variance 528, durability 77) in bag slot 17. Run `npc_menu_probe` on separate connections with `store-gear`, `retrieve-gear` and `retrieved-gear` in order. The expected chest slot is 2. Both duplicate requests must fail. Check the recovered dagger and 99,938 gold through level 72 or 99,914 after reaching level 73.

## Validation

Run the merchant unit tests with `cargo test --locked -p silkroad-agent -p silkroad-data -- merchant`. To check every enabled row against actual packed product and currency types, set `SILKROAD_MEDIA_PK2` to a local Media.pk2 and run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- merchant_catalog_matches_packed_items --ignored`.

### Talisman of Exorcism

The 1.696 package table lists four offers for item 33237 on the Goods tab. Each contains 100 talismans and costs either 1,000 gold or one of three tokens. On the local server the official client showed only slots 0–3 at Jinjin (2008) and Bajel (7498). The agent omits the four event offers from ordinary shop stock before quoting or taking payment. This leaves existing stacks, other goods and the original tab and slot numbers intact.

To repeat the check, carry five Monk's Tokens and 12 talismans. At Jinjin, try moving cells 4 and 7 (zero-based) to an empty bag slot. Neither should prompt for a purchase. Move the Return Scroll from cell 0 instead. With zero fortress tax it costs 5,000 gold. Check the scroll, wallet and unchanged token and talisman counts after reconnecting. Availability during a ghost event and multi-package purchases remain unverified.

Equipment purchase and resale at NPC 2003, an out-of-range or insufficient-funds refusal, currency feedback and sale history still need live confirmation.
