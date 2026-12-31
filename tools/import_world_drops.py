"""Regenerate world loot with Python 3.10+. Inputs: primary zip, R zip, exported 1.696 textdata directory."""
import csv
import io
import math
import re
import sys
from collections import defaultdict
from decimal import Decimal
from pathlib import Path
from zipfile import ZipFile

primary, supplement, media = sys.argv[1:]
with ZipFile(primary) as archive:
    source = ZipFile(io.BytesIO(archive.read("Original CSVs.zip")))
secondary = ZipFile(supplement)
out = Path(__file__).resolve().parents[1] / "configs/loot"


def rows(name, archive=source):
    text = archive.read(name + ".csv").decode("utf-8-sig")
    return list(csv.reader(io.StringIO(text)))[1:]


def write(name, text):
    (out / name).write_text(text, encoding="utf-8", newline="\n")


items = {}
for path in sorted(Path(media).glob("itemdata_*.txt")):
    for line in path.read_text(encoding="utf-8-sig").splitlines():
        row = line.split("\t")
        if len(row) > 57 and row[0] == row[16] == row[21] == "1" and row[20] == "3":
            items[row[2]] = int(row[57])

if not items:
    raise ValueError("No enabled, tradeable items found in the exported itemdata_*.txt files")

families = {
    "Ammo": "AMMO_", "Cure": "CURE_ALL_", "Recover": "(?:HP|MP|ALL)_S?POTION_",
    "Scroll": "SCROLL_RETURN_", "Alchemy_ATTRStone": "ARCHEMY_ATTRSTONE_",
    "Alchemy_MagicStone": "ARCHEMY_MAGICSTONE_", "Alchemy_Tablet": "ARCHEMY_(?:MAGIC|ATTR|POTION)TABLET_",
}
pools = defaultdict(dict)
for service, _, code, relative, absolute, group, count in rows("Item weights"):
    if service != "1" or group == "-1":
        continue
    for category, pattern in families.items():
        if re.match("ITEM_ETC_" + pattern, code):
            if int(count) > items.get(code, 0):
                print("Excluded", code, group)
                continue
            weight = int(relative) * int(absolute)
            if not weight or weight % 10:
                raise ValueError(f"Unexpected weight for {code}: {weight}")
            pools[category, int(group)][code] = (weight // 10, int(count))

# Use the previous tier's distribution for new tiers with matching tradeable codes.
for category, end in [("Alchemy_Tablet", 12), ("Alchemy_ATTRStone", 15), ("Alchemy_MagicStone", 15),
                      ("Scroll", 3), ("Recover", 7)]:
    for group in range(2, end + 1):
        if pools.get((category, group)):
            continue
        for code, values in pools[category, group - 1].items():
            if category == "Recover":
                if "_SPOTION_" not in code:
                    continue
                new = code[:-2] + "02"
            else:
                new = code[:-2] + f"{group:02}"
            if items.get(new, 0) >= values[1]:
                pools[category, group][new] = values

rates = defaultdict(list)
for level, category, *values in rows("Drop classes"):
    for group, value in enumerate(values, 1):
        if value and Decimal(value):
            rates[int(level), category].append((group, value))

gold = {int(level): chance for level, chance, *_ in rows("Gold")}
if set(gold) != set(range(1, 141)):
    raise ValueError("Expected a continuous gold table through level 140")
tokens = defaultdict(list)
for level, category, group, chance in rows("Class rates by level", secondary):
    if category == "Coin" and group != "All":
        name = ["monks", "soldiers", "generals"][int(group) - 1]
        # Owner keeps the original server token chance and the exported level bands.
        tokens[int(level)].append((name + "-token", Decimal("0.2")))


def pool_name(category, group):
    return f"world-{category.lower()}-{group:02}"


def combined(category, groups):
    # One class roll, then choose a stack by its share. This preserves marginal
    # rates without exhausting the 128-drop budget for party uniques.
    result = defaultdict(int)
    chance = sum(Decimal(v) for _, v in groups)
    divisor = math.gcd(*(int(Decimal(v) * 1_000_000) for _, v in groups))
    for group, value in groups:
        while group and not pools.get((category, group)):
            group -= 1
        entries = pools[category, group]
        if not entries or len({w for w, _ in entries.values()}) != 1:
            raise ValueError(f"Expected equal weights for {category} {group}")
        for code, (_, count) in entries.items():
            result[code, count] += int(Decimal(value) * 1_000_000) // divisor
    name = "world-" + category.lower()
    if name in mixed and mixed[name] != result:
        raise ValueError(f"Cannot share {name} across tiers with different relative weights")
    mixed[name] = result
    return name, chance


mixed = {}


def profile(level):
    yield "gold", gold[min(level, 140)]
    # Repeat the final populated decade when the export runs out of tiers.
    for category in [*families, "Reinforce", "Equip"]:
        end = {"Equip": 110, "Alchemy_Tablet": 110, "Alchemy_ATTRStone": 120,
               "Alchemy_MagicStone": 120}.get(category, 180)
        base = level if level <= end else end - 9 + (level - 1) % 10
        if category in ("Ammo", "Scroll"):
            groups = rates[base, category]
            # Ammo group ratios remain constant while total chance changes.
            yield combined(category, groups)
            continue
        for group, chance in rates[base, category]:
            if category == "Equip":
                yield "equipment-general", chance
            elif category == "Reinforce":
                if group != 2:
                    raise ValueError("Only the B elixir pool is mapped")
                yield "elixirs-reinforce", chance
            else:
                if level > end and category.startswith("Alchemy_"):
                    group = (level + 9) // 10
                while group and not pools.get((category, group)):
                    group -= 1
                if not group:
                    raise ValueError(f"Missing eligible {category} pool at level {level}")
                yield pool_name(category, group), chance
    yield from tokens[level]
    if level >= 101:
        yield "crafting-materials", "0.03"
        yield "crafting-recipes", "0.0005"


text = ["// Generated by tools/import_world_drops.py. See docs/loot-tables.md.", "(", "    version: 1,", "    pools: ["]
for i, name in enumerate(["monks", "soldiers", "generals"], 1):
    text.extend([f'        (name: "{name}-token", entries: [',
                 f'            (weight: 1, generator: Item((code: "ITEM_ETC_LEVEL_TOKEN_{i:02}", amount: Fixed(1)))),',
                 "        ]),"])
for (category, group), entries in sorted(pools.items()):
    if not entries:
        continue
    if category in ("Ammo", "Scroll"):
        continue
    text.append(f'        (name: "{pool_name(category, group)}", entries: [')
    for code, (weight, count) in sorted(entries.items()):
        text.append(f'            (weight: {weight}, generator: Item((code: "{code}", amount: Fixed({count})))),')
    text.append("        ]),")

bands = []
for level in range(1, 191):
    rolls = list(profile(level))
    if bands and bands[-1][2] == rolls:
        bands[-1][1] = level
    else:
        bands.append([level, level, rolls])
for name, entries in mixed.items():
    text.append(f'        (name: "{name}", entries: [')
    for (code, count), weight in entries.items():
        text.append(f'            (weight: {weight}, generator: Item((code: "{code}", amount: Fixed({count})))),')
    text.append("        ]),")
text.extend(["    ],", "    profiles: ["])
assignments = []
for low, high, rolls in bands:
    name = f"rigid-lv{low}-{high}"
    text.append(f'        (name: "{name}", rolls: [')
    for pool, chance in rolls:
        text.append(f'            (pool: "{pool}", attempts: 1, chance: {chance}),')
    text.append("        ]),")
    assignments.append(f'        (levels: (min: {low}, max: {high}), profile: "{name}"),')
text.extend(["    ],", "    level_assignments: [", *assignments, "    ],", ")", ""])
generated = {"level-tokens.ron": "\n".join(text)}

weights = []
previous = 0
for level, threshold, _ in rows("Drop plus values"):
    cutoff = int(Decimal(threshold) * 1_000_000)
    if cutoff > previous:
        weights.append(f"                            (weight: {cutoff - previous}, value: {level}),")
    previous = cutoff
if previous != 1_000_000:
    raise ValueError("Incomplete dropped plus distribution")
for name in ["base.ron", "uniques.ron"]:
    data = (out / name).read_text(encoding="utf-8")
    data, n = re.subn(r"(?<=upgrade: Weighted\(\[\n).*?(?=                        \]\),)",
                      "\n".join(weights) + "\n", data, flags=re.S)
    if n != 2:
        raise ValueError(f"Expected two equipment distributions in {name}")
    generated[name] = data

for name, data in generated.items():
    write(name, data)
