"""How many kills, quests and hours it takes to reach the highest level.

Usage: python tools/leveling_estimate.py PATH_TO_TEXTDATA [--write]

Plays a character level by level with the experience rules of the server (`game/exp.rs`), the
measured kill times (docs/leveling-kill-times.tsv) and the quests that the server offers
(docs/leveling-quests.tsv). Prints docs/leveling-estimate.md, or writes it with --write.
The two tables come from ignored tests of the server, see the page.
"""
import argparse
import collections
import csv
import math
import re
from pathlib import Path
from npc_shops import rows

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / "docs"
CAP = 140
BANDS = [(1, 10)] + [(low, low + 10) for low in range(10, CAP, 10)]
# Assumptions, all of them on the page.
PAUSE = 3.0  # seconds between two kills: walking, picking up, potions
FAST, SLOW = 1.5, 6.0
QUEST_MINUTES = 5  # walking to the people of a quest and to its monsters

BUILDS = [("Chinese", "physical", "Chinese, blade and shield"), ("Chinese", "magical", "Chinese, spear and Force"),
          ("European", "physical", "European, two-hand sword"), ("European", "magical", "European, wizard")]


def table(name):
    with open(DOCS / name, encoding="utf-8", newline="") as file:
        return list(csv.DictReader(file, delimiter="\t"))


class World:
    def __init__(self, text):
        self.need = {int(row[0]): int(row[1]) for row in rows(text, "leveldata.txt") if row[0].isdigit()}
        monsters = {}
        for file in text.glob("characterdata_*.txt"):
            for row in rows(text, file.name):
                if len(row) > 79 and row[2].startswith("MOB_") and row[1].isdigit() and row[57].isdigit():
                    monsters[int(row[1])] = (row[2], int(row[57]), int(row[79]), int(row[59]))
        nests = collections.Counter()
        for line in open(ROOT / "silkroad-agent/data/mob-nests-1696.tsv", encoding="utf-8"):
            row = line.split("\t")
            # Ordinary monsters in the open world. Regions from 32768 on are caves.
            if row[0].isdigit() and int(row[0]) in monsters and int(row[1]) < 32768:
                nests[int(row[0])] += 1
        # The older nest export predates Shambhala. Count its Ice and Fire
        # Temple positions directly, without double counting a newer export.
        sky = collections.Counter(int(r[0]) for r in rows(text, "npcpos.txt")
                                  if r[0].isdigit() and int(r[1]) < 32768
                                  and int(r[0]) in monsters
                                  and monsters[int(r[0])][0].startswith(("MOB_SKYTEMPLE_A_", "MOB_SKYTEMPLE_B_")))
        nests.update({key: count for key, count in sky.items() if key not in nests})
        self.fields = collections.defaultdict(list)
        for monster, places in nests.items():
            code, level, exp, hp = monsters[monster]
            limit = 60000 if monster in sky else 30000
            if 0 < exp < limit and hp / exp < 6 and not re.search("_GOD_|_QT_", code):
                self.fields[level].append((places, exp, hp))
        self.quests = [
            {**quest, **{key: int(quest[key]) for key in ("level", "kills", "boss_kills", "exp", "quest")},
             "previous": [int(part) for part in quest["previous"].split(",") if part], "job": quest["job"] == "true"}
            for quest in table("leveling-quests.tsv")
        ]
        self.speed = collections.defaultdict(list)
        for row in table("leveling-kill-times.tsv"):
            key = row["race"], row["build"].split(":")[0]
            self.speed[key].append((int(row["level"]), int(row["hp"]) / float(row["seconds_to_kill"])))

    def monster(self, level):
        """Experience at this level and HP of the ordinary field monsters that are closest to it."""
        for gap in (0, 1, 2, 3, -1, 4, -2, 5, -3, -4, -5, -6, -7):
            found = self.fields.get(level + gap)
            if found:
                places = sum(row[0] for row in found)
                exp, hp = (sum(row[0] * row[at] for row in found) / places for at in (1, 2))
                return exp * min(1.3, max(0.1, 1 + 0.02 * gap)), hp
        raise ValueError(level)

    def seconds(self, build, level):
        """The HP that a build takes off in a second, waste of the last hit included, between the measured levels."""
        points = self.speed[build]
        for (low, slow), (high, quick) in zip(points, points[1:]):
            if low <= level <= high:
                rate = math.exp(math.log(slow) + (math.log(quick) - math.log(slow)) * (level - low) / (high - low))
                return self.monster(level)[1] / rate
        raise ValueError(level)


