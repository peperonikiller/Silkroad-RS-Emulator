# Alchemy in iSRO 1.696

Roadmap priority 4. The agent handles the six request families below. Local verification covers the 1.696 executable and Media tables, unit and transaction tests, and a disposable PostgreSQL server with a packet client. The official Y window submitted reinforcement and stone requests in a live playtest. A second pass is needed to confirm the corrected result timing. The Rust client uses the shared inventory decoder. Its alchemy interface is a later step.

## Official Disjoint and Dismantle

The 1.701 Y window sends the selected targets only. For example, processing two Straw in a single stack sent 7155 method 1 with one slot. Confirming a Copper Sword sent 7157 with just the sword slot. The server scans bag slots in ascending order for Void Rondos (materials) or Destroyer Rondos (equipment). It checks the costs and space for all rewards before committing. Explicit Rondo requests still use the selected stack. Advanced dismantling still needs an explicit advanced Rondo.

Classic Dismantle charges `1 + floor(base item price / 20,000)` Destroyer Rondos (ItemData column 26, zero-based). Degree controls the element yields. The official 1.711 window quoted 1 and 2 for degree-three swords priced at 15,250 and 38,750, 26 for the 500,000 Lord’s Sword and 458 for the 9,142,000 Reaper Ghost Sword.

During Disjoint the official window tracks the selected bag cells. On 1.711, immediately filling them with elements left the old material icons on screen with the new stack counts. After using six Void Rondos, the window asked for 24 more. The saved inventory and charges were correct.

The server merges elements into existing stacks first. It then prefers empty cells outside the material selection, including any emptied Rondo cells. When space is tight it can still use the selected cells so the same recipes fit. The stale icons can still appear when those cells are the only ones available. Closing and reopening the window clears them. This affects placement only. To check, put two 7101, three 7102 and one 7103 in the first three bag cells, with Void Rondos split into stacks of three and five. Open Y, choose Disjoint and select all three materials. Expect 9 Earth, 6 Water, 9 Fire and 8 Wind, with two Rondos left. Check the selected cells, then log in again and compare the bag.

## Stone feedback

Ordinary magic and protection stones now use B151 effect 02 on success. The code and values come from the targeted MagicOption slot before secondary assimilation. A new option starts at zero. A repeat can raise, lower or preserve the value. The equipment enhancement level is independent of these rolls. White attribute stones keep the native variance reply and report the targeted five-bit quality as a rounded percentage.

After checkout commits, the agent sends only the acting player a 3026 notice with the result. Examples include `INT +7 success!` and `STR success! Changed from STR +3 to STR +1.` Failures, cancellations and rejected checkouts receive no success notice. The official executable controls any additional built-in text in the Y window.

## Feather Pen of Fortune

When a pen changes one blue option, B151 effect 02 carries a 16-bit byte length and the ASCII option code before the old and new 32-bit values. The 1.696 reader at 00D9B5A0 calls the string reader at 00D97DE0, which consumes at most 127 bytes of text. Omitting the string shifts the slot and equipment fields. The agent uses the selected MagicOption code, for example `MATTR_STR`. The precise option label displayed by the client remains unverified. An unchanged roll keeps effect 01 without these extra fields.

To repeat the local 1.706 playtest, use a level 140 character with a D21 rare spear (`ITEM_CH_SPEAR_21_C_RARE`). Open Alchemy with Y and use a Wheel of Fate to roll several blue options. Fuse the spear with a Feather Pen of Fortune until a value changes. Check that the window stays open, the new value matches the tooltip and one pen is spent per attempt. Reconnect and check the saved value and stack. The opt-in server test `feather_pen_saved_option_matches_the_result_and_spends_one_pen` covers all four pen variants with temporary tables.

## Native paths

REA identified the local executable. The focused Ghidra 12.2 analysis used the x86 build with SHA-256 `52118aaf075877851483d400b6b2905943e47b97b971d85b6cf59c3032c32d34`. Locations are virtual addresses in that build. All numbers in the table are hexadecimal. Slot values already include the 17 equipment positions.

| Request / reply | Native sites | Fields and behavior |
| --- | --- | --- |
| 7150 / B150 | 00D47A90 → 00DA3320 | 02, method, count, slots. Ordinary 03, advanced 08, job 11, enhancer 13 or 16, great enhancer 18, relic 20. Reply carries success, method and slot. Only failures have a destruction flag. Surviving equipment follows. |
| 7151 / B151 | 00D3E570 → 00D9B5A0 | Same request layout. Magic or protection 04, attribute 05, job 12, wheel or feather 19. Reply carries success, effect, option code and old/new values only for effect 02, slot and equipment. |
| 7155 / B155 | 00D426B0, 00D42C30 → 00DA2870 | 02, method, count, slots. Process materials 01 or combine a tablet 02. Reply identifies the method and product. |
| 7157 / B157 | 00D42940 → 00DA29E0 | Count and slots. Dismantling uses a status reply. B034 reports bag changes. |
| 716A / B16A | 00D48E20, 00D48C40, 00D483C0, 00D482B0 → 00DA5FF0 | Stop 01/09. Insert 02/09 with gear, stone and index. Make 03/08 or remove 04/0A with gear and index. Return the action, slot and changed equipment. |
| 7568 / B568 | 00E1E730, 00EC25D0 → 00DAA460 | Apply 01, method, count, slots. Awaken 14 and class upgrade 17. The reply gives remaining reagent stacks, result ID, both slots and equipment for a nonzero ID. Cancel 02 plus method at 00E25180 and 00EC31D0. |

