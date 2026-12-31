# Unique drops and Awakening audit

> Historical snapshot. For the current owner-supplied tables and higher-level estimates see [shipped loot](../loot-tables.md#shipped-defaults).

## Current rules

The startup index reads ItemClass from each record. World gear stops at class 33 even if the
client shows level 101 on an upgrade item. At level 24 both 3D and 4D are possible. At 100,
including Roc and BeakYung here, the mix is 10D and 11D. Levels 101–140 use 11D.
On this pack the Chinese Nova ring is `ITEM_CH_RING_11_A_RARE`, class 31. Egyptian A and B
also use class 31 but have set IDs 25 and 38. The classifier excludes set names and nonzero set
IDs even when only one signal is present. Egyptian definitions and existing upgrade paths remain
available. A verified accessory with a Roc, BeakYung or Medusa name tag gets a separate 10%
roll for its boss, subject to the same degree ceiling. Neither tested pack has such a candidate.

After the [level check](../loot-tables.md#monster-level-gap), each eligible unsummoned
Unique starts with 10 pieces of equipment, 10 elixirs and 15 gold bundles. Scheduled world
Uniques may receive [respawn bonuses](../loot-tables.md#unique-loot). Each piece has a 5% chance
to be a Seal item. Summoned monsters keep
their ordinary loot. See `configs/loot/uniques.ron`. The tables below predate this change.

These are Rusty defaults selected for this server. Edit `configs/loot/progression.ron` to tune them.

| Source | Independent reward |
| --- | --- |
| Selket, Neith, Anubis, Isis | 15–25 Silver Coins |
| Haroeris, Seth | 30–40 Silver Coins and 5–15 Gold Coins |
| Wreck boxes and Ghost Sereness by star | 15/20/30/35% for one card from the corresponding A or B set, split 70/25/5 across common, special and rare |
| Ordinary level 101–140 | 1.5% for one Enhancer and 0.1% for one regular Awaken Stone |
| Unique level 101–140 plus Roc and BeakYung | 35% for 1–3 Enhancers and 10% for one regular Awaken Stone |

Like all loot, coins become public after 30 seconds. Enhancement bands advance at monster levels 101, 111, 121,
126, 131 and 136. The final two bands use D16 and D17 Enhancers but retain regular D15 stones,
since the later transition stones in this pack are restricted from ground loot. No special mall
stones are selected. No change to general damage credit, optional equipment stats or coin shops.

## Additional encounter rewards

`configs/loot/encounters.ron` adds 142 assignments across 29 groups from the level-130 reference. Each target lists the monster code, chance and inclusive copy range. A successful group rolls the listed relative weights independently for each copy. A minimum of zero can still yield nothing. The backup does not establish the original server's randomization algorithm or official odds.

* Roc rolls three armour pieces from 72 entries. BeakYung rolls one or two from 252 rare 10D entries. Its weights are normalized, since they sum to more than 100%.
* Forgotten World retains collection-book and Shipwreck card rolls. Ghost Sereness B1–B4 gains the Egyptian shield and weapon rolls.
* Six named Jupiter bosses gain 12D materials alongside the existing 13D progression rolls. The specified Egyptian A and 12D equipment groups are direct exceptions on these bosses only.
* Job Temple retains all listed Silver and top-tier Gold payouts. Selket and Neith also roll Copper. Anubis and Isis also roll Gold. All six have Iron and recipe rolls. Haroeris and Seth receive the Iron assignments of their reference drop proxies directly.
* Fellow equipment and skills roll on listed targets only. No rewards from other encounters or new boss spawns are enabled here.

The tests do not start events, change drop rates, spawn bosses in the world or issue items.

## How to reproduce

Set `SILKROAD_MEDIA_PK2` to a local Media.pk2. The default tables come from `configs/loot` in the checkout. For an installation, set `SILKROAD_AUDIT_LOOT` to the absolute path of its loot directory. Use one process per pack. Set `SILKROAD_AUDIT_VERBOSE=1` for individual item codes or `SILKROAD_AUDIT_KILLS=200000` for unforced samples per boss.

```sh
cargo test --locked -p silkroad-loot
cargo test --locked -p silkroad-agent unique_drop_audit -- --ignored --nocapture
cargo test --locked -p silkroad-agent packed_upgrade_links_and_relic_prices -- --ignored
```

The audit examines service-enabled Unique and Unique2 monster templates, including event and unused records. It probes additional rarities on a Tiger. A template is not proof of a working spawn. The focused sweep forces positive chances and alternates the 999/1 general and Seal branches. It reports observed degrees, not guaranteed drops or an exhaustive enumeration of item IDs. Optional natural rolls use the unchanged generator at rate 1 with local stats off. The pass condition checks coverage and eligible gear for the named encounters through level 110, excluding treasure boxes. Passing does not establish balance or official rates.

## Historical baseline before the changes (d2876a9f, 27 December 2026)

1.696 with team tables had 779 Unique templates. Rusty 1.708 with installed tables had 781. One template, Fortress Mujigi 140 (22162), lacked a generic plan. Fortress and Winter origins bypass generic payout. Check the separate encounter logic before treating either as a missing reward. The installed base and level profiles lack the team's crafting materials and recipe additions. Boss assignments match apart from line endings.

| Boss or variant | Pack level | General degrees seen | Seal degrees seen | Additional observations |
| --- | ---: | --- | --- | --- |
| Tiger Girl | 20 | 1–3 | 2–4 | 2D stones, no reinforcement elixir |
| Cerberus | 24 | 2–4 | 3–4 | 4D stones |
| Captain Ivy | 30 | 3–5 | 3–5 | 4D stones |
| Uruchi | 40 | 4–6 | 5–6 | 5D stones |
| Isyutaru | 60 | 6–7 | 7–8 | 7D stones |
| Lord Yarkan | 80 | 8–9 | 9 | 8D stones |
| Demon Shaitan | 90 | 9–10 | 9–10 | 9D stones |
| BeakYung and Roc | 100 | 9–11 | 10–18, 21 | 10D stones. BeakYung materials, Roc scrolls and quest materials |
| Selket, Neith, Anubis | 105–107 | 10–11 | 11–18, 21 | 11D stones and named materials |
| Isis, Haroeris, Seth | 108–110 | 10–12 | 11–18, 21 | Haroeris and Seth materials on their separate treasure box templates |
| Ghost Sereness A1–A3 | 93–96 | 9–10 | 10 | Skill Point Stone |
| Ghost Sereness A4 | 99 | 9–11 | 10–18, 21 | Skill Point Stone |
| Ghost Sereness B1–B4 | 103–109 | 10–12 across variants | 11–18, 21 | Only B4 showed normal 12D |
| Special Roc, Shadow Cerberus | 115, 122 | none | none | Default profile above 110, plus Cerberus materials for the shadow variant |

The 18 and 21 values are item-class results on a small number of records, not a claim about playable cap expansions. Haroeris requires an explicit placement. See [Egypt Temple](egypt-temple.md) and [Forgotten World](forgotten-world.md).

## Unforced sample

Each row represents 200,000 simulated deaths per pack at the default rate. These are counts of equipment items. A kill can give multiple items or none. No white variance or magic options were rolled in either default run. No player inventories were queried.

| Monster | 1.696 gear | Of which 12D+ | Installed 1.708 gear | Of which 12D+ |
| --- | ---: | ---: | ---: | ---: |
| Tiger Girl | 20,778 | 0 | 20,960 | 0 |
| BeakYung | 5,859 | 8 | 5,887 | 4 |
| Roc | 5,897 | 2 | 5,892 | 3 |
| Selket | 5,112 | 6 | 5,243 | 6 |
| Seth | 5,300 | 2,521 | 5,137 | 2,405 |
| Ghost Sereness B4 | 5,227 | 1,769 | 5,319 | 1,769 |
| Shadow Cerberus | 0 | 0 | 0 | 0 |

The installed-table run produced a 14D Seal armor piece from BeakYung and ordinary 12D equipment from Seth and Ghost Sereness B4. The latter two can roll normal 12D equipment in addition to the rare Seal branch. Shadow Cerberus still gets other items.

### Why the original progression boundary failed

Rusty's PostgreSQL schema has no shard-style ProbGroup or assigned-drop tables. The functional equivalents are the RON level profiles and exact assignments compiled by `silkroad-loot`.

* `level-tokens.ron` chooses a base profile by monster level. Its last equipment band ends at 110. Higher levels use the default profile without equipment. Boss additions in `rigid-monster-drops.ron` and `vicious-shadows.ron` are independent. The audited boss assignments do not name finished high-degree equipment.
* `base.ron` selects general or Seal equipment. `compiler/generators.rs` groups candidates by required equip level. `runtime/compiled.rs` samples the inclusive window from monster level −10 to +3 (general) or +4 (Seal). There is no degree cap. A Seal requiring level 101 can therefore enter at monster level 97. Some regular 12D items enter at 108. The general selector excludes the separate Set and Roc rarities.
* Both packs contain 11D–17D gear. All 1,974 Awakening links require +7, with 564 from 11D to 12D and 282 at each further step through 17D. Neither pack maps 10D to 11D. The blade example maps normal to A +0, Nova to B +0, rare set A to C +0 and rare set B to C +3. The game checks the material, category, target and success roll. These mappings do not establish a supply of stones.
* I found no Awakening Stones, dedicated Temple Coins, Roc equipment sets, FGW Talismans or Magic Pop rewards in the inspected monster profiles. Quest, event and exchange systems need separate checks. A future change should keep the items active for upgrades and separate degree and rarity eligibility from the equip requirement in loot selection. No filter or rate change was made.

### Other baseline checks

* Unique and Unique2 multiply attempts by three, chances by 2.5 and gold amounts by ten. A 90% gold entry at rate 1 gives three attempts at 2.25 bundles each, or six to nine bundles. Through level 70 the level profiles omit gold and use tokens. Potion tiers vary. Magic and attribute stones are active. Tablet definitions exist but no production profile selects them. The pickup test injects a temporary profile.
* Summoned escorts use their own monster ID and rarity. Champion, Giant and Elite have their own modifiers. Spawn tables determine which appear and the fallback uses Normal. The audit did not run live fights.
* Normal equipment rolls +0 about 88.33% of the time, with weights through +8. Both Unique kinds add +1/+2/+3 at 50/35/15%, so their gear starts at +1. There is no fixed-plus boss override in the examined profiles.
* The optional stat generator packs 5-bit fields in the requested 7/6/6/2 order for weapons, clothing, shields and jewelry. Fixed ranges stay fixed. The installed configuration uses the default off setting. Enabled, it requests zero/one/two blues at 75/20/5%, filtered by degree and category from STR, INT, HP, MP, hit and parry. No accessory status reductions are selected here. The item representation holds 11 magic slots.
* `game/unique.rs` awards notice credit by highest individual damage. `game/loot.rs` assigns the death event's killer or their sharing party. Direct combat sets that field to the fatal source. No party damage aggregation occurs here. Ordinary sharing rotates among eligible recipients in range. A union can choose random distribution. Free mode reserves the item for the individual. The generic drop timer despawns the item, with no timed public release found in this path.