def times(quest):
    limit = quest["limit"]
    return int(re.search(r"\d+", limit)[0]) if limit.startswith("Times") else 1


def play(world, race, quests=None, bosses=False, own_share=1.0, rate=1.0, build=None, pause=PAUSE):
    """One career. `quests` is None, "once" or "repeat". Gives back totals by band of levels.

    `own_share` is the experience of a kill time compared to a lone player, for a party.
    """
    result = {band: collections.Counter() for band in BANDS}
    done, exp = set(), 0.0
    allowed = [quest for quest in world.quests
               if quests and quest["race"] in (race, "both") and not quest["job"]
               and (bosses or not quest["boss_kills"])]
    known = {quest["quest"] for quest in world.quests}
    completed = set()

    def unlocked(quest):
        # One of the earlier quests is enough, as in the server. A chain behind a boss stays closed.
        previous = [other for other in quest["previous"] if other in known]
        return not previous or any(other in completed for other in previous)

    for level in range(1, CAP):
        band = result[next(band for band in BANDS if band[0] <= level < band[1])]
        gain = world.monster(level)[0] * own_share * rate
        need = world.need[level]
        band["exp"] += need

        def kill(count):
            nonlocal exp
            exp += count * gain
            band["kills"] += count
            if build:
                band["seconds"] += count * (world.seconds(build, level) + pause)

        def finish(quest, runs=1):
            nonlocal exp
            kill(quest["kills"] * runs)
            exp += quest["exp"] * runs
            completed.add(quest["quest"])
            band["quests"] += runs
            band["bosses"] += quest["boss_kills"] * runs
            band["quest_exp"] += quest["exp"] * runs
            band["quest_kills"] += quest["kills"] * runs
            band["seconds"] += QUEST_MINUTES * 60 * runs if build else 0

        while exp < need:
            open_quests = [quest for quest in allowed if quest["level"] <= level and quest["quest"] not in done and unlocked(quest)
                           and quest["limit"] not in ("Daily", "Unlimited")]
            if open_quests:
                quest = min(open_quests, key=lambda quest: (quest["level"], quest["quest"]))
                quest["left"] = quest.get("left", times(quest)) - 1
                if quest["left"] <= 0:
                    done.add(quest["quest"])
                    quest.pop("left")
                finish(quest)
                continue
            again = [quest for quest in allowed if quest["limit"] == "Unlimited" and quest["level"] <= level
                     and unlocked(quest) and quest["exp"] and quest["kills"] >= 100 and not quest["boss_kills"]] if quests == "repeat" else []
            if again:
                best = max(again, key=lambda quest: quest["exp"] / quest["kills"])
                # A first turn-in may unlock a different quest. Once completed,
                # the choices stay fixed until the next level, even at level 139.
                reward = best["exp"] + best["kills"] * gain
                runs = math.ceil((need - exp) / reward) if best["quest"] in completed else 1
                finish(best, runs)
                continue
            kill((need - exp) / gain)
            exp = need
        exp -= need
    for quest in allowed:
        quest.pop("left", None)
    return result


def total(result, key):
    return sum(band[key] for band in result.values())


def number(value):
    return f"{round(value):,}"


def rounded(value, digits=2):
    if value < 1:
        return "0"
    return f"{round(value, digits - 1 - math.floor(math.log10(value))):,.0f}"