The current alchemy manager uses 00E1DB30, 00E1DD20, 00E1DEA0 and 00E1DFF0. The stop sender at 00D47940 writes 01. The older IFAlchemyProcess senders with extra fields have no confirmed live use on this build. This implementation targets the current manager. See [wire definitions](../crates/silkroad-protocol/src/alchemy.rs) and [agent routing](../silkroad-agent/src/game/alchemy.rs).

The item reader at 01062340 expects rent information before the item reference. Reader 01062210 accepts up to 11 packed magic options. Each option has an ID in the low word and a value in the upper 32 bits. Four binding groups follow at 01061B20, each with a type, count and pairs of index and 64-bit value. Group 1 distinguishes closed, empty and occupied holes. An occupied hole contains a stone ID in the upper 32 bits and the granted skill ID below. Group 2 adds the advanced elixir bonus to the ordinary plus at 01061BE3. The server keeps the two levels separate for rolling.

## Progress and result timing

In the first official playtest, the yellow bar was still filling when the result arrived. In build 1.696, 00E17AF0 divides elapsed time by the manager's duration at offset 0x120. The completion check at 00E21C20 uses 1.0. The constructors for processing and dismantling (00E16610, 00E16840, 00E16C00) set 0.5 seconds, reinforcement and stones (00E16E40) set 2.5 seconds, and upgrades (00E17280) set 3 seconds.

The agent submits the write immediately. It holds the bag and releases the material updates and result together after both the commit and the display deadline. The server adds 100 ms for the first redraw on loopback. This margin is a server choice. Invalid recipes, stop acknowledgements and the separate socket interface use no added delay. An accepted roll cannot be undone by closing the window.

For the next live check, compare the yellow bar with the first change to either the material stack or the result text. Check a successful reinforcement, a failed roll and a stone, including the next attempt after a completed bar.

## Where the numbers come from

The client files expose ingredients, possible values and some percentages. The proprietary server's final random roll and salvage tables are unavailable. The odds below describe this emulator. For D1–11, read four unsigned bytes per word in Param2, Param3 and Param4, most significant first. A +0 item uses the first byte for the +1 attempt.

| Reference | +1 | +2 | +3 | +4 | +5 to +9 | +10 to +12 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Weapon elixir 3679 | 50 | 40 | 30 | 19 | 17 | 12 |
| Standard Lucky Powder 3683 | 60 | 40 | 30 | 18 | 18 | 18 |
| Level-restricted powder 39016 | 50 | 30 | 20 | 8 | 8 | 8 |
| Weapon elixir plus standard powder, capped | 100 | 80 | 60 | 37 | 35 | 30 |

The standard powder has words 1009262098, 303174162 and 303174162. The restricted item has 840832008, 134744072 and 134744072. A private-server guide can describe a different database. Each recipe uses the actual item row. No enabled PROB_UP_B family was found in this Media export.

### Disjoint cost

Disjoint charges `quantity × (1 + floor(price / 1000))` Void Rondos for each selected material stack. Use the base item price (ItemData column 26, zero-based). Calculate the tier before multiplying by quantity, then sum across materials. The client’s calculation at `00E217CB`–`00E21800` and local 1.711 quotes agree. For example, two 7199 at 3,190, one 7356 at 6,600 and two 7101 at 300 require `2 × 4 + 1 × 7 + 2 × 1 = 17` Rondos. Only the whole recipe can be paid. A short supply leaves both reagents and materials intact.

### Local balance decisions

