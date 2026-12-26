"""Build one immutable cumulative launcher release. Input archives stay read-only."""
import argparse
import lzma
import re
import struct
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory


def encode(raw):
    if not 0 < len(raw) <= 64 * 1024**2:
        raise ValueError("invalid entry length")
    # Native CDN envelope: DWORD allocation, no BCJ filter, LZMA-alone with known size.
    stream = lzma.compress(raw, format=lzma.FORMAT_ALONE, preset=5)
    stream = stream[:5] + struct.pack("<Q", len(raw)) + stream[13:]
    if lzma.decompress(stream, format=lzma.FORMAT_ALONE) != raw:
        raise ValueError("LZMA round trip failed")
    return struct.pack("<IB", len(raw), 0) + stream


def build(helper, packs, root, version, entries):
    if not 0 < version < 2**32 or not 1 <= len(entries) <= 512:
        raise ValueError("invalid version or count")
    if len({x.lower() for x in entries}) != len(entries):
        raise ValueError("duplicate path")
    for name in entries:
        if (len(name) > 180 or not re.fullmatch(r"(media|data|particles|map|music)\.pk2(/[a-zA-Z0-9_-][a-zA-Z0-9_.-]*)+", name)
                or any(p.endswith(".") for p in name.split("/"))
                or name.lower().split(".")[-1] in "exe com dll ps1 bat cmd js vbs msi hta lnk".split()):
            raise ValueError("use archive.pk2/relative/path with safe ASCII names")
    root.mkdir(parents=True, exist_ok=True)
    dest = root / str(version)
    if dest.exists():
        raise FileExistsError("release already exists")
    with TemporaryDirectory(dir=root) as stage:
        directory = Path(stage) / "release"
        index = []
        for name in entries:
            data = subprocess.check_output([str(helper.resolve()), str(packs), name])
            if len(data) < 4 or struct.unpack("<I", data[:4])[0] != len(data) - 4:
                raise ValueError("truncated entry")
            payload = encode(data[4:])
            out = directory / name
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_bytes(payload)
            index.append(f"{len(payload)} {name}\n")
        (directory / "index.txt").write_bytes("".join(index).encode("ascii"))
        directory.rename(dest)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    for option in ("helper", "packs", "root"):
        cli.add_argument(option, type=Path)
    cli.add_argument("version", type=int)
    cli.add_argument("entries", nargs="+")
    build(**vars(cli.parse_args()))