def page(world):
    out = []
    say = out.append
    alone = play(world, "Chinese")
    careers = {race: play(world, race, "once") for race in ("Chinese", "European")}
    loops = {race: play(world, race, "repeat") for race in ("Chinese", "European")}
    say("# From level 1 to the highest level\n")
    say(f"How many kills, quests and hours a character needs to reach level {CAP} on this server. Written by "
        "`tools/leveling_estimate.py`, so change the tool and not this page.\n")
    say("These are estimates. The experience rules, monsters and quests are those of the server. The kill times are measured "
        "with its combat code. The [assumptions](#assumptions) matter most for the hours.\n")
    say(f"**Check the last ten levels against live iSRO.** The local level table requires {number(world.need[CAP - 1])} EXP "
        f"for {CAP - 1} to {CAP}. This dominates the results. The model excludes event boosts and other sources outside the listed scenarios.\n")
    say("## Short answer\n")
    say(f"At the rates of the default configuration (`experience = 1.0`), a lone player needs {number(sum(world.need[level] for level in range(1, CAP)))} EXP. "
        "Kills are ordinary monsters of the own level.\n")
    say("| | Kills | Quests | Hours |\n| --- | ---: | ---: | ---: |")

    def hours(race, quests, **more):
        found = [total(play(world, race, quests, build=(own, kind), **more), "seconds") / 3600 for own, kind, _ in BUILDS if own == race]
        low, high = min(found), max(found)
        return rounded(low) if rounded(low) == rounded(high) else f"{rounded(low)} to {rounded(high)}"
    for race in careers:
        say(f"| {race}, monsters only | {rounded(total(alone, 'kills'), 3)} | 0 | {hours(race, None)} |")
        say(f"| {race}, every quest without a boss | {rounded(total(careers[race], 'kills'), 3)} | {number(total(careers[race], 'quests'))} | {hours(race, 'once')} |")
        say(f"| {race}, also the training missions from level 100 again and again | {rounded(total(loops[race], 'kills'), 3)} | {number(total(loops[race], 'quests'))} | {hours(race, 'repeat')} |")
    say("\nThe hours are for the two builds of each race. Kills for quests are part of the kills.\n")
    share = 100 * sum(world.need[level] for level in range(100, CAP)) / sum(world.need[level] for level in range(1, CAP))
    say(f"Levels 100 to {CAP} take {share:.0f} percent of all experience.\n")

    say("## Kills and quests by level\n")
    say("| Levels | EXP needed | Kills without quests | Chinese: quests | Chinese: kills with them | European: quests | European: kills with them |")
    say("| --- | ---: | ---: | ---: | ---: | ---: | ---: |")
    for band in BANDS:
        cells = [number(alone[band]["exp"]), number(alone[band]["kills"])]
        for race in careers:
            cells += [number(careers[race][band]["quests"]), number(careers[race][band]["kills"])]
        say(f"| {band[0]} to {band[1]} | " + " | ".join(cells) + " |")
    cells = [number(total(alone, "exp")), number(total(alone, "kills"))]
    for race in careers:
        cells += [number(total(careers[race], "quests")), number(total(careers[race], "kills"))]
    say("| **All** | " + " | ".join(cells) + " |")
    say("\nQuests are done as soon as the level allows them, and those with a number of times are done that often. "
        "Quests of a job, daily quests and quests that hunt a boss are not in these numbers.\n")

    say("## Hours by level and build\n")
    say(f"With every quest without a boss, {PAUSE:g} seconds between two kills and {QUEST_MINUTES} minutes for each quest.\n")
    say("| Levels | " + " | ".join(name for *_, name in BUILDS) + " |\n| --- | " + " | ".join("---:" for _ in BUILDS) + " |")
    plays = [play(world, race, "once", build=(race, kind)) for race, kind, _ in BUILDS]
    for band in BANDS:
        say(f"| {band[0]} to {band[1]} | " + " | ".join(f"{result[band]['seconds'] / 3600:,.1f}" if band[1] <= 40 else number(result[band]["seconds"] / 3600) for result in plays) + " |")
    say("| **All** | " + " | ".join(number(total(result, "seconds") / 3600) for result in plays) + " |")
    say("\n| Days to the highest level | " + " | ".join(name for *_, name in BUILDS) + " |\n| --- | " + " | ".join("---:" for _ in BUILDS) + " |")
    for played in (2, 4, 8, 24):
        name = "Without a break" if played == 24 else f"{played} hours a day"
        say(f"| {name} | " + " | ".join(rounded(total(result, "seconds") / 3600 / played) for result in plays) + " |")

    say("\n## What changes the time\n")
    say("Hours for the same four builds, with every quest without a boss unless the line says otherwise.\n")
    say("| | " + " | ".join(name for *_, name in BUILDS) + " |\n| --- | " + " | ".join("---:" for _ in BUILDS) + " |")
    lines = [(f"As above, {PAUSE:g} s between two kills", {}), (f"{FAST:g} s between two kills", {"pause": FAST}), (f"{SLOW:g} s between two kills", {"pause": SLOW}),
             ("Also quests with a boss, without the time for the boss", {"bosses": True}),
             ("Party of 4 that shares experience, everybody kills", {"own_share": 1.6}), ("Party of 8 that shares experience, everybody kills", {"own_share": 2.4})]
    lines += [(f"`experience = {rate}.0`", {"rate": rate}) for rate in (2, 5, 10, 25, 50, 100)]
    for name, change in lines:
        say(f"| {name} | " + " | ".join(rounded(total(play(world, race, "once", build=(race, kind), **change), "seconds") / 3600) for race, kind, _ in BUILDS) + " |")
    say("\nThe rate multiplies the experience of monsters. The rewards of quests stay the same.\n")
    say("A sharing party gets 20 percent more for each member after the first and splits it. If all eight kill at the same speed, each gets 2.4 times the "
        "experience of a lone player.\n")

    say("## Quests that are left out\n")
    say(f"| Quests | Chinese | European | EXP in one round, up to level {CAP - 1} |\n| --- | ---: | ---: | ---: |")
    groups = [("Daily, can be done every day", lambda quest: quest["limit"] == "Daily"),
              ("With a boss, once", lambda quest: quest["boss_kills"] and quest["limit"] == "Once" and not quest["job"]),
              ("With a boss, again and again", lambda quest: quest["boss_kills"] and quest["limit"] == "Unlimited" and not quest["job"]),
              ("For a job", lambda quest: quest["job"])]
    for name, test in groups:
        found = [[quest for quest in world.quests if test(quest) and quest["level"] < CAP and quest["race"] in (race, "both")] for race in careers]
        say(f"| {name} | {len(found[0])} | {len(found[1])} | {number(sum(quest['exp'] for quest in found[0]))} |")
    say("\nThe bosses have millions of HP and come back after half an hour to several hours, so these quests are for groups.\n")

    say("## Assumptions\n")
    say(f"""- **Kill times:** [leveling-kill-times.tsv](leveling-kill-times.tsv) names the gear, skills and conditions of each line. Best ordinary gear of the level without upgrades or blue options, no timed buffs, one monster at a time, MP never runs out.
- **Between two kills:** {PAUSE:g} seconds to walk, pick up and drink. This is a guess. The Auto-Hunt of the official client alone waits 1 to 1.5 seconds before it picks something up.
- **Each quest:** {QUEST_MINUTES} minutes to walk and talk. Also a guess.
- **Monsters:** ordinary monsters near the player’s level, weighted by spawn count. This includes Jupiter and the Ice and Fire Temples. Champions and giants give more for more HP, so they change the number of kills more than the time.
- **Masteries** are kept at the level. With lower masteries monsters give less EXP and more SP.
- **Not counted:** deaths (2 percent of the level each), rest, wars and trade, premium bonuses, upgraded gear, buffs of others, attacks on several monsters.

Upgraded gear, area attacks and buffs make it faster, and deaths, crowded places and breaks make it slower. Real players can end up at half or double the hours.
""")
    say("## Write it again\n")
    say("""After a change of experience, combat, quests or monsters, from the root of the repository. The tests need `SILKROAD_MEDIA_PK2` and `SILKROAD_DATA_PK2`, and full paths for the files.

```powershell
$env:LEVELING_KILL_TIMES = "$PWD/docs/leveling-kill-times.tsv"
$env:LEVELING_QUESTS = "$PWD/docs/leveling-quests.tsv"
cargo test --locked -p silkroad-agent --bin silkroad-agent leveling -- --ignored
cargo test --locked -p silkroad-agent --bin silkroad-agent the_quests_for_the_levelling_estimate -- --ignored
python tools/leveling_estimate.py PATH_TO_TEXTDATA --write
```""")
    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("textdata", type=Path)
    parser.add_argument("--write", action="store_true")
    options = parser.parse_args()
    text = page(World(options.textdata))
    if options.write:
        (DOCS / "leveling-estimate.md").write_text(text, encoding="utf-8", newline="\n")
    else:
        print(text)


if __name__ == "__main__":
    main()
