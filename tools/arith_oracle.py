#!/usr/bin/env python3
"""Săn lỗi số học: cùng một chương trình ngẫu nhiên viết bằng Grit và Rust; rustc cho đáp án, Grit phải ra đúng đáp án đó ở mọi cách chạy.

Dùng:  python3 tools/arith_oracle.py [--from N] [--count N] [--gritc ĐƯỜNG_DẪN] [--llvm-every N] [--keep THƯ_MỤC]

Phủ: hằng `□` (kể cả hằng tính từ hằng), `+ - *` (abort khi tràn), `+% +^ +?` và bản trừ/nhân, `/ %`, `as` (abort khi không vừa), mọi kiểu
nguyên tới i128/u128 với giá trị sát cận, check được chặn bằng `⎇` (để `--checks=proven` có cái mà xoá).
Đáp án nhúng vào `main`: đúng thì thoát 0, sai thì `core::exit(9u32)`; rustc panic ⇒ Grit phải abort (mã 70).
Phát hiện (thoát 1): một cách chạy (thông dịch/LLVM × all/proven) cho mã khác đáp án, hoặc check đỏ vì lỗi nội bộ. Cần `rustc`; LLVM cần
`GRIT_LLVM_LIB_DIR`, `GRIT_RT_LIB`.
"""
import argparse, collections, os, random, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BITS = {'u8': 8, 'i8': 8, 'u16': 16, 'i16': 16, 'u32': 32, 'i32': 32, 'u64': 64, 'i64': 64, 'u128': 128, 'i128': 128}
MAINS = 4


def lo(t):
    return 0 if t[0] == 'u' else -(1 << (BITS[t] - 1))


def hi(t):
    return (1 << BITS[t]) - 1 if t[0] == 'u' else (1 << (BITS[t] - 1)) - 1


