#!/usr/bin/env python3
"""Tấn công ADR-M8-20: `v := k·y + c` rồi dùng quan hệ v − y; `--checks=proven` phải giống `--checks=all`.
Dùng: python3 tools/scaled_rel_fuzz.py <đường dẫn gritc> <hạt đầu> <số hạt> [interpreter|llvm] (backend của phía `proven`; phía `all` luôn
thông dịch; với llvm chỉ so mã thoát). Chỉ in DIFF/ICE (tối đa 5 mỗi loại) và bảng đếm;
chương trình gây DIFF/ICE được giữ trong thư mục tạm in ở dòng cuối. Thoát 1 nếu có DIFF/ICE."""
import os, random, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

GRITC = os.path.abspath(sys.argv[1])
FIRST, COUNT = int(sys.argv[2]), int(sys.argv[3])
PROVEN = sys.argv[4] if len(sys.argv) > 4 else 'interpreter'
W = tempfile.mkdtemp(prefix='scaled_rel_')
BITS = {'u8': (0, 255), 'u16': (0, 65535), 'u32': (0, 2**32 - 1), 'u64': (0, 2**64 - 1), 'i8': (-128, 127), 'i32': (-2**31, 2**31 - 1)}


def lit(v, t):
    return f'{v}{t}' if v >= 0 else f'(0{t} - {-v}{t})'


def scaled(R, t, y):
    k = R.choice([2, 2, 3, 4, 5])
    c = R.choice([0, 1, 1, 2, 3])
    sign = R.choice(['+', '+', '-'])
    K, C = f'{k}{t}', f'{c}{t}'
    return R.choice([
        f'{K} * {y} {sign} {C}', f'{y} * {K} {sign} {C}', f'({y} + 1{t}) * {K} {sign} {C}',
        f'({y} - 1{t}) * {K} + {C}', f'{y} + {y} + {C}', f'{K} * {y} + {y} {sign} {C}',
        f'{C} + {K} * {y}', f'{K} *% {y} {sign} {C}', f'{K} *^ {y} {sign} {C}', f'{K} * {y} +% {C}',
    ])


def mutate(R, t):
    return R.choice(['', '', '', f'y ← y + 1{t};', f'y ← y - 1{t};', f'y ← y * 2{t};', 'y ← v;', 'v ← y;', f'v ← v + 1{t};',
                     f'v ← v - 1{t};', f'y ← 0{t};', f'⎇ g {{ y ← y + 2{t}; }}', f'⎇ g {{ v ← 0{t}; }}', f'v ← 2{t} * v;',
                     f'y ← 2{t} * v + 1{t};', f'v ← 3{t} * y;', 'y ← a;', f'y ← y / 2{t};', f'v ← v +% 1{t};'])


def probe(R, t, n, signed):
    d = R.choice(['v - y', 'v - y', 'v - y', 'y - v'])
    off = R.randint(0, 3)
    idx = d if off == 0 else f'{d} - {off}{t}'
    ix = f'(({idx}) as usize)'
    return R.choice([
        f'acc ← acc +% arr[{ix}];',
        f'acc ← acc +% arr[{ix}];',
        f'd ≔ {d}; acc ← acc +% arr[(d as usize)];' if not signed else f'd ≔ {d}; ⎇ d >= 0{t} {{ acc ← acc +% arr[(d as usize)]; }}',
        f'⎇ v < {n}{t} {{ acc ← acc +% arr[(y as usize)]; }}',
        f'⎇ v <= {n}{t} {{ acc ← acc +% arr[((v - y) as usize)]; }}',
        f'⎇ y < {n}{t} {{ acc ← acc +% arr[(v as usize)]; }}',
    ])


