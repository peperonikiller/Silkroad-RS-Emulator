"""Build a local GM-only overlay from extracted Global tables and the owner's approved V3 export with direct joint tracks."""
from pathlib import Path
import argparse

CODE = 'MOB_RUSTY_RAT'
MOVES = [
    # id, code suffix, name, animation time (ms), range, physical attack
    (60101, 'HOOK', 'Hook Slash', 2400, 10, 19, 21),
    (60102, 'OVERHEAD', 'Overhead Chop', 2500, 10, 29, 34),
    (60103, 'LUNGE', 'Saber Lunge', 1266, 25, 22, 26),
]


def build(source, model, dest):
    media = dest / 'media.pk2/server_dep/silkroad/textdata'
    assets = dest / 'data.pk2'
    files = {}

    def table(name, ids, codes, col=2):
        index = source / (name + '.txt')
        files[name] = index.read_text(encoding='utf-16')
        found = {}
        for entry in files[name].splitlines():
            part = source / entry.strip().lower()
            for line in part.read_text(encoding='utf-16').splitlines():
                fields = line.split('\t')
                if len(fields) <= col or not fields[1].isdigit():
                    continue
                if int(fields[1]) in ids or fields[col].upper() in codes:
                    raise ValueError(f'Existing entry in {entry}: {fields[1]} {fields[col]}')
                if fields[0] == '1' and fields[1] in templates.get(name, ()):
                    found[fields[1]] = fields
        return found

    def add(name, rows, number):
        filename = f'{name}_{number}.txt'
        if (source / filename).exists():
            raise ValueError(filename)
        lines = ['\t'.join(map(str, row)) for row in rows]
        files[name + '.txt'] = files.pop(name).rstrip('\n') + '\n' + filename + '\n'
        files[filename] = '\n'.join(lines) + '\n'

    templates = {'characterdata': ['1933'], 'characterinfo': ['292'], 'textdata_object': ['2'],
                 'skilldata': ['160'], 'skillaniset': ['639'], 'skilleffectset': ['2139']}
    table('itemdata', {60001}, {CODE})
    del files['itemdata']
    mob = table('characterdata', {60001}, {CODE})['1933']
    info = table('characterinfo', {6001}, {CODE})['292']
    label = table('textdata_object', {60001}, {'SN_' + CODE})['2']
    if mob[2] != 'MOB_CH_MANGNYANG' or info[2] != mob[2] or label[2] != mob[5]:
        raise ValueError('Wrong base creature')
    mob[1:6] = [60001, CODE, 'Rusty Rat', 'xxx', 'SN_' + CODE]
    mob[52] = r'mob\china\rustyrat3.bsr'
    mob[57], mob[59], mob[79] = 10, 3000, 0
    mob[83:93] = [move[0] for move in MOVES] + [0] * 7
    mob[93] = 0
    info[1:3] = [6001, CODE]
    info[7] = r'res\mob\common\rustyrat3_die.bsr'
    label[1:3] = [60001, 'SN_' + CODE]
    for i in (3, 9, 13, 14, 15, 16):
        label[i] = 'Rusty Rat'
    add('characterdata', [mob], 60100)
    add('characterinfo', [info], 6100)
    add('textdata_object', [label], 60200)
    codes = {'MSKILL_RUSTY_RAT_' + move[1] for move in MOVES}
    skill = table('skilldata', {m[0] for m in MOVES}, codes, 3)['160']
    ani = table('skillaniset', range(6001, 6004), codes, 3)['639']
    effect = table('skilleffectset', range(7001, 7004), codes, 3)['2139']
    if not (skill[3] == ani[3] == effect[3] == 'MSKILL_CH_MANGNYANG_ATTACK01'
            and skill[69:78] == '6386804 5 200 19 21 100 28003 2 1'.split() and ani[10] == 'ANI_ATTACK1'):
        raise ValueError('Expected one physical impact')
    skills, animations, effects = [], [], []
    for i, (sid, suffix, title, ms, reach, low, high) in enumerate(MOVES, 1):
        s, a, e = skill.copy(), ani.copy(), effect.copy()
        s[1], s[3], s[4] = sid, 'MSKILL_RUSTY_RAT_' + suffix, title
        s[13], s[21], s[72], s[73] = ms, reach, low, high
        a[1:4] = [6000 + i, title, s[3]]
        a[10] = f'ANI_ATTACK{i}'
        e[1:4] = [7000 + i, title, s[3]]
        skills.append(s)
        animations.append(a)
        effects.append(e)
    add('skilldata', skills, 60200)
    add('skillaniset', animations, 6100)
    add('skilleffectset', effects, 7100)
    payload = {}
    for p in model.rglob('*'):
        if not p.is_file():
            continue
        key = p.relative_to(model).as_posix().lower()
        b = p.read_bytes()
        if key in ('res/mob/china/mangnyang.bsr', 'res/mob/common/mangnyang_die.bsr'):
            key = key.replace('mangnyang', 'rustyrat3')
            if b.count(b'mangnyang') != 1:
                raise ValueError(key)
            b = b.replace(b'mangnyang', b'rustyrat3')
        elif not (key.startswith('prim/') and p.stem.startswith(('rustyfall', 'rustyrat3'))):
            raise ValueError(key)
        payload[key] = b
    if len(payload) != 41 or not all(k in payload for k in
            ['res/mob/china/rustyrat3.bsr', 'res/mob/common/rustyrat3_die.bsr']):
        raise ValueError('Expected complete V3 export')
    for name, content in files.items():
        payload_path = media / name
        payload_path.parent.mkdir(parents=True, exist_ok=True)
        payload_path.write_bytes(content.replace('\n', '\r\n').encode('utf-16'))
    for name, content in payload.items():
        (assets / name).parent.mkdir(parents=True, exist_ok=True)
        (assets / name).write_bytes(content)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ['source', 'model', 'dest']:
        parser.add_argument(arg, type=Path)
    args = parser.parse_args()
    build(args.source, args.model, args.dest)
