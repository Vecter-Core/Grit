#!/usr/bin/env python3
"""Săn nhận sai ở hệ hiệu ứng: bộ sinh biết hiệu ứng thật của từng hàm, gọi nhau qua mọi đường gián tiếp.

Dùng:  python3 tools/effect_oracle.py [--from N] [--count N] [--gritc ĐƯỜNG_DẪN] [--keep THƯ_MỤC]

Mỗi hạt: một chương trình khai ĐÚNG mọi hiệu ứng (phải được nhận, không thì FALSE_REJECT) và các biến thể giấu hiệu ứng (phải bị bác,
không thì WRONG_ACCEPT): bỏ một hiệu ứng ở một chữ ký hàm, ở một chữ ký trait, ở một kiểu hàm, hoặc gọi hàm có hiệu ứng từ `⊳`/`⊲`.
Thoát 1 khi có phát hiện, 2 khi quá ít ca so được.
"""
import argparse, collections, json, os, random, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ALL = ['div', 'io', 'mem']
PRIM = {'io': 'o.write_str("x");', 'mem': 'μa{k} ≔ Arena::new(); μq{k} ≔ Vec::new(&a{k}); q{k}.push(n);',
        'div': '⎇ n > 1000000u64 {{ core::abort("x"); }}'}
CAP = '&Cap<Out>'


def eff(s):
    return '∅' if not s else '{' + ', '.join(sorted(s)) + '}'


