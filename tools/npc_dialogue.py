"""Index localizable NPC dialogue by key without embedding localized text."""
import argparse
import re
from pathlib import Path
from npc_shops import rows

OUTPUT = Path(__file__).resolve().parents[1] / "silkroad-agent/data/npc-dialogue-1696.tsv"


def speech_rows(path):
    # A locale can span physical lines. Service and numeric ID delimit records.
    raw = path.read_bytes()
    data = raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig")
    for record in re.split(r"(?m)^(?=[01]\t[0-9]+\t)", data):
        if record:
            yield record.rstrip("\r\n").split("\t")


def catalogue(directory):
    keys = {
        row[2]
        for file in directory.iterdir()
        if (file.name.lower().startswith("textquest_speech&name_")
            or file.name.lower() == "textquest_otherstring_6100.txt") and file.suffix.lower() == ".txt"
        for row in speech_rows(file)
        if len(row) > 9 and row[0] == "1" and row[2].startswith("SN_")
        and row[9].strip() not in ("", "0")
    }
    chats = {r[1]: r[2:4] for r in rows(directory, "NpcChat.txt") if len(r) >= 4 and r[0] == "1"}
    codes = set(chats) | {k[3:-3] for k in keys if k.startswith("SN_NPC_") and k.endswith(("_BS", "_QS", "_PS"))}
    for code in sorted(codes):
        base, secondary = chats.get(code, ("", ""))
        greeting = next((k for k in (secondary, base, f"SN_{code}_BS") if k in keys), "")
        prompt = f"SN_{code}_QS"
        if greeting or prompt in keys:
            yield code, greeting or prompt, prompt if prompt in keys else greeting


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    data = list(catalogue(parser.parse_args().directory))
    OUTPUT.write_bytes("".join("\t".join(r) + "\n" for r in data).encode())
    print(f"Indexed {len(data)} NPC dialogue records")
