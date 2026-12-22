"""Read-only local login timeline. Do not print credentials or raw dump data."""
from datetime import datetime, timezone
from pathlib import Path
import re
import struct

ROOT = Path(__file__).resolve().parents[2]
LOGS = ROOT / "logs"
STAGES = {
    "Client requested TCP ping servers": "server list ping",
    "Gateway LoginRequest": "login requested",
    "Gateway login handoff": "handoff scheduled",
    "Client disconnected before reservation": "abandoned before reservation",
    "Agent authentication accepted": "agent accepted",
    "Roster requested": "roster requested",
    "Roster queued": "roster queued",
    "Character join requested": "join requested",
    "Finished loading.": "world loaded",
}


def crash(path):
    # MINIDUMP_HEADER.TimeDateStamp is Unix time even when the filename is local.
    with path.open("rb") as stream:
        def read_at(offset, layout):
            stream.seek(offset)
            return struct.unpack(layout, stream.read(struct.calcsize(layout)))

        magic, _, count, directory, _, timestamp = read_at(0, "<4s5I")
        if magic != b"MDMP" or count > 4096:
            return None
        for index in range(count):
            kind, size, offset = read_at(directory + 12 * index, "<III")
            if kind == 6 and size >= 32:
                code, _, _, address = read_at(offset + 8, "<IIQQ")
                label = f"client exception 0x{code:08X} at 0x{address:08X}"
                if address == 0x72E1B1:
                    label += " (1.696 reference loading)"
                return datetime.fromtimestamp(timestamp, timezone.utc), label


def timeline():
    events = set()
    for pattern in ("gateway*.log", "gateway*.err", "agent*.log", "agent*.err"):
        for path in LOGS.glob(pattern):
            with path.open(encoding="utf-8", errors="replace") as stream:
                for line in stream:
                    stage = next((v for k, v in STAGES.items() if k in line), None)
                    if not stage:
                        continue
                    try:
                        when = datetime.fromisoformat(line.split()[0].replace("Z", "+00:00"))
                    except (ValueError, IndexError):
                        continue
                    if when.tzinfo is None:
                        continue
                    fields = re.findall(r"\b(?:wait_ms|elapsed_ms|id|count)=\d+", line)
                    events.add((when, " ".join([stage, *fields])))
    for path in (ROOT / "Local-Client" / "Dump").glob("*.dmp"):
        try:
            event = crash(path)
        except (OSError, OverflowError, ValueError, struct.error):
            continue
        if event:
            events.add(event)
    return sorted(events)


if __name__ == "__main__":
    events = timeline()
    for when, label in events[-32:]:
        print(when.astimezone().isoformat(timespec="milliseconds"), label)
