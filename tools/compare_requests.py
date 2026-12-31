"""Compare what two clients asked the server for, from recordings of the same scene.

    python tools/compare_requests.py <reference folder> <other folder>

A folder holds one sub-folder per scene with the .jsonl files that the server wrote
(SILKROAD_PACKET_RECORD, see docs/request-comparison.md). Several takes of a scene go
into take folders below it; whatever differs between takes of the reference client is
not reported as a difference. Exit code 1 means that something differs.
"""
from collections import Counter, defaultdict
from pathlib import Path
import json
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
# Sent on a timer or once per mouse move. How often says nothing about the scene.
PACED = {"2002", "7021", "7023", "7024", "3091"}
# Starts with the ID of an object, a player or a party entry, which is different in every session.
OBJECT_FIRST = {"703C", "7045", "7046", "704B", "7060", "706A", "706B", "7081", "7168"}
# As long as the account or character name in it.
NAMED = {"6103", "610A", "7001"}
# A character enters the world with 7001. The sign-in belongs to the scene login only.
ENTER, SETTLE_MS = "7001", 10_000


def names():
    """Request type for each ID, from the shared protocol crates."""
    found = {"2002": "KeepAlive"}
    for crate in ("silkroad-protocol", "silkroad-gateway-protocol", "silkroad-base-protocol"):
        for path in sorted((ROOT / "crates" / crate / "src").rglob("*.rs")):
            text = path.read_text(encoding="utf-8")
            for op, kind in re.findall(r"#\[packet\(opcode = 0x([0-9A-Fa-f]{4})[^\n]*\n(?:\s*#\[[^\n]*\n)*\s*pub (?:struct|enum) (\w+)", text):
                found.setdefault(op.upper(), kind)
    return found


def official():
    """Every request that the 1.696 executable can build."""
    return set(ROOT.joinpath("tools/requests_1696.txt").read_text().split())


def read(folder):
    rows = []
    # The name starts with the time at which the connection opened: gateway, then agent.
    for index, path in enumerate(sorted(folder.glob("*.jsonl"))):
        for line in path.read_text(encoding="utf-8").splitlines():
            try:
                rows.append((index, json.loads(line)))
            except ValueError:
                pass  # the last line of a server that was stopped
    return rows


def requests(rows):
    return [r for _, r in rows if r["dir"] == "in" and not r["op"].startswith(("5", "9"))]


def without_sign_in(rows):
    """What follows the first seconds in the world, during which a scene stands still."""
    for index, r in rows:
        if r["dir"] == "in" and r["op"] == ENTER:
            return [(i, x) for i, x in rows if i > index or i == index and x["ms"] > r["ms"] + SETTLE_MS]
    return rows


def takes(scene):
    folders = [d for d in sorted(scene.iterdir()) if d.is_dir()]
    trim = (lambda rows: rows) if scene.name == "login" else without_sign_in
    return [requests(trim(read(d))) for d in folders or [scene]]


def order(take):
    """The requests in the order in which each was first sent."""
    return list(dict.fromkeys(r["op"] for r in take if r["op"] not in PACED))


def shapes(group):
    """For each ID: the first byte (usually the operation) and the length."""
    found = defaultdict(set)
    for take in group:
        for r in take:
            head = "" if r["op"] in OBJECT_FIRST | NAMED or "hex" not in r else r["hex"][:2]
            found[r["op"]].add((head, 0 if r["op"] in NAMED else r["len"]))
    return found


def compare(reference, other, name):
    label = lambda op: f"{op} {name.get(op, 'unknown')}"
    lines = []
    seen_by = lambda group: [set(r["op"] for r in take) for take in group]
    a, b = seen_by(reference), seen_by(other)
    for op in sorted(set.intersection(*a) - set.union(*b)):
        lines.append(f"missing   {label(op)}")
    for op in sorted(set.union(*a) - set.intersection(*a) - set.union(*b)):
        lines.append(f"sometimes {label(op)}: only in some reference takes, never in the other client")
    for op in sorted(set.union(*b) - set.union(*a)):
        lines.append(f"extra     {label(op)}")
    first, second = shapes(reference), shapes(other)
    for op in sorted(set(first) & set(second)):
        if new := second[op] - first[op]:
            show = lambda items: ", ".join(f"{head}.. {size} bytes" for head, size in sorted(items))
            lines.append(f"contents  {label(op)}: {show(new)}, reference {show(first[op])}")
    counts = lambda group, op: [sum(r["op"] == op for r in take) for take in group]
    for op in sorted((set(first) & set(second)) - PACED):
        x, y = counts(reference, op), counts(other, op)
        if max(y) < min(x) or min(y) > max(x):
            span = lambda v: str(v[0]) if min(v) == max(v) else f"{min(v)}-{max(v)}"
            lines.append(f"count     {label(op)}: {span(y)}, reference {span(x)}")
    # Pairs that every reference take has in one order and every other take in the other.
    shared = [op for op in order(reference[0]) if all(op in order(t) for t in reference + other)]
    before = lambda group, x, y: all(order(t).index(x) < order(t).index(y) for t in group)
    for i, x in enumerate(shared):
        for y in shared[i + 1:]:
            if before(reference, x, y) and before(other, y, x):
                lines.append(f"order     {label(x)} comes before {label(y)} in the reference")
    return lines


def main(reference, other):
    name, different, covered = names(), False, set()
    for scene in sorted(d for d in Path(reference).iterdir() if d.is_dir()):
        first = takes(scene)
        for folder in [d for d in scene.iterdir() if d.is_dir()] or [scene]:
            covered |= {r["op"] for r in requests(read(folder))}
        partner = Path(other) / scene.name
        print(f"\n== {scene.name}")
        if not partner.is_dir():
            print("not recorded with the other client")
            continue
        second = takes(partner)
        if not all(first) or not all(second):
            print("a take has no requests")
            different = True
            continue
        lines = compare(first, second, name)
        different |= bool(lines)
        print("\n".join(lines) or "same requests")
    left = sorted(official() - covered)
    print(f"\n{len(official()) - len(left)} of {len(official())} official requests recorded. Not yet:")
    print(", ".join(f"{op} {name.get(op, '?')}" for op in left))
    return int(different)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    sys.exit(main(*sys.argv[1:]))
