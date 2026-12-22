# NPC merchants on 1.696

## Regenerating the shop catalog

Run `python tools/npc_shops.py <extracted-textdata-directory>` at the emulator root. The script reads the Media directory `server_dep/silkroad/textdata`. Both binaries embed `silkroad-agent/data/npc-shops-1696.tsv`, so rebuild both after changing the file.

The generator resolves each NPC's shop groups, tabs, goods, packages, component items and payment policies. The protocol addresses the tab by flattened file order and the slot by the explicit goods index. Filtering a row must preserve both numbers. For consumables the component's Data column gives units per package, with zero meaning one. On equipment it describes durability.

| 1.696 catalog rows | Count |
| --- | ---: |
| Gold | 2,872 |
| Level tokens | 1,680 |
| Gold and one or two other currencies | 672 |
| Excluded from purchasing | 951 |

The first five columns are NPC reference, tab, slot, product reference and primary price per package. The next five are tab label key, payment item reference, units per package, upgrade level and any additional payments. Currency 0 means gold. Currency -1 disables a row. Additional payments use comma-separated `item_id:amount` entries.

Policy bits 8192, 16384 and 32768 correspond to the three level token tiers. The token exchange NPCs 38655 and 38656 offer the next tier for three tokens of the prior tier. The assignments of policies 64–512 to the four SD token tiers and 1024 to arena coins follow the corresponding regional shops and item tables. Verify these assignments in a live trade before treating them as confirmed.

Unsupported rows include pet equipment, summon layouts, honor and guild point costs, survival currency and variable trade pricing. There is no fallback from a missing currency to gold. The ordinary merchant sale path checks the item's flags and PK2 sell value and rejects invalid counts, equipment slots and quest items.

## Packet checks

Ghidra's 1.696 inventory dispatcher at `00876440` selects `00876FE0` for purchase and `00877D00` for sale. The purchase fields are tab and slot bytes, a 16-bit count and a 32-bit NPC ID on requests. The reply has a destination list in place of the NPC ID. The sale reply adds one byte after the NPC ID. The repurchase history and ordering are unresolved, so the server still supplies zero there.

Repair at `00884D20` sends the NPC ID followed by `81` and an absolute inventory slot or `82` for all. The agent currently loads all gear at full durability and charges nothing for resending that full value.

## Validation

Run the merchant unit tests with `cargo test --locked -p silkroad-agent -p silkroad-data -- merchant`. To check every enabled row against actual packed product and currency types, set `SILKROAD_MEDIA_PK2` to a local Media.pk2 and run `cargo test --locked -p silkroad-agent --bin silkroad-agent -- merchant_catalog_matches_packed_items --ignored`.

For a live check, at NPC 2008 compare tab 1, slot 4 (100 units of item 33237 for 1,000 gold) with slot 7 (100 units for one Monk's Token). Check the bag, wallet, partial token stack and the same character after reconnecting with the other client. Also check equipment purchase and resale at NPC 2003 and an out-of-range or insufficient-funds refusal. The official client's package-count interpretation, currency feedback and sale history still need live confirmation.