class Prog:
    """`slots` là mọi chỗ ghi hiệu ứng: (khoá, tập). Văn bản giữ `@khoá@`; biến thể thay một chỗ."""

    def __init__(self, seed):
        self.R = R = random.Random(seed)
        self.slots = {}
        self.needed = {}  # phần mà thân thật sự dùng: chỉ bỏ hiệu ứng trong phần này thì mới chắc phải bị bác
        self.kind = {}
        self.items = {'main': [], 'h': []}
        self.fns = []  # (tên gọi được từ main.gt, tập hiệu ứng)
        self.lv = {}  # tên hàm → kiểu đánh dấu riêng: kiểu hàm khác nhau cho mỗi hàm, để gọi qua giá trị không bị coi là đệ quy (E0703)
        self.n = 0
        self.mechs = collections.Counter()
        self.two = R.random() < 0.35
        for i in range(R.randint(2, 6)):
            self.function(i)
        self.contract_victim = R.choice([f for f in self.fns if f[1]] or [None])

    def slot(self, s, kind, needed=None):
        self.n += 1
        key = f'@{self.n}@'
        self.slots[key] = set(s)
        self.needed[key] = set(s if needed is None else needed)
        self.kind[key] = kind
        return key

    def fresh(self, p):
        self.n += 1
        return f'{p}{self.n}'

    def function(self, i):
        R = self.R
        own = set(e for e in ALL if R.random() < 0.18)
        mod = 'h' if self.two and i < 2 else 'main'
        body = [PRIM[e].format(k=self.fresh('')) for e in sorted(own)]
        total = set(own)
        # hàm trong h.gt chỉ gọi hàm trong h.gt
        targets = [f for f in self.fns if mod == 'main' or f[0].startswith('h::')]
        for _ in range(R.randint(0, 3) if targets else 0):
            name, s = R.choice(targets)
            lv = self.lv[name]
            if mod == 'h':
                name, lv = name[3:], lv[3:]
            code, extra = self.call(mod, name, lv, s)
            body.append(code)
            total |= extra
        needed = set(total)
        total |= set(e for e in ALL if R.random() < 0.04)  # khai thừa là hợp lệ (bỏ phần thừa thì vẫn phải được nhận)
        name = f'f{i}'
        pub = '◈ ' if mod == 'h' else ''
        lv = f'Lv{i}'
        self.items[mod].append(f'{pub}▢ {lv} {{ }}')
        self.items[mod].append(f'{pub}ƒ {name}(o: {CAP}, n: u64, _l: {lv}) → u64 ! {self.slot(total, "fn", needed)} {{ μv ≔ n; ' + ' '.join(body) + ' v }')
        full = f'h::{name}' if mod == 'h' else name
        self.lv[full] = f'h::{lv}' if mod == 'h' else lv
        self.fns.append((full, total))

    def call(self, mod, f, lv, s):
        """mã gọi `f` (hiệu ứng khai `s`) qua một đường gián tiếp; trả (mã, hiệu ứng mà người gọi phải khai)"""
        R = self.R
        m = R.choice(['direct', 'local', 'param', 'field', 'array', 'tuple', 'select', 'generic', 'option', 'enum', 'trait', 'default', 'bound',
                      'generic_impl', 'ret', 'nested', 'drop_in_scope'])
        self.mechs[m] += 1
        out = self.items[mod]
        pub = '◈ ' if mod == 'h' else ''
        g, need = self.fresh('g'), set(s)
        a = f'{lv} {{ }}'
        ty_ref = lambda life='': fnty_ref(self, s, lv, life)
        if m == 'direct':
            return f'v ← v +% {f}(o, n, {a});', need
        if m == 'local':
            return f'{g} ≔ {f}; v ← v +% {g}(o, n, {a});', need
        if m == 'ret':
            h = self.fresh('give')
            out.append(f'ƒ {h}(o: {CAP}) → {ty_ref()} ! ∅ {{ {f} }}')
            return f'{g} ≔ {h}(o); v ← v +% {g}(o, n, {a});', need
        if m == 'param':
            h = self.fresh('ap')
            out.append(f'ƒ {h}(k: {ty_ref()}, o: {CAP}, n: u64) → u64 ! {self.slot(s, "fn")} {{ k(o, n, {a}) }}')
            return f'v ← v +% {h}({f}, o, n);', need
        if m == 'field':
            h = self.fresh('S')
            out.append(f"▢ {h}<'a> {{ k: {ty_ref(chr(39) + 'a ')} }}")
            return f'{g}s ≔ {h} {{ k: {f} }}; {g} ≔ {g}s.k; v ← v +% {g}(o, n, {a});', need
        if m == 'array':
            return f'{g}a ≔ [{f}, {f}]; {g} ≔ {g}a[(n % 2u64) as usize]; v ← v +% {g}(o, n, {a});', need
        if m == 'tuple':
            return f'{g}t ≔ ({f}, 1u64); {g} ≔ {g}t.0; v ← v +% {g}(o, n, {a});', need
        if m == 'select':
            return f'{g} ≔ ⎇ n > 1u64 {{ {f} }} ⇝ {{ {f} }}; v ← v +% {g}(o, n, {a});', need
        if m == 'generic':
            h = self.fresh('id')
            out.append(f'ƒ {h}<T>(x: T) → T ! ∅ {{ x }}')
            return f'{g} ≔ {h}({f}); v ← v +% {g}(o, n, {a});', need
        if m == 'option':
            return f'⌥ Some({f}) {{ Some({g}) ↦ {{ v ← v +% {g}(o, n, {a}); }}, None ↦ {{ }} }}', need
        if m == 'enum':
            h = self.fresh('E')
            out.append(f"⊔ {h}<'a> {{ A{h}({ty_ref(chr(39) + 'a ')}), B{h} }}")
            return f'⌥ {h}::A{h}({f}) {{ {h}::A{h}({g}) ↦ {{ v ← v +% {g}(o, n, {a}); }}, {h}::B{h} ↦ {{ }} }}', need
        if m == 'nested':
            code, need2 = self.call(mod, f, lv, s)
            h = self.fresh('mid')
            out.append(f'ƒ {h}(o: {CAP}, n: u64) → u64 ! {self.slot(need2, "fn")} {{ μv ≔ n; {code} v }}')
            return f'v ← v +% {h}(o, n);', need2
        tr, ty = self.fresh('T'), self.fresh('P')
        out.append(f'▢ {ty} {{ z: u64 }}')
        if m == 'trait':
            out.append(f'⊏ {tr} {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "trait")}; }}')
            out.append(f'⊐ {tr} for {ty} {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "impl")} {{ {f}(o, n, {a}) }} }}')
            return f'{g}p ≔ {ty} {{ z: n }}; v ← v +% {g}p.go(o, n);', need
        if m == 'default':
            out.append(f'⊏ {tr} {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "trait")} {{ {f}(o, n, {a}) }} }}')
            out.append(f'⊐ {tr} for {ty} {{ }}')
            return f'{g}p ≔ {ty} {{ z: n }}; v ← v +% {g}p.go(o, n);', need
        if m == 'drop_in_scope':
            # drop_in_scope: `Drop` phải `! ∅`; hàm có hiệu ứng gọi trong `drop` phải bị bác ở biến thể, ở đây drop thuần
            out.append(f'⊐ Drop for {ty} {{ ƒ drop(&!self) ! ∅ {{ }} }}')
            return f'{{ {g}p ≔ {ty} {{ z: n }}; }}; v ← v +% {f}(o, n, {a});', need
        h = self.fresh('via')
        out.append(f'⊏ {tr} {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "trait")}; }}')
        if m == 'bound':
            out.append(f'⊐ {tr} for {ty} {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "impl")} {{ {f}(o, n, {a}) }} }}')
            out.append(f'ƒ {h}<T: {tr}>(t: &T, o: {CAP}, n: u64) → u64 ! {self.slot(s, "fn")} {{ t.go(o, n) }}')
            return f'{g}p ≔ {ty} {{ z: n }}; v ← v +% {h}(&{g}p, o, n);', need
        if m == 'generic_impl':
            w = self.fresh('W')
            out.append(f'▢ {w}<T> {{ inner: T }}')
            out.append(f'⊐ {tr} for {ty} {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "impl")} {{ {f}(o, n, {a}) }} }}')
            out.append(f'⊐<T: {tr}> {tr} for {w}<T> {{ ƒ go(&self, o: {CAP}, n: u64) → u64 ! {self.slot(s, "impl")} {{ self.inner.go(o, n) }} }}')
            return f'{g}p ≔ {w} {{ inner: {ty} {{ z: n }} }}; v ← v +% {g}p.go(o, n);', need

    def side(self):
        """`spawn`, `Mutex::with`, `□`, `■`, và hợp đồng tạo luồng: (tên, đoạn thêm vào main.gt, được nhận?)"""
        R = self.R
        e = R.choice(['mem', 'div'])
        prim = PRIM[e].format(k=0)
        w = f'ƒ xw(n: u64) ! {{{e}}} {{ {prim} }}\n'
        how = R.choice(['spawn(xw, 1u64);', 'g ≔ xw; spawn(g, 1u64);', 'xt ≔ (xw, 1u64); g ≔ xt.0; spawn(g, xt.1);'])
        yield 'side-spawn-ok', w + f'ƒ xs() ! {{{e}}} {{ {how} }}\n', True
        yield 'side-spawn', w + f'ƒ xs() ! ∅ {{ {how} }}\n', False
        lk = '#level("1")\n▢ Lk { }\n■ XM: Mutex<u64, Lk> ≔ Mutex::new(0u64);\nƒ xm(v: &!u64, n: u64) → u64 ! {mem} { μa0 ≔ Arena::new(); μq0 ≔ Vec::new(&a0); q0.push(n); n }\n'
        yield 'side-with-ok', lk + 'ƒ xu() ! {mem, lock(Lk)} { XM.with(xm, 1u64); }\n', True
        yield 'side-with-mem', lk + 'ƒ xu() ! {lock(Lk)} { XM.with(xm, 1u64); }\n', False
        yield 'side-with-lock', lk + 'ƒ xu() ! {mem} { XM.with(xm, 1u64); }\n', False
        c = f'ƒ xc(n: u64) → u64 ! {{{e}}} {{ {prim} n }}\n'
        pure = 'ƒ xc(n: u64) → u64 ! ∅ { n }\n'
        for tag, decl in (('const', '□ XK: u64 ≔ xc(1u64);\n'), ('static', '■ XS: u64 ≔ xc(1u64);\n')):
            yield f'side-{tag}-ok', pure + decl, True
            yield f'side-{tag}', c + decl, False
        chain = R.choice(['spawn(xn, 1u64);', 'g ≔ xn; spawn(g, 1u64);'])
        sp = f'ƒ xn(n: u64) ! ∅ {{ }}\nƒ xb() → bool ! ∅ {{ {chain} true }}\n'
        via = R.choice(['xb()', 'xb2()'])
        sp += 'ƒ xb2() → bool ! ∅ { g ≔ xb; g() }\n'
        clause = R.choice(['⊳', '⊲'])
        yield 'side-contract-spawn-ok', sp + f'ƒ xq(n: u64) → u64 ! ∅ {{ z ≔ {via}; n }}\n', True
        yield 'side-contract-spawn', sp + f'ƒ xq(n: u64) → u64 ! ∅ {clause} {via} {{ n }}\n', False

    def render(self, override, extra=''):
        files = {}
        for mod, items in self.items.items():
            if not items and mod != 'main':
                continue
            text = '\n'.join(items) + '\n'
            if mod == 'main':
                last = self.fns[-1]
                text += extra + f'ƒ main() → u64 ! {{div, io, mem}} {{ o ≔ root_out(); {last[0]}(&o, 3u64, {self.lv[last[0]]} {{ }}) }}\n'
            for key, s in self.slots.items():
                text = text.replace(key, eff(override.get(key, s)))
            files[f'{mod}.gt'] = text
        return files

    def variants(self):
        """(tên, tệp, phải được nhận?)"""
        R = self.R
        yield 'honest', self.render({}), True
        keys = [k for k in self.slots if self.needed[k]]
        R.shuffle(keys)
        picked = collections.Counter()
        for k in keys:
            if picked[self.kind[k]] >= 2:
                continue
            s = self.slots[k]
            if self.kind[k] == 'trait' or self.kind[k] in ('fn', 'impl', 'type'):
                e = R.choice(sorted(self.needed[k]))
                picked[self.kind[k]] += 1
                yield f'drop-{self.kind[k]} {k} {e}', self.render({k: s - {e}}), False
        for name, extra, good in self.side():
            yield name, self.render({}, extra), good
        v = self.contract_victim
        if v:
            name = v[0]
            call = f'{name}(o, n, {self.lv[name]} {{ }}) < 5u64'
            for tag, clause in (('pre', f'⊳ {call}'), ('post', f'⊲ {call}')):
                yield f'contract-{tag} {name}', self.render({}, f'ƒ ct(o: {CAP}, n: u64) → u64 ! {eff(v[1])} {clause} {{ n }}\n'), False
            yield f'drop-impl {name}', self.render({}, f'▢ Dz<\'a> {{ o: &\'a Cap<Out> }}\n⊐<\'a> Drop for Dz<\'a> {{ ƒ drop(&!self) ! ∅ {{ z ≔ {name}(self.o, 1u64, {self.lv[name]} {{ }}); }} }}\n'), False


