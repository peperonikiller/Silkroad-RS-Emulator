"""Index localizable NPC dialogue by key without embedding localized text."""
import argparse
from pathlib import Path
from npc_shops import rows

OUTPUT = Path(__file__).resolve().parents[1] / "silkroad-agent/data/npc-dialogue-1696.tsv"


def catalogue(directory):
    keys = {
        row[2]
        for file in directory.iterdir()
        if file.name.lower().startswith("textquest_speech&name_") and file.suffix.lower() == ".txt"
        for row in rows(directory, file.name)
        if len(row) > 9 and row[0] == "1" and row[2].startswith("SN_NPC_")
        and row[9].strip() not in ("", "0")
    }
    chats = {r[1]: r[2:4] for r in rows(directory, "NpcChat.txt") if len(r) >= 4 and r[0] == "1"}
    codes = set(chats) | {k[3:-3] for k in keys if k.endswith(("_BS", "_QS", "_PS"))}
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