def program(seed):
    R = random.Random(seed)
    t = R.choice(list(BITS))
    signed = t.startswith('i')
    lo, hi = BITS[t]
    n = R.choice([2, 4, 8, 16, 32])
    arr = '[' + ', '.join(f'{i + 1}u64' for i in range(n)) + ']'
    amax = R.choice([1, 2, 3, 5, 8, 15, 31])
    amin = -R.choice([1, 2, 5, 8]) if signed and R.random() < 0.6 else 0
    bmax = R.choice([1, 4, 9, 31])
    pre = f'⊳ a <= {lit(amax, t)} ⊳ b <= {lit(bmax, t)}'
    if signed:
        pre += f' ⊳ a >= {lit(amin, t)} ⊳ b >= {lit(0, t)}'
    body = [f'arr ≔ {arr};', 'μ acc ≔ 0u64;', f'μ y ≔ a;', 'μ v ≔ b;', 'μ g ≔ b > a;']
    shape = R.random()
    if shape < 0.6:
        body.append(f'v ← {scaled(R, t, "y")};')
        body.append(mutate(R, t))
        if R.random() < 0.3:
            body.append(mutate(R, t))
        if R.random() < 0.25:
            body.append(f'⎇ g {{ v ← {scaled(R, t, "y")}; }}')
        body.append(probe(R, t, n, signed))
    elif shape < 0.82:
        # y là vị trí trong vòng, v là "con" của y (dạng vun đống)
        m = R.choice([4, 8, 16, 32])
        body.append(f'μ s ≔ 0u32;')
        body.append(f'⟳ y < {lit(m, t)} ∧ s < 40u32 ↓ 40u32 - s {{ s ← s + 1u32; v ← {scaled(R, t, "y")}; {mutate(R, t)} '
                    f'{probe(R, t, n, signed)} y ← {R.choice(["v", "v", f"y + 1{t}", f"v + 1{t}", f"v - 1{t}"])}; }}')
        body.append(probe(R, t, n, signed))
    else:
        # quan hệ tích luỹ qua nhiều phép gán
        body.append(f'μ z ≔ b;')
        body.append(f'v ← {scaled(R, t, "y")};')
        body.append(f'z ← {scaled(R, t, "v")};')
        body.append(mutate(R, t))
        body.append(probe(R, t, n, signed).replace('v - y', R.choice(['z - y', 'z - v', 'v - y'])))
    f = f'ƒ f(a: {t}, b: {t}) → u64 ! ∅ {pre} {{\n  ' + '\n  '.join(x for x in body if x) + '\n  acc\n}\n'
    mains = []
    for _ in range(6):
        a = R.choice([amin, amax, R.randint(amin, amax), 0, 1])
        b = R.choice([0, bmax, R.randint(0, bmax)])
        a = max(amin, min(amax, a))
        mains.append((a, b))
    return t, f, mains


def one(seed):
    t, f, mains = program(seed)
    out = []
    path = f'{W}/p{seed}.gt'
    for i, (a, b) in enumerate(mains):
        src = f + f'ƒ main() → u64 ! ∅ {{ f({lit(a, t)}, {lit(b, t)}) }}\n'
        with open(path, 'w') as h:
            h.write(src)
        res = {}
        if i == 0:
            c = subprocess.run([GRITC, 'check', '--edition=2', path], capture_output=True, text=True, timeout=60)
            if c.returncode == 1:
                os.remove(path)
                return ('red', seed, '')
            if c.returncode != 0:
                return ('ICE', seed, c.stderr[-300:])
        for checks in ('all', 'proven'):
            try:
                r = subprocess.run([GRITC, 'run', '--edition=2', f'--checks={checks}',
                                    f'--backend={"interpreter" if checks == "all" else PROVEN}', path],
                                   capture_output=True, text=True, timeout=60)
                res[checks] = (r.returncode, r.stdout)
            except subprocess.TimeoutExpired:
                res[checks] = ('timeout', '')
        a_, p_ = res['all'], res['proven']
        if a_[0] != p_[0] or (PROVEN == 'interpreter' and a_[0] == 0 and a_[1] != p_[1]):
            return ('DIFF', seed, f'main {i} all {a_} proven {p_}')
        out.append('ok' if a_[0] == 0 else f'ab{a_[0]}')
    os.remove(path)
    return ('ok' if all(x == 'ok' for x in out) else 'ok-abort', seed, ','.join(out))


with ThreadPoolExecutor(3) as ex:
    tally = {}
    for tag, seed, info in ex.map(one, range(FIRST, FIRST + COUNT)):
        tally[tag] = tally.get(tag, 0) + 1
        if tag in ('DIFF', 'ICE') and tally[tag] <= 5:
            print(tag, seed, info, flush=True)
print('SCALED_REL', FIRST, FIRST + COUNT, tally, W)
sys.exit(1 if tally.get('DIFF') or tally.get('ICE') else 0)
