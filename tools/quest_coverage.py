"""Correlate packed quest route test output with extracted 1.696 metadata."""
import argparse
import collections
import csv
import re
from pathlib import Path
from npc_shops import rows
from unoffered_quests import reason, reasons

ROOT = Path(__file__).resolve().parents[1]
CAP = 110


def export(directory, report, output):
    def table(name):
        for (file,) in rows(directory, name + ".txt"):
            for row in rows(directory, file):
                if row[0] == "1":
                    yield row

    quests = {int(r[1]): r for r in table("questdata")}
    contents = {r[0]: r for r in rows(directory, "questcontentsdata.txt")}
    names = {r[2]: r[9] for r in table("textquest_speech&name") if len(r) > 9 and r[9] != "0"}
    rewards = collections.Counter(int(r[0]) for r in rows(directory, "refquestrewarditems.txt"))
    supported = set()
    for name in ["regional_quests", "egypt_data", "supplier_data", "more_quests_data", "egypt_temple_data"]:
        src = (ROOT / "silkroad-agent/src/game" / (name + ".rs")).read_text()
        for raw_id, code in re.findall(r'id: (\d+), code: "([^"]+)"', src):
            qid = int(raw_id)
            if quests[qid][2] != code or qid in supported:
                raise ValueError((qid, code))
            supported.add(qid)
    lamps = (ROOT / "silkroad-agent/src/game/lamp_quests.rs").read_text()
    for raw_id, code in re.findall(r'lamp!\((\d+), "([^"]+)"', lamps):
        if quests[int(raw_id)][2] != code or int(raw_id) in supported:
            raise ValueError((raw_id, code))
        supported.add(int(raw_id))
    gifts = (ROOT / "silkroad-agent/src/game/weekend_gifts.rs").read_text()
    for raw_id, code in re.findall(r'gift!\((\d+), "([^"]+)"', gifts):
        if quests[int(raw_id)][2] != code or int(raw_id) in supported:
            raise ValueError((raw_id, code))
        supported.add(int(raw_id))
    lamp_ids = {int(raw_id) for raw_id, _ in re.findall(r'lamp!\((\d+), "([^"]+)"', lamps)}
    log = report.read_text(encoding="utf-8-sig")
    reached = re.search(r"^REACHABLE (\d+) total", log, re.M)
    blocked = {int(k): v for v, k in re.findall(r"^(MISSING|ROUTE|REQUIRES) (\d+) ", log, re.M)}
    route = {int(k): line for line, k in re.findall(r"^(ROUTE (\d+) .*giver=true receiver=true.*)$", log, re.M)}
    if not reached or "test result: ok." not in log or not blocked.keys() <= supported or (
            len(supported) - len(blocked) != int(reached[1])):
        raise ValueError("Run the packed_quest_routes test against this build first")
    with output.open("w", encoding="utf-8", newline="") as stream:
        out = csv.writer(stream, delimiter="\t", lineterminator="\n")
        out.writerow(["id", "code", "level", "name", "status", "giver", "turn_in", "objectives", "item_reward_rows", "reason"])
        counts = collections.Counter()
        for qid, row in sorted(quests.items()):
            info = contents[row[2]]
            status = blocked.get(qid, "AVAILABLE" if qid in supported else "NO_RULE")
            # The managers offer a lamp quest for ten levels only. The report asks at level 110.
            if qid in lamp_ids and int(row[3]) <= CAP and f"targets=true level={row[3]}" in route.get(qid, ""):
                status = "AVAILABLE"
            counts[status] += 1
            why = reason(qid, int(row[3])) if status in ("NO_RULE", "REQUIRES", "ROUTE") else ""
            out.writerow([qid, row[2], row[3], names.get(row[5], row[5]), status, info[17], info[18],
                          ", ".join(x for x in info[5:13] if x not in ("xxx", "0", "")), rewards[qid], why])
    left_out = {q for q in reasons() if q in supported and q not in blocked}
    if left_out:
        raise ValueError(("Offered in spite of a reason", left_out))
    print(len(quests), dict(counts))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--report", type=Path, default=ROOT / "target/npc-routes.log")
    parser.add_argument("--output", type=Path, default=ROOT / "docs/quest-coverage.tsv")
    args = parser.parse_args()
    export(args.directory, args.report, args.output)