* Classic reinforcement adds the elixir, matching powder, one point for Lucky, distinct worn avatar luck options 373–376 and the strongest active `alcu` effect. The roll uses basis points. The +12 total halves at each additional step through the local +15 cap. In the example above the last three attempts are 15%, 7.5% and 3.75%.
* At base +5 or above, an ordinary failure rolls between destruction and a maximum durability penalty. Immortal protects against destruction and Steady against durability loss. Astral preserves +4 at +4 or +5 above that. Spend only relevant charges. A single guaranteed advanced elixir stays separate through resets.
* Job reinforcement runes match equipment grades A through E at job levels 20, 50, 80, 100 and 120. Rusty caps job reinforcement at +12. A failed attempt consumes one rune and lowers the base enhancement by one, with a floor of +0. The gear and its blue options remain intact. This is the server's balance rule. The 1.696 response carries the surviving item with its new level.
* Sabakun's Jewel remains separate. Supported spirits cap at +10 and reset to +0 on failure.
* D12+ uses the enhancer and proof stone families. The baseline is 30% for ordinary and 20% for great enhancers from the selected RefItemUpgradeNReinforceRatio groups. Protected failure spends proof and loses a grade. Unprotected failure can destroy the item. Awakening and rank upgrades use explicit links, preserve current options, sockets and variance, and spend only the stone on a miss. Successful rank rolls have a local 1% chance to skip one eligible tier. Relic steps use the 15 packed costs and currently always succeed.
* Stone assignment uses MagicOption, MagicOptionAssign, trade assignments and the two RefRnd tables. Ordinary option rolls sample the packed values. Assimilation can affect another eligible white or blue value. APE can absorb it. The game grants socket skills only from worn, unbroken gear. Socket ranks currently have equal weight.
* Classic dismantling returns one of each element per degree plus a 10% chance of a matching stone. Advanced dismantling uses the degree and tier costs and awards a tier piece and ruin elements. These yields are local defaults. The Media resolve table names groups but omits the server's full reward lists.

## Saving and deployment

Use a disposable PostgreSQL database first. Apply [20261225000001_equipment_alchemy.sql](../migrations/20261225000001_equipment_alchemy.sql) through the normal migration runner before compiling SQLx queries. The update adds `magic`, `advanced` and `sockets` to both character and personal chest items, with empty defaults. Sockets start as three closed holes (-1). Zero means open. Positive values hold an inserted stone. For a shared installation, back up the play database, drain players, apply migrations and start the matching agent with the 1.696 tables. Rebuild any Rust client against the matching shared protocol before giving it a character with nonempty options. Avoid running older writers against upgraded items.

The Media audit found 821 by-product definitions, 594 usable tablet links out of 608 and 162 references across 54 socket stones. The packed-data tests find at least one eligible target for each of 820 standard magic, attribute and protection stone rows, and validate 1,974 awakening and 752 rank links. These checks establish that the data can be resolved. The live interaction still needs a separate test.

The server reads the player's current slots, checks the state, stages the result and costs on a copy, and verifies the affected rows at commit. A concurrent write or stale inventory cannot silently overwrite an item. A confirmed serialization abort can retry the same roll. No success response or material change goes to the client before commit. The agent rejects overlapping actions and debounces successful commits for 750 ms. Stop ends a UI sequence and cannot refund a committed roll. The protocol has no permanent request identifier.

