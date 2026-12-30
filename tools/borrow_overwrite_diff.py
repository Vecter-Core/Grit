#!/usr/bin/env python3
"""So bộ kiểm mượn với rustc trên đích "ghi đè MỘT trường hoặc CẢ biến trong khi đang có khoản mượn".

    GRIT_STD=… GRIT_RT_LIB=… GRIT_LLVM_LIB_DIR=… python3 tools/borrow_overwrite_diff.py <gritc> <số> <seed đầu>

`borrow_rustc_diff.py` sinh struct, phạm vi và lifetime nhưng gần như không sinh phép ghi đè lên chỗ đang bị mượn: hai lỗi cài loại này
lọt qua 600 chương trình của nó. Thoát 1 khi gritc nhận một chương trình rustc bác, khi chương trình cả hai nhận cho giá trị khác nhau,
hoặc khi quá ít chương trình được cả hai nhận. Tỉ lệ bắt lỗi thấp: chạy từ 1000 chương trình trở lên.
"""
import collections, os, random, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor


class G:
    def __init__(s, seed): s.r = random.Random(seed)
    def c(s, *a): return s.r.choice(a)
    def k(s): return s.r.randrange(1, 9)
    def stmt(s, d):
        r = s.r; x = r.random()
        if d > 0 and x < 0.07:
            a = s.stmt(d-1); b = s.stmt(d-1)
            return ('⎇ acc %% 2u32 == 0u32 { %s } ⇝ { %s };' % (a[0], b[0]), 'if acc %% 2 == 0 { %s } else { %s }' % (a[1], b[1]))
        if d > 0 and x < 0.12:
            a = s.stmt(d-1); s.n += 1; i = 'i%d' % s.n
            return ('μ%s ≔ 0u32; ⟳ %s < 2u32 { %s %s ← %s + 1u32; };' % (i, i, a[0], i, i),
                    'let mut %s = 0u32; while %s < 2 { %s %s += 1; }' % (i, i, a[1], i))
        k = r.randrange(13); n = s.k()
        ri = s.c('r1', 'r2')
        shared = s.c('p.a', 'p.b', 'p.a', 'p.b', 'q.a', '*t.0', '*t.1', 'x0', 'x1', '*u.0', '*u.1')
        uniq = s.c('p.a', 'p.b', '*t.0', '*t.1', 'x0')
        if s.focus == 'p':
            k = r.choice((0, 4, 4, 9, 2)); shared = s.c('p.a', 'p.b'); uniq = s.c('p.a', 'p.b'); ri = 'r1'
        if s.focus == 't':
            k = r.choice((0, 5, 7, 7, 9, 2)); shared = s.c('*t.0', '*t.1'); uniq = s.c('*t.0', '*t.1'); ri = 'r1'
        if k in (0, 1): return ('%s ← &%s;' % (ri, shared), '%s = &%s;' % (ri, shared))
        if k == 2: return ('m ← &!%s;' % uniq, 'm = &mut %s;' % uniq)
        if k == 3: return ('p ← P { a: %du32, b: %du32 };' % (n, n+1), 'p = P { a: %d, b: %d };' % (n, n+1))
        if k == 4:
            f = s.c('a', 'b'); return ('p.%s ← %du32;' % (f, n), 'p.%s = %d;' % (f, n))
        if k == 5:
            i = s.c(0, 1); v = s.c('x0', 'x1', 'y2'); return ('t.%d ← &!%s;' % (i, v), 't.%d = &mut %s;' % (i, v))
        if k == 6:
            a = s.c('x0', 'y2'); return ('t ← (&!%s, &!x1);' % a, 't = (&mut %s, &mut x1);' % a)
        if k == 7:
            i = s.c(0, 1); return ('*t.%d ← %du32;' % (i, n), '*t.%d = %d;' % (i, n))
        if k == 8:
            v = s.c('x0', 'x1', 'y2'); return ('%s ← %du32;' % (v, n), '%s = %d;' % (v, n))
        if k == 9:
            v = s.c('*r1', '*r2', '*m'); return ('acc ← acc +%% %s;' % v, 'acc = acc.wrapping_add(%s);' % v)
        if k == 10: return ('*m ← %du32;' % n, '*m = %d;' % n)
        if k == 11:
            i = s.c(0, 1); v = s.c('x0', 'x1', 'z'); return ('u.%d ← &%s;' % (i, v), 'u.%d = &%s;' % (i, v))
        return ('u ← (&x0, &x1);', 'u = (&x0, &x1);')
    def program(s):
        s.n = 0
        s.focus = s.c(None, None, 'p', 't')
        body = [s.stmt(2) for _ in range(s.r.randrange(2, 8))]
        for _ in range(s.r.randrange(1, 4)):
            v = s.c('*r1', '*r2', '*m', '*t.0', '*t.1', 'p.a', 'p.b', '*u.0', '*u.1', 'x0', 'x1', 'y2')
            body.append(('acc ← acc +%% %s;' % v, 'acc = acc.wrapping_add(%s);' % v))
        g = ['▢ P { a: u32, b: u32 }', 'ƒ main() → u32 ! {div} {', 'μx0 ≔ 1u32; μx1 ≔ 2u32; μy2 ≔ 3u32; z ≔ 4u32; μym ≔ 5u32;',
             'μp ≔ P { a: 6u32, b: 7u32 }; μq ≔ P { a: 8u32, b: 9u32 };', 'μt ≔ (&!x0, &!x1);', 'μu ≔ (&z, &z);',
             'μr1 ≔ &z; μr2 ≔ &z;', 'μm ≔ &!ym;', 'μacc ≔ 1u32;'] + [a for a, _ in body] + ['acc', '}']
        rs = ['struct P { a: u32, b: u32 }', 'fn run() -> u32 {', 'let mut x0 = 1u32; let mut x1 = 2u32; let mut y2 = 3u32; let z = 4u32; let mut ym = 5u32;',
              'let mut p = P { a: 6, b: 7 }; let mut q = P { a: 8, b: 9 };', 'let mut t = (&mut x0, &mut x1);', 'let mut u = (&z, &z);',
              'let mut r1: &u32 = &z; let mut r2: &u32 = &z;', 'let mut m: &mut u32 = &mut ym;', 'let mut acc = 1u32;'] + [b for _, b in body] + ['acc', '}', 'fn main() { println!("{}", run()); }']
        return '\n'.join(g) + '\n', '\n'.join(rs) + '\n'