def fnty_ref(prog, s, lv, life=''):
    """kiểu hàm có chỗ ghi hiệu ứng thay được"""
    return f'ƒ(&{life}Cap<Out>, u64, {lv}) → u64 ! {prog.slot(s, "type")}'


def check(gritc, files, d):
    for name in ('main.gt', 'h.gt'):
        p = os.path.join(d, name)
        if name in files:
            with open(p, 'w', encoding='utf-8') as f:
                f.write(files[name])
        elif os.path.exists(p):
            os.remove(p)
    try:
        r = subprocess.run([gritc, 'check', '--json', '--edition=2', '.'], capture_output=True, text=True, timeout=60, cwd=d)
    except subprocess.TimeoutExpired:
        return 'timeout', []
    codes = []
    try:
        codes = sorted({x['code'] for x in json.loads(r.stdout)['diagnostics'] if x['code'].startswith('E')})
    except (ValueError, KeyError):
        pass
    return r.returncode, codes


def one(opts, seed):
    p = Prog(seed)
    d = tempfile.mkdtemp(prefix=f'eff-{seed}-')
    res = []
    for name, files, good in p.variants():
        code, codes = check(opts.gritc, files, d)
        if code not in (0, 1):
            tag = 'ICE'
        elif good:
            # M8 coi lời gọi qua giá trị hàm là có thể tới MỌI hàm bị lấy làm giá trị: E0703 đơn độc là từ chối bảo thủ đã biết, đếm riêng
            tag = 'accepted' if code == 0 else 'recursion_reject' if codes == ['E0703'] else 'FALSE_REJECT'
        elif code == 0:
            tag = 'WRONG_ACCEPT'
        else:
            tag = 'rejected'
        res.append((tag, name, codes))
        if tag not in ('accepted', 'rejected', 'recursion_reject') and opts.keep:
            out = os.path.join(opts.keep, f'eff-{seed}-{len(res)}')
            shutil.copytree(d, out, dirs_exist_ok=True)
        if name == 'honest' and code != 0:
            break  # biến thể của một chương trình đã bị bác thì không nói gì
    shutil.rmtree(d)
    return seed, res, p.mechs


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--from', dest='start', type=int, default=0)
    ap.add_argument('--count', type=int, default=200)
    ap.add_argument('--gritc', default=os.path.join(ROOT, 'target', 'release', 'gritc'))
    ap.add_argument('--keep')
    ap.add_argument('--jobs', type=int, default=os.cpu_count() or 1)
    opts = ap.parse_args(argv)
    opts.gritc = os.path.abspath(opts.gritc)
    if not os.path.isfile(opts.gritc):
        print(f'không thấy gritc: {opts.gritc}', file=sys.stderr)
        return 2
    counts, codes, mechs, shown = collections.Counter(), collections.Counter(), collections.Counter(), 0
    with ThreadPoolExecutor(opts.jobs) as pool:
        for seed, res, m in pool.map(lambda s: one(opts, s), range(opts.start, opts.start + opts.count)):
            mechs += m
            for tag, name, c in res:
                counts[tag] += 1
                if tag == 'rejected':
                    codes[(name.split()[0], tuple(c))] += 1
                elif tag not in ('accepted', 'recursion_reject'):
                    shown += 1
                    if shown <= 25:
                        print(f'{tag} seed={seed} {name} {c}', flush=True)
    print(f'EFFECT_ORACLE {opts.start}..{opts.start + opts.count}: {dict(sorted(counts.items()))}')
    print('mã khi bác:', sorted(codes.items()))
    print('đường gọi:', dict(sorted(mechs.items())))
    if counts['WRONG_ACCEPT'] or counts['FALSE_REJECT'] or counts['ICE']:
        return 1
    if counts['accepted'] * 2 < opts.count or counts['rejected'] < opts.count:
        print('quá ít ca so được', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
