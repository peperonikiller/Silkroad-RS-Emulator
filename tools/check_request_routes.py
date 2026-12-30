"""Static routing evidence for fixed iSRO 1.696 requests, not a gameplay test.

Run python tools/check_request_routes.py [path-to-reference-exe] from the server.
Optional binary verification uses the same fingerprint as official_requests.
"""
from pathlib import Path
import re
import sys

from official_requests import ROOT, packet_types, writers

AGENT = ROOT / "silkroad-agent/src"
PROTOCOL = ROOT / "crates/silkroad-protocol/src"
FIXTURE = Path(__file__).with_name("requests_1696.txt")
UNDECODED = {int(value, 16) for value in """
3585 703F 70C0 70C7 70ED 70F6 7121 7160 7259 725A
7450 7451 74F8 7580 7581 7583 7586 758A 7619
""".split()}
# Job Temple is tracked separately. 3555 is a console path, not a player action.
PENDING = {0x74DF, 0x74E0}
CONSOLE = 0x3555


def source(path):
    raw = path.read_text(encoding="utf-8")
    return re.sub(r"//[^\n]*|/\*.*?\*/", "", raw, flags=re.S)


def registrations():
    registry = source(AGENT / "net/registry.rs")
    parts = [registry]
    modules = set(re.findall(r"silkroad_protocol::(\w+)::register_agent_packets", registry))
    methods = set(re.findall(r"\.(register_\w+_packets)\(", registry))
    for path in PROTOCOL.glob("*.rs"):
        text = source(path)
        for name, body in re.findall(r"fn (register_\w+_packets)\([^;{}]*\)[^;{}]*\{([^{}]*)\}", text):
            if name in methods or (name == "register_agent_packets" and path.stem in modules):
                parts.append(body)
    for module in set(re.findall(r"crate::(\w+)::register\(", "\n".join(parts))):
        text = source(PROTOCOL / f"{module}.rs")
        parts.append(text.split("fn register(")[1].split("\n}")[0])
    return set(re.findall(r"\.register(?:_incoming)?::<(?:\w+::)*(\w+)>", "\n".join(parts)))


def dispatch_types(body):
    routes = set(re.findall(r"friend!\(\s*(\w+),", body))
    routes.update(re.findall(r"into_packet::<(?:\w+::)*(\w+)>", body))
    for items in re.findall(r"handle_packets!\([^[]*\[([^]]*)\]", body):
        routes.update(item.strip().split("::")[-1] for item in items.split(",") if item.strip())
    return routes


def routes():
    body = source(AGENT / "input/system.rs").split("fn dispatch_events(")[1].split("\n}")[0]
    result = dispatch_types(body)
    for module in re.findall(r"crate::game::(\w+)::classify\(packet\)", body):
        path = AGENT / "game" / module / ("input.rs" if module == "exchange" else "mod.rs")
        classifier = source(path).split("fn classify(")[1].split("\n}")[0]
        result.update(re.findall(r"(\w+)::ID\s*=>", classifier))
    return result


def audit(ids, types, registered, routed):
    missing, gaps = set(), set()
    for op in ids - {CONSOLE}:
        candidates = types.get(op, set()) & registered
        if not candidates:
            missing.add(op)
        elif not candidates & routed:
            gaps.add(op)
    return missing, gaps


def display(ids):
    return " ".join(f"{op:04X}" for op in sorted(ids)) or "none"


def main():
    ids = {int(token, 16) for token in FIXTURE.read_text().split()}
    if len(ids) != 215 or CONSOLE not in ids:
        sys.exit("Unexpected reference fixture")
    if len(sys.argv) > 1:
        sites = writers(Path(sys.argv[1]).read_bytes(), full_range=True)
        if set(sites) != ids or sum(map(len, sites.values())) != 506:
            sys.exit("Reference scan disagrees with fixture")
    missing, gaps = audit(ids, packet_types(), registrations(), routes())
    print(f"{len(ids)} fixed IDs, {len(ids)-len(missing)-len(gaps)-1} with routing evidence, 3555 console excluded")
    print("No registration found:", display(missing))
    print("No dispatch found:", display(gaps))
    if missing - UNDECODED or gaps - PENDING:
        sys.exit("New gaps require review")


if __name__ == "__main__":
    main()