On equipped and intact gear the combat path uses the effective level, STR, INT, HP/MP limits, attack and parry ratings, critical and block values, avoidance, selected status resistances, unique damage and [passive recovery](systems/natural-recovery.md#the-armour-option). Honor weapons spend a repair-limit charge only on a real repair, including via a hammer. Socket passives contribute while worn. Active socket skills still go through the normal cast checks.

## Reproducing the checks

Point `DATABASE_URL` and `SILKROAD_TEST_DATABASE_URL` at the same **disposable** migrated database. Set `SILKROAD_MEDIA_PK2` to a private local copy of 1.696 Media. Run from the repository root.

```powershell
cargo check --locked --workspace --all-targets
cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-game-base -p silkroad-data -p silkroad-agent-persistence --lib --bins
cargo test --locked -p silkroad-agent -p silkroad-protocol -p silkroad-game-base --lib --bins -- alchemy game::inventory:: game::exchange:: --include-ignored --nocapture --test-threads=1
cargo build --locked -p silkroad-agent --bin silkroad-agent --example alchemy_probe
```

The [loopback probe](../silkroad-agent/examples/alchemy_probe.rs) uses a disposable account named `alchtest`, character `AlchTest`, server 1 and region 26959. It consumes the test materials and can destroy equipment. On a fresh, otherwise empty migrated database, seed the rows below. The password field is a dummy value for local agent-only reservations. The fixture bypasses the gateway login screen.

<details>
<summary>Disposable test inventory</summary>

```sql
INSERT INTO users (username,password) VALUES ('alchtest','unused');
INSERT INTO characters(user_id,server_id,charname,race,character_type,scale,current_hp,current_mp,level,max_level,exp,sp,sp_exp,gold,x,y,z,region)
SELECT id,1,'AlchTest','chinese'::race,1907,100,200,200,30,30,12,7,31,12345,950,0,1100,26959 FROM users WHERE username='alchtest';
INSERT INTO character_items(character_id, slot, item_obj_id, variance, amount, durability)
SELECT c.id, f.slot,f.ref,0,f.qty,CASE WHEN f.ref=71 THEN 24 ELSE NULL END
FROM characters c CROSS JOIN (VALUES (17,71,1),(18,3679,2),(19,3683,2),(20,6679,1),(21,40968,1),(22,26496,1),(23,6295,1),(24,6247,110),(25,6259,30),(26,6271,30),(27,6283,30),(28,7465,2),(29,7101,2),(30,7492,1),(31,71,1)) AS f(slot,ref,qty)
WHERE c.charname='AlchTest';
INSERT INTO character_items(character_id,slot,item_obj_id,variance,amount,durability)
SELECT c.id, f.slot,f.ref,0,1,CASE WHEN f.ref=101 THEN 60 ELSE NULL END FROM characters c CROSS JOIN (VALUES (32,101),(33,26607),(34,26599),(35,26592)) AS f(slot,ref) WHERE c.charname='AlchTest';
INSERT INTO character_items(character_id,slot,item_obj_id,variance,amount,durability,upgrade_level)
SELECT c.id,f.slot,f.ref,0,f.qty,CASE WHEN f.ref IN (101,4047,44239) THEN 30 ELSE NULL END, f.grade
FROM characters c CROSS JOIN (VALUES (36,101,1,8),(37,38240,1,0),(38,42499,1,0),(39,4047,1,8),(40,44239,1,0),(41,44124,5,0)) AS f(slot,ref,qty,grade) WHERE c.charname='AlchTest';
INSERT INTO character_items(character_id,slot,item_obj_id,variance,amount,durability)
SELECT c.id,f.slot,f.ref,0,1,CASE WHEN f.ref=34290 THEN 25 ELSE NULL END
FROM characters c CROSS JOIN (VALUES (42,34290),(43,35663),(44,6895),(45,40968),(46,42746)) AS f(slot,ref)
WHERE c.charname='AlchTest';
```

</details>

Run a separate agent bound to `127.0.0.1:25780` with that database and region enabled. Set `SR_JOIN_MEDIA` to the same Media file. Before **each** invocation request a fresh agent reservation for this user through the local test RPC and provide the resulting token through `SR_JOIN_PROBE_TOKEN`. Keep tokens out of shell history and logs. Let the last connection close before reserving the next one. Use the modes below in order, restarting from an empty fixture for a new series.

| Probe argument | Observed across local agent sessions |
| --- | --- |
| No argument | Stop and cancel acknowledged. Duplicate slot and immediate replay rejected. Weapon 71 gained +1, STR with catalyst and ADV +2. Tablet 6295 produced stone 6679. Material processing and dismantling delivered their outputs. |
| `rejoin` | One of each original elixir and powder remained. The sword retained its three changes. The crafted stone retained its assimilation percentage. |
| `socket`, `remove`, `empty` | Invalid index rejected. Hole opened on weapon 101, stone 26599 granted a skill, removal cleared the stone, and the open hole survived another login. |
| `upgrade`, `upgraded` | Mismatched stone rejected. D11 reference 101 became D12 reference 4047. One rank gemstone paid for one attempt. Relic 44239 reached +1 for five ruin elements. Gear and costs survived login. |
| `job`, `check-job` | Hunter armor 34290 accepted STR rune 35663. Attribute stone 6895 with a catalyst and a count-hold wheel updated the ordinary sword. One blue and the separate advanced bonus persisted. |

## Remaining official-client tests

Use a disposable character and the local official 1.696 client against the updated test agent. Open Y, try the same equipment, runes and processing inputs, and check the displayed slot counts, effect, tooltip and failure text after each action. Repeat with invalid materials, a full bag and an interrupted attempt. Try both protected and unprotected failures with replaceable items. Equip the results, rejoin, move an item through personal storage and trade one to a second test character. Verify the recipient's tooltip, combat values and ability to use a granted socket skill after login.

Remaining checks include native animation and error timing, special event restrictions, integrated reroll distribution, the gains with the regeneration option and high-degree protection rules. The client data cannot establish every production server rate. The 14 level-restricted Immortal and Astral tablet rows whose named result is unavailable are rejected without spending anything. Separate fortress crafting recipes, NPC avatar enchanting and timed consumable buffs use other systems. This change adds no Rust alchemy window.

## Used up ingredients

A stack that only got smaller is announced with `3040`: kind 0, slot u8, flags u16 `0002`, amount u16 (read at `00DC3B71`). The client prints a gain only if the amount grew (`00DC3C73`). The server used to send the rest of the stack as a gained item (`B034` operation 6), and the client printed "-1 pieces gained". Alchemy, sockets, taking back skills with potions, event entries, quest items, tokens in shops and tickets that are used up use the new message. An emptied slot is still removed with `B034`. The Rust client reads `3040` as a pet scroll only, so it ignores this flag and shows the old amount until the next login.
