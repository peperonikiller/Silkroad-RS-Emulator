"""Build the shared NPC storefront index from an extracted iSRO 1.696 textdata directory."""

import argparse
from collections import defaultdict
from pathlib import Path

# Payment policy bit values used by the regional NPC stores. Guild points,
# honor points and special trade pricing need separate server-side ledgers.
PAYMENTS = {
    1: None,
    64: "ITEM_ETC_SD_TOKEN_01",
    128: "ITEM_ETC_SD_TOKEN_02",
    256: "ITEM_ETC_SD_TOKEN_03",
    512: "ITEM_ETC_SD_TOKEN_04",
    1024: "ITEM_ETC_ARENA_COIN",
    8192: "ITEM_ETC_LEVEL_TOKEN_01",
    16384: "ITEM_ETC_LEVEL_TOKEN_02",
    32768: "ITEM_ETC_LEVEL_TOKEN_03",
    65536: "ITEM_ETC_SURVIVAL_ARENA_SOLO_COIN",
    131072: "ITEM_ETC_SURVIVAL_ARENA_PARTY_COIN",
}
OUTPUT = Path(__file__).resolve().parents[1] / "silkroad-agent/data/npc-shops-1696.tsv"


def rows(directory, filename):
    raw = (directory / filename).read_bytes()
    for line in raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig", errors="replace").splitlines():
        if line:
            yield line.split("\t")


def stores(directory):
    def indexed(table, key, *, shards=False):
        name = table + ".txt"
        files = [r[0] for r in rows(directory, name) if r[0].endswith(".txt")] if shards else [name]
        result = defaultdict(list)
        for file in files:
            for row in rows(directory, file):
                if row[0] == "1":
                    result[row[key]].append(row)
        return result

    characters = indexed("characterdata", 2, shards=True)
    items = indexed("itemdata", 2, shards=True)
    shops = indexed("refshop", 3)
    groups = indexed("refmappingshopgroup", 2)
    mappings = indexed("refmappingshopwithtab", 2)
    tabs = indexed("refshoptab", 4)
    tab_groups = indexed("refshoptabgroup", 3)
    goods = indexed("refshopgoods", 2, shards=True)
    packages = indexed("refpackageitem", 3, shards=True)
    prices = indexed("refpricepolicyofitem", 2, shards=True)
    parts = indexed("refscrapofpackageitem", 2, shards=True)
    currencies = {code: int(items[name][0][1]) if name else 0 for code, name in PAYMENTS.items()}
    for group in rows(directory, "refshopgroup.txt"):
        if group[0] != "1" or group[4] not in characters:
            continue
        npc = int(characters[group[4]][0][1])
        # The client flattens all shop tab groups in file order. Never renumber
        # a tab or slot when hiding an unsupported purchase.
        shop_tabs = [
            tab
            for shop in groups[group[3]] if shop[3] in shops
            for mapping in mappings[shop[3]] if mapping[3] in tab_groups
            for tab in tabs[mapping[3]]
        ]
        for index, tab in enumerate(shop_tabs):
            for good in goods[tab[3]]:
                package = good[3]
                if package not in packages or len(parts[package]) != 1 or not prices[package]:
                    continue
                part = parts[package][0]
                if part[3] not in items:
                    continue
                item = items[part[3]][0]
                # Scrap Data is durability on equipment, quantity on consumables.
                units = max(1, int(part[6])) if item[10] == "3" else 1
                payments = [(currencies.get(int(p[3]), -1), int(p[5])) for p in prices[package]]
                currency, price = payments[0]
                extras = ",".join(f"{key}:{value}" for key, value in payments[1:]) or "-"
                # Fellow charms, scales and tattoos use the gear reader in 1.696.
                # Summon items and unsupported payment policies remain excluded.
                fellow = item[9:11] == ["3", "5"] and item[11] in ("2", "4", "7") and item[12] == "0"
                transport = item[9:13] == ["3", "2", "1", "4"]
                # Trade goods have no package price. The client then shows the
                # price of the item data.
                if item[9:12] == ["3", "3", "8"] and payments == [(0, 0)]:
                    price = int(item[26])
                    payments = [(0, price)]
                if (item[10] not in ("1", "3") and not fellow and not transport) or any(key < 0 or value <= 0 for key, value in payments):
                    currency = -1
                # Official 1.696 leaves Jinjin's fourth Alchemy row empty.
                # Keep the price and slot in the shared index, but disable the offer.
                if (npc, index, int(good[4]), int(item[1])) == (2008, 2, 18, 44094):
                    currency = -1
                # In this catalog every enabled one-unit consumable has Data=0.
                # A fixed Data=1 would require a separate delivery flag in both clients.
                if currency >= 0 and item[10] == "3" and int(part[6]) == 1:
                    raise ValueError(f"Fixed single-unit package needs explicit delivery metadata: {package}")
                yield npc, index, int(good[4]), int(item[1]), price, tab[5], currency, units, int(part[4]), extras


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("textdata", type=Path)
    parser.add_argument("--output", type=Path, default=OUTPUT)
    args = parser.parse_args()
    stock = sorted(stores(args.textdata))
    if not stock or len({r[:3] for r in stock}) != len(stock):
        raise ValueError("Empty or ambiguous NPC/tab/slot mapping")
    header = "npc_ref_id\ttab_idx\tslot_idx\titem_ref_id\tprice\ttab_label\tpayment_item_id\tunits\tupgrade\textra_payment_costs"
    with args.output.open("w", encoding="utf-8", newline="\n") as out:
        print(header, file=out)
        for row in stock:
            print(*row, sep="\t", file=out)
    print(f"{len(stock)} offers, {sum(row[6] >= 0 for row in stock)} purchasable")


if __name__ == "__main__":
    main()