def value(R, t):
    a, b = lo(t), hi(t)
    v = R.choice([0, 1, 2, 3, 5, 10, 100, a, a + 1, a + 2, b, b - 1, b - 2, b - 10, b // 2, b // 2 + 1, a // 2, -1, -2, R.randint(a, b)])
    return min(max(v, a), b)


class Prog:
    """Mỗi nút sinh cặp (Grit, Rust)."""

    def __init__(self, seed):
        self.R = R = random.Random(seed)
        self.t = R.choice(list(BITS))
        self.u = R.choice(list(BITS))  # kiểu thứ hai, qua `as`
        t = self.t
        k0, k1 = value(R, t), value(R, t)
        self.consts = [('K0', t, str(k0) + t, str(k0) + t), ('K1', t, str(k1) + t, str(k1) + t)]
        for name in ('K2', 'K3'):
            op = R.choice(['+^', '-^', '*^', '+%', '-%', '*%', '/'])
            a, b = R.choice(['K0', 'K1']), R.choice(['K0', 'K1', f'1{t}', f'2{t}'])
            if op == '/' and (b.startswith('K') or t[0] == 'i'):
                b = f'3{t}'
            g, r = self.binary(op, a, b)
            self.consts.append((name, t, g, r))
        self.n = 0
        self.edges = []  # giá trị ngay tại và cạnh cận của các điều kiện chặn: đầu vào của `main` lấy từ đây để check xoá thừa lộ ra

    def binary(self, op, a, b):
        g = f'{a} {op} {b}'
        base = {'+': 'add', '-': 'sub', '*': 'mul', '/': 'div', '%': 'rem'}[op[0]]
        if len(op) == 1:
            return g, f'{a}.checked_{base}({b}).unwrap()'
        kind = {'%': 'wrapping', '^': 'saturating', '?': 'checked'}[op[1]]
        return g, f'{a}.{kind}_{base}({b})'

    def atom(self):
        R = self.R
        c = R.choice(['x', 'y', 'z', 'a', 'b', 'K0', 'K1', 'K2', 'K3', None, None])
        return c if c else f'{value(R, self.t)}{self.t}'

    def var(self):
        return self.R.choice(['x', 'y', 'z'])

    def assign(self):
        R = self.R
        v, a, b = self.var(), self.atom(), self.atom()
        if a[0].isdigit() or a[0] == '-':
            a = self.var()  # rustc: phương thức trên literal cần ngoặc; dùng biến cho gọn
        op = R.choice(['+', '-', '*', '/', '%', '+%', '-%', '*%', '+^', '-^', '*^', '+?', '-?', '*?'])
        g, r = self.binary(op, a, b)
        if op.endswith('?'):
            alt = self.atom()
            self.n += 1
            q = f'q{self.n}'
            return (f'⌥ {g} {{ Some({q}) ↦ {{ {v} ← {q}; }}, None ↦ {{ {v} ← {alt}; }}, }}',
                    f'match {r} {{ Some({q}) => {{ {v} = {q}; }} None => {{ {v} = {alt}; }} }}')
        return f'{v} ← {g};', f'{v} = {r};'

    def guarded(self):
        """phép CÓ KIỂM đặt sau một điều kiện chặn (đúng, lệch một đơn vị, hoặc sai): chỗ bộ chứng minh xoá check."""
        R = self.R
        t = self.t
        v, w = self.var(), self.var()
        d = R.choice([0, 1, 2, 5, 10, 100 if BITS[t] > 8 else 3])
        d = min(d, hi(t))
        e = max(0, min(hi(t), d + R.choice([-1, 0, 0, 0, 1])))
        op = R.choice(['+', '-', '*', '/'])
        if op == '+':
            limit = hi(t) - e
            self.edges += [limit, limit + 1, limit - 1]
            cond = (f'{w} {R.choice(["<", "<="])} {limit}{t}',) * 2
            body = self.binary('+', w, f'{d}{t}')
        elif op == '-':
            limit = lo(t) + e
            self.edges += [limit, limit - 1, limit + 1]
            cond = (f'{w} {R.choice([">", ">="])} {limit}{t}',) * 2
            body = self.binary('-', w, f'{d}{t}')
        elif op == '*':
            k = R.choice([2, 3, 4])
            limit = hi(t) // k + R.choice([0, 0, 1])
            self.edges += [limit, limit + 1, hi(t) // k]
            neg = f' ∧ {w} >= {-(-lo(t) // k) - R.choice([0, 0, 1]) if t[0] == "i" else 0}{t}' if t[0] == 'i' else ''
            cond = (f'{w} <= {limit}{t}{neg}', f'{w} <= {limit}{t}{neg.replace("∧", "&&")}')
            body = self.binary('*', w, f'{k}{t}')
        else:
            y = self.var()
            cond = (f'{y} {R.choice(["≠", ">", ">="])} 0{t}',)
            cond = (cond[0], cond[0].replace('≠', '!='))
            body = self.binary(R.choice(['/', '%']), w, y)
        return f'⎇ {cond[0]} {{ {v} ← {body[0]}; }}', f'if {cond[1]} {{ {v} = {body[1]}; }}'

    def cast(self):
        R = self.R
        v, w, u, t = self.var(), self.var(), self.u, self.t
        self.n += 1
        c = f'c{self.n}'
        guard = R.random() < 0.5
        g = f'{c} ≔ {w} as {u}; {v} ← {c} as {t};'
        r = f'let {c}: {u} = <{u}>::try_from({w}).unwrap(); {v} = <{t}>::try_from({c}).unwrap();'
        if guard:
            a, b = max(lo(t), lo(u)), min(hi(t), hi(u))
            b2 = min(hi(t), max(lo(t), b + R.choice([0, 0, 1])))
            a2 = min(hi(t), max(lo(t), a - R.choice([0, 0, 1])))
            cg = f'{w} >= {a2}{t} ∧ {w} <= {b2}{t}'
            return f'⎇ {cg} {{ {g} }}', f'if {cg.replace("∧", "&&")} {{ {r} }}'
        return g, r

    def cond(self):
        R = self.R
        g = f'{self.var()} {R.choice(["<", "<=", ">", ">=", "==", "≠"])} {self.atom()}'
        return g, g.replace('≠', '!=')

    def stmt(self, d):
        R = self.R
        r = R.random()
        if r < 0.40:
            return self.assign()
        if r < 0.62:
            return self.guarded()
        if r < 0.72:
            return self.cast()
        if r < 0.86 and d < 2:
            c, p, q = self.cond(), self.block(d + 1), self.block(d + 1)
            return f'⎇ {c[0]} {{ {p[0]} }} ⇝ {{ {q[0]} }}', f'if {c[1]} {{ {p[1]} }} else {{ {q[1]} }}'
        if d < 2:
            self.n += 1
            i = f'i{self.n}'
            n = R.randint(0, 5)
            body = self.block(d + 1)
            return f'⟳ {i} in 0u32..{n}u32 {{ {body[0]} }}', f'for _{i} in 0u32..{n}u32 {{ {body[1]} }}'
        return self.assign()

    def block(self, d):
        parts = [self.stmt(d) for _ in range(self.R.randint(1, 3 if d else 6))]
        return ' '.join(p[0] for p in parts), ' '.join(p[1] for p in parts)

    def build(self):
        t = self.t
        body = self.block(0)
        tail = self.R.choice(['x', 'y', 'z', 'x +% y -% z', 'x +^ z'])
        rtail = {'x +% y -% z': 'x.wrapping_add(y).wrapping_sub(z)', 'x +^ z': 'x.saturating_add(z)'}.get(tail, tail)
        gconst = ''.join(f'□ {n}: {ty} ≔ {g};\n' for n, ty, g, _ in self.consts)
        rconst = ''.join(f'    const {n}: {ty} = {r};\n' for n, ty, _, r in self.consts)
        grit = (gconst + f'ƒ f(a: {t}, b: {t}) → {t} ! ∅ {{\nμx ≔ a; μy ≔ b; μz ≔ K2;\n{body[0]}\n{tail}\n}}\n')
        rust = (f'{rconst}    fn f(a: {t}, b: {t}) -> {t} {{\n    let mut x = a; let mut y = b; let mut z = K2;\n{body[1]}\n{rtail}\n}}\n')
        def arg():
            if self.edges and self.R.random() < 0.6:
                return min(max(self.R.choice(self.edges), lo(t)), hi(t))
            return value(self.R, t)

        args = [(arg(), arg()) for _ in range(MAINS)]
        return t, grit, rust, args


def rust_source(progs):
    """Một tệp Rust cho cả lô: in `hạt đầu_vào giá_trị|abort`."""
    out = ['#![allow(warnings)]\n']
    calls = []
    for seed, (t, _, rust, args) in progs.items():
        out.append(f'mod s{seed} {{\n{rust}\n    pub fn run() {{\n')
        for i, (a, b) in enumerate(args):
            out.append(f'        match std::panic::catch_unwind(|| f({a}{t}, {b}{t})) {{ Ok(v) => println!("{seed} {i} {{v}}"), Err(_) => println!("{seed} {i} abort") }}\n')
        out.append('    }\n}\n')
        calls.append(f'    s{seed}::run();\n')
    out.append('fn main() {\n    std::panic::set_hook(Box::new(|_| {}));\n' + ''.join(calls) + '}\n')
    return ''.join(out)


def expected(progs, work):
    src = os.path.join(work, 'o.rs')
    with open(src, 'w') as f:
        f.write(rust_source(progs))
    c = subprocess.run(['rustc', '--edition', '2021', '-A', 'warnings', '-C', 'overflow-checks=on', '-o', os.path.join(work, 'o'), src],
                       capture_output=True, text=True)
    if c.returncode != 0:
        raise SystemExit('rustc không biên dịch được đáp án (lỗi của bộ sinh):\n' + c.stderr[:3000])
    out = subprocess.run([os.path.join(work, 'o')], capture_output=True, text=True, check=True).stdout
    return {(int(s), int(i)): v for s, i, v in (line.split() for line in out.splitlines())}


def one(opts, seed, prog, want, work):
    t, grit, _, args = prog
    d = os.path.join(work, str(seed))
    os.makedirs(d, exist_ok=True)

    def call(cmd):
        try:
            return subprocess.run([opts.gritc, *cmd, '--edition=2', '.'], capture_output=True, text=True, timeout=60, cwd=d)
        except subprocess.TimeoutExpired:
            return None

    tags = []
    llvm = opts.llvm_every > 0 and seed % opts.llvm_every == 0
    for i, (a, b) in enumerate(args):
        w = want[(seed, i)]
        if w == 'abort':
            tail, code = f'r ≔ f({a}{t}, {b}{t}); ⎇ r == 0{t} {{ 1u64 }} ⇝ {{ 2u64 }}', 70
        else:
            tail, code = f'⎇ f({a}{t}, {b}{t}) == {w}{t} {{ 0u64 }} ⇝ {{ core::exit(9u32) }}', 0
        with open(os.path.join(d, 'main.gt'), 'w') as f:
            f.write(grit + f'ƒ main() → u64 ! {{div}} {{ {tail} }}\n')
        if i == 0:
            c = call(['check'])
            if c is None or c.returncode != 0:
                code_ = 'timeout' if c is None else c.returncode
                if code_ == 1:
                    return 'red', seed, c.stdout[:300]
                return ('ICE' if code_ != 'timeout' else 'timeout'), seed, f'check {code_}'
        ways = [('interpreter', 'all'), ('interpreter', 'proven')] + ([('llvm', 'all'), ('llvm', 'proven')] if llvm and i < 2 else [])
        for backend, checks in ways:
            r = call(['run', f'--backend={backend}', f'--checks={checks}'])
            got = 'timeout' if r is None else r.returncode
            if got != code:
                if opts.keep:
                    shutil.copytree(d, os.path.join(opts.keep, f'arith-{seed}'), dirs_exist_ok=True)
                return 'DIFF', seed, f'main {i} {backend} {checks}: thoát {got}, đáp án {w} (mã {code})'
        tags.append('ok-abort' if code == 70 else 'ok')
    shutil.rmtree(d)
    return ('ok-abort' if 'ok-abort' in tags else 'ok'), seed, ''


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--from', dest='start', type=int, default=0)
    ap.add_argument('--count', type=int, default=200)
    ap.add_argument('--gritc', default=os.path.join(ROOT, 'target', 'release', 'gritc'))
    ap.add_argument('--llvm-every', type=int, default=5)
    ap.add_argument('--keep')
    ap.add_argument('--jobs', type=int, default=os.cpu_count() or 1)
    opts = ap.parse_args(argv)
    opts.gritc = os.path.abspath(opts.gritc)
    if not os.path.isfile(opts.gritc):
        print(f'không thấy gritc: {opts.gritc}', file=sys.stderr)
        return 2
    counts = collections.Counter()
    seeds = range(opts.start, opts.start + opts.count)
    with tempfile.TemporaryDirectory(prefix='arith-') as work:
        for k in range(0, len(seeds), 200):
            progs = {s: Prog(s).build() for s in seeds[k:k + 200]}
            want = expected(progs, work)
            with ThreadPoolExecutor(opts.jobs) as pool:
                for tag, seed, info in pool.map(lambda s: one(opts, s, progs[s], want, work), progs):
                    counts[tag] += 1
                    if tag in ('DIFF', 'ICE'):
                        print(f'{tag} seed={seed} {info}', flush=True)
                    if tag == 'red' and os.environ.get('ARITH_SHOW_RED'):
                        print(seed, info)
    print(f'ARITH_ORACLE {opts.start}..{opts.start + opts.count}: {dict(sorted(counts.items()))}')
    if counts['DIFF'] or counts['ICE']:
        return 1
    if (counts['ok'] + counts['ok-abort']) * 2 < opts.count:
        print('quá nửa chương trình không được nhận: bộ sinh hoặc gritc hỏng', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
