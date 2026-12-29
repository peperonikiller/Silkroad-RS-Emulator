"""Build the 1.710 fountain NPC delta from a private 1.709 table export and V3 model."""
import argparse
import math
from pathlib import Path
import struct

CODE = "NPC_RUSTY_RAT"
GREETING = "SN_" + CODE + "_BS"
MESSAGE = ("I'm Rusty, chief cheese inspector of RustyRoad! We're building a Silkroad server in Rust. "
           "Caravans are rolling, heroes are earning titles, and we're still testing quests and battles. "
           "If you spot a bug, tell the team. If you spot cheese, tell ME. In confidence.")


def tables(source, dest):
    def read(file):
        return (source / file).read_text(encoding="utf-16")

    def entries(table):
        for file in read(table + ".txt").splitlines():
            if file.strip():
                for line in read(file.strip().lower()).splitlines():
                    row = line.split("\t")
                    if len(row) > 2 and row[1].isdigit():
                        yield row

    def append(file, line):
        data = (source / file).read_bytes()
        if not data.startswith(b"\xff\xfe"):
            raise ValueError(file)
        sep = "" if data.endswith(b"\n\0") else "\r\n"
        (dest / file).write_bytes(data + (sep + line + "\r\n").encode("utf-16le"))

    def new(table, num, row):
        part = f"{table}_{num}.txt"
        if (source / part).exists() or any(r[1] == str(row[1]) or r[2] == row[2] for r in entries(table)):
            raise ValueError(f"Collision in {table}")
        append(table + ".txt", part)
        (dest / part).write_bytes(("\t".join(map(str, row)) + "\r\n").encode("utf-16"))

    def localized(num, key, text):
        return [1, num, key] + [text if i in (3, 9, 13, 14, 15, 16) else 0 for i in range(3, 17)]

    dest.mkdir(parents=True, exist_ok=True)
    if any(r[1] == "60002" for r in entries("itemdata")) or any(
            line.startswith("60002\t") for line in read("npcpos.txt").splitlines()) or CODE in read("npcchat.txt"):
        raise ValueError("Already assigned")
    chars = list(entries("characterdata"))
    if not any(r[1:3] == ["60001", "MOB_RUSTY_RAT"] for r in chars):
        raise ValueError("Requires the V3 rat release")
    guard = "NPC_CH_SOLDIER_EA1"
    npc = next(r for r in chars if r[2] == guard and r[0] == "1")
    info = next(r for r in entries("characterinfo") if r[2] == guard and r[0] == "1")
    npc[1:6] = [60002, CODE, "Rusty the Rat", "xxx", "SN_" + CODE]
    npc[52] = r"mob\china\rustysnif.bsr"
    info[1:3] = [6002, CODE]
    info[4], info[10] = "1.5", "0,10,-6"
    new("characterdata", 60200, npc)
    new("characterinfo", 6200, info)
    new("textdata_object", 60300, localized(60002, npc[5], npc[3]))
    # Same quest dictionary as Speech&Name, on a launcher-safe path.
    new("textquest_otherstring", 6100, localized(60002, GREETING, MESSAGE))
    append("npcchat.txt", f"1\t{CODE}\t{GREETING}\t{GREETING}")
    append("npcpos.txt", "60002\t25000\t895\t-32.5\t935")


def turn(track, pivot, axis, angle):
    # V3 stores absolute transforms under one root. Rotate both the joint
    # and its origin so the jaw, eyes and ears follow the head.
    x, y, z, w, *pos = track
    i, j = (axis + 1) % 3, (axis + 2) % 3
    a, b = pos[i] - pivot[i], pos[j] - pivot[j]
    pos[i] = pivot[i] + a * math.cos(angle) - b * math.sin(angle)
    pos[j] = pivot[j] + b * math.cos(angle) + a * math.sin(angle)
    c, s = math.cos(angle / 2), math.sin(angle / 2)
    q = [x, y, z]
    q[i], q[j] = c * q[i] - s * q[j], c * q[j] + s * q[i]
    q[axis], w = c * q[axis] + s * w, c * w - s * q[axis]
    return [*q, w, *pos]


def idle(data, second):
    data = bytearray(data)
    if data[:12] != b"JMXVBAN 0102":
        raise ValueError("Unexpected animation format")
    def word(at):
        return struct.unpack_from("<I", data, at)[0]
    start = 24 + word(20)
    frames = word(start + 12)
    offset = start + 16 + 4 * frames
    if word(offset) != 42:
        raise ValueError("Unexpected rig")
    offset += 4
    tracks = []
    for bone in range(42):
        size = word(offset)
        name = data[offset + 4:offset + 4 + size].decode()
        offset += 4 + size
        if word(offset) != frames or name != (f"Live{bone:02}" if bone else "[root]"):
            raise ValueError(name)
        tracks.append(offset + 4)
        offset += 4 + frames * 28
    if offset != len(data):
        raise ValueError("Unexpected track size")
    for frame in range(1, frames - 1):
        t = word(start + 16 + 4 * frame) / word(start)
        def pulse(center, width):
            return (1 + math.cos(math.pi * min(1, abs(t - center) / width))) / 2
        sniff = sum(pulse(k, .062) for k in (.16, .29, .42))
        tilt = (.45 if second else -.36) * pulse(.32, .29)
        # Ballistic hops with a short wind-up, landing and a smaller rebound.
        def hop(at, span):
            u = (t - at) / span
            return max(0, 4 * u * (1 - u))
        lift = 1.85 * hop(.53, .21) + .82 * hop(.78, .14)
        crouch = .38 * pulse(.505, .065) + .26 * pulse(.76, .04) + .16 * pulse(.94, .04)
        poses = [struct.unpack_from("<7f", data, base + 28 * frame) for base in tracks]
        for k in range(1, len(tracks)):
            p = list(poses[k])
            if k in (3, 4, 5, 6, 13, 14):
                p = turn(p, poses[3][4:], 0, .26 * sniff)
                p = turn(p, poses[3][4:], 2, tilt)
                p[5] += .32 * sniff
                if k in (5, 13):
                    p = turn(p, p[4:], 2, (.5 if k == 5 else -.5) * sniff)
            if k == 4:
                p[5] -= .16 * sniff
            p[5] += lift - crouch * min(1, max(0, (p[5] - .6) / 4))
            struct.pack_into("<7f", data, tracks[k] + 28 * frame, *p)
    return data.replace(b"rustyrat3_", b"rustysnif_")


def model(source, dest):
    desc = Path("res/mob/china")
    anim = Path("prim/ani/mob/china")
    (dest / desc).mkdir(parents=True, exist_ok=True)
    (dest / anim).mkdir(parents=True, exist_ok=True)
    bsr = (source / desc / "rustyrat3.bsr").read_bytes()
    if bsr.count(b"rustyrat3_stand") != 2:
        raise ValueError("Wrong V3 descriptor")
    (dest / desc / "rustysnif.bsr").write_bytes(bsr.replace(b"rustyrat3_stand", b"rustysnif_stand"))
    for i in [1, 2]:
        clip = (source / anim / f"rustyrat3_stand0{i}.ban").read_bytes()
        (dest / anim / f"rustysnif_stand0{i}.ban").write_bytes(idle(clip, i == 2))


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    for name in ("tables", "model", "output"):
        args.add_argument(name, type=Path)
    a = args.parse_args()
    a.output.mkdir(parents=True, exist_ok=False)
    tables(a.tables, a.output / "media.pk2/server_dep/silkroad/textdata")
    model(a.model, a.output / "data.pk2")