def split(rs):
    # t, u giữ tham chiếu và không có Drop: rustc tính sống theo CẢ biến, Grit theo từng trường ⇒ tách thành hai biến
    rs = rs.replace('let mut t = (&mut x0, &mut x1);', 'let mut t0 = &mut x0; let mut t1 = &mut x1;').replace('let mut u = (&z, &z);', 'let mut u0 = &z; let mut u1 = &z;')
    rs = rs.replace('t = (&mut x0, &mut x1);', '{ let n0 = &mut x0; let n1 = &mut x1; t0 = n0; t1 = n1; }').replace('t = (&mut y2, &mut x1);', '{ let n0 = &mut y2; let n1 = &mut x1; t0 = n0; t1 = n1; }')
    rs = rs.replace('u = (&x0, &x1);', '{ let n0 = &x0; let n1 = &x1; u0 = n0; u1 = n1; }')
    return re.sub(r'\b([tu])\.([01])\b', r'\1\2', rs)

def run1(args):
    gritc, seed = args
    g, rs = G(seed).program()
    with tempfile.TemporaryDirectory() as d:
        # tên tệp là tên mô-đun: không được trùng một biến của chương trình (`p` thì E0205)
        gp, rp, exe = (os.path.join(d, n) for n in ("sinh_ra.gt", "p.rs", "p"))
        open(gp, "w", encoding="utf-8").write(g)
        open(rp, "w", encoding="utf-8").write(split(rs))
        c = subprocess.run([gritc, "check", gp], capture_output=True, text=True, timeout=60)
        gok = "phán quyết green" in c.stdout + c.stderr
        rok = subprocess.run(["rustc", "--edition=2021", "-Awarnings", "-o", exe, rp], capture_output=True, timeout=120).returncode == 0
        wrong = None
        if c.returncode not in (0, 1):
            wrong = "ICE"
        elif gok and not rok:
            wrong = "NHẬN SAI"
        elif gok:
            a = subprocess.run([gritc, "run", "--backend=llvm", gp], capture_output=True, text=True, timeout=120)
            b = subprocess.run([exe], capture_output=True, text=True, timeout=60).stdout.strip()
            m = re.search(r"main trả về (\d+)", a.stdout + a.stderr)
            if a.returncode != 0 or not m or m.group(1) != b:
                wrong = "CHẠY LỆCH"
    return seed, gok, rok, wrong, g


def main():
    gritc, n, start = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    tally, bad = collections.Counter(), []
    with ThreadPoolExecutor(os.cpu_count() or 2) as ex:
        for seed, gok, rok, wrong, g in ex.map(run1, [(gritc, s) for s in range(start, start + n)]):
            tally[(gok, rok)] += 1
            if wrong:
                bad.append((wrong, seed, g))
    print("(gritc nhận, rustc nhận):", dict(tally))
    for wrong, seed, g in bad[:5]:
        print("=== %s seed %d\n%s" % (wrong, seed, g))
    print("SỐ NGHI SÓT:", len(bad))
    if tally[(True, True)] * 3 < n:
        print("quá ít chương trình được cả hai nhận: không tính là đạt")
        sys.exit(1)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
