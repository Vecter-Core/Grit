#!/usr/bin/env python3
"""So phán quyết và kết quả chạy của phần trait/generic với rustc trên chương trình ngẫu nhiên.

Mỗi ca là một chương trình nhỏ viết hai lần (Grit, Rust): trait có phương thức bắt buộc, mặc định, tĩnh và `Self` trong chữ ký;
struct thường và generic; impl cụ thể, impl phủ, phương thức riêng trùng tên; hàm generic có ràng buộc; `Copy` có điều kiện;
rồi làm hỏng 0..2 chỗ (bỏ ràng buộc, bỏ/nhân đôi/chồng impl, thiếu/thừa/sai chữ ký phương thức, trùng tên giữa hai trait,
dùng lại giá trị không `Copy`). rustc là chuẩn:
- `WRONG_ACCEPT`: Grit nhận mà rustc bác (soi ngay);
- `FALSE_REJECT`: Grit bác mà rustc nhận;
- `DIFF_RUN`: cả hai nhận mà giá trị khác nhau (lỗi nặng).

Dùng: python3 tools/trait_vs_rustc.py --gritc <đường dẫn> [--seed 1] [--cases 500] [--keep <thư mục>]
"""
import argparse
import collections
import json
import os
import random
import re
import subprocess
import sys
import tempfile


class Prog:
    def __init__(self, r):
        self.r = r
        self.g = []
        self.rs = []

    def both(self, g, rs=None):
        self.g.append(g)
        self.rs.append(g if rs is None else rs)


def make(seed, idx):
    r = random.Random(seed * 1000003 + idx)
    muts = set()
    kinds = [
        "drop_bound", "drop_impl", "dup_impl", "overlap", "missing", "extra", "wrong_ret", "wrong_recv",
        "ambiguous", "inherent", "reuse", "drop_impl_bound", "drop_copy_bound", "static_on_missing", "drop_self_impl",
    ]
    for _ in range(r.choice([0, 0, 1, 1, 1, 2])):
        muts.add(r.choice(kinds))
    g, rs = [], []

    def both(a, b=None):
        g.append(a)
        rs.append(a if b is None else b)

    ntr = r.randint(1, 2)
    nst = r.randint(2, 3)
    traits = []
    for t in range(ntr):
        sh = {
            "default": r.random() < 0.7,
            "static": r.random() < 0.4,
            "selfarg": r.random() < 0.4,
            "selfret": r.random() < 0.3,
        }
        traits.append(sh)
    ambiguous = "ambiguous" in muts and ntr == 2

    def mname(t):
        return "m0" if ambiguous else f"m{t}"

    for t, sh in enumerate(traits):
        gi = [f"ƒ {mname(t)}(&self) → u64 ! ∅;"]
        ri = [f"fn {mname(t)}(&self) -> u64;"]
        if sh["default"]:
            body = r.choice(["X", "X +% X", "X *% 3u64"])
            gi.append(f"ƒ d{t}(&self) → u64 ! ∅ {{ {body.replace('X', f'self.{mname(t)}()')} }}")
            rb = f"self.{mname(t)}()"
            rbody = {"X": rb, "X +% X": f"{rb}.wrapping_add({rb})", "X *% 3u64": f"{rb}.wrapping_mul(3u64)"}[body]
            ri.append(f"fn d{t}(&self) -> u64 {{ {rbody} }}")
        if sh["static"]:
            gi.append(f"ƒ mk{t}(x: u64) → Self ! ∅;")
            ri.append(f"fn mk{t}(x: u64) -> Self where Self: Sized;")
        if sh["selfarg"]:
            gi.append(f"ƒ eq{t}(&self, o: &Self) → u64 ! ∅ {{ self.{mname(t)}() +% o.{mname(t)}() }}")
            ri.append(f"fn eq{t}(&self, o: &Self) -> u64 {{ self.{mname(t)}().wrapping_add(o.{mname(t)}()) }}")
        if sh["selfret"]:
            gi.append(f"ƒ me{t}(&self) → &Self ! ∅ {{ self }}")
            ri.append(f"fn me{t}(&self) -> &Self {{ self }}")
        both(f"⊏ Tr{t} {{ {' '.join(gi)} }}", f"trait Tr{t} {{ {' '.join(ri)} }}")

    copies = []
    for s in range(nst):
        copy = r.random() < 0.4
        copies.append(copy)
        both(f"▢ S{s} {{ a: u64 }}", f"struct S{s} {{ a: u64 }}")
        if copy:
            both(f"⊐ Copy for S{s} {{ }}", f"impl Clone for S{s} {{ fn clone(&self) -> Self {{ *self }} }} impl Copy for S{s} {{ }}")
    both("▢ W<T> { v: T }", "struct W<T> { v: T }")
    wcopy = r.random() < 0.6
    if wcopy:
        bound = "" if "drop_copy_bound" in muts else ": Copy"
        both(
            f"⊐<T{bound}> Copy for W<T> {{ }}",
            f"impl<T{bound}> Clone for W<T> {{ fn clone(&self) -> Self {{ unimplemented!() }} }} impl<T{bound}> Copy for W<T> {{ }}",
        )

    # impl của từng trait cho từng struct + impl phủ cho W<T>
    impls = {}  # (trait, struct) -> True
    wimpl = []
    for t, sh in enumerate(traits):
        for s in range(nst):
            impls[(t, s)] = r.random() < 0.8 or s == 0
        wimpl.append(r.random() < 0.8)
    victims = [(t, s) for (t, s), v in impls.items() if v]
    dropped = r.choice(victims) if "drop_impl" in muts else None
    bad = r.choice(victims)

    def impl_body(t, sh, ty_text, value_expr_g, value_expr_r, make_g, make_r, tag):
        gm = [(mname(t), f"ƒ {mname(t)}(&self) → u64 ! ∅ {{ {value_expr_g} }}", f"fn {mname(t)}(&self) -> u64 {{ {value_expr_r} }}")]
        if sh["static"]:
            gm.append((f"mk{t}", f"ƒ mk{t}(x: u64) → Self ! ∅ {{ {make_g} }}", f"fn mk{t}(x: u64) -> Self {{ {make_r} }}"))
        if sh["default"] and r.random() < 0.3:
            k = r.randint(100, 900)
            gm.append((f"d{t}", f"ƒ d{t}(&self) → u64 ! ∅ {{ {k}u64 }}", f"fn d{t}(&self) -> u64 {{ {k}u64 }}"))
        if tag == bad:
            if "missing" in muts:
                gm.pop(0)
            if "extra" in muts:
                gm.append(("zz", "ƒ zz(&self) → u64 ! ∅ { 1u64 }", "fn zz(&self) -> u64 { 1u64 }"))
            if "wrong_ret" in muts and gm:
                n = gm[0][0]
                gm[0] = (n, f"ƒ {n}(&self) → u32 ! ∅ {{ 1u32 }}", f"fn {n}(&self) -> u32 {{ 1u32 }}")
            if "wrong_recv" in muts and gm:
                n = gm[0][0]
                gm[0] = (n, f"ƒ {n}(self) → u64 ! ∅ {{ 1u64 }}", f"fn {n}(self) -> u64 {{ 1u64 }}")
        return " ".join(x[1] for x in gm), " ".join(x[2] for x in gm)

    for (t, s), present in impls.items():
        if not present or (t, s) == dropped:
            continue
        sh = traits[t]
        base = t * 1000 + s * 100
        gb, rb = impl_body(
            t, sh, f"S{s}", f"self.a +% {base}u64", f"self.a.wrapping_add({base}u64)", f"S{s} {{ a: x }}", f"S{s} {{ a: x }}", (t, s)
        )
        both(f"⊐ Tr{t} for S{s} {{ {gb} }}", f"impl Tr{t} for S{s} {{ {rb} }}")
        if "dup_impl" in muts and (t, s) == bad:
            both(f"⊐ Tr{t} for S{s} {{ {gb} }}", f"impl Tr{t} for S{s} {{ {rb} }}")
    for t, sh in enumerate(traits):
        if not wimpl[t]:
            continue
        bound = "" if "drop_impl_bound" in muts else f": Tr{t}"
        static_g = f"W {{ v: T::mk{t}(x) }}" if sh["static"] else ""
        static_r = f"W {{ v: T::mk{t}(x) }}" if sh["static"] else ""
        gb, rb = impl_body(
            t, sh, "W<T>", f"self.v.{mname(t)}() +% 7u64", f"self.v.{mname(t)}().wrapping_add(7u64)", static_g, static_r, None
        )
        both(f"⊐<T{bound}> Tr{t} for W<T> {{ {gb} }}", f"impl<T{bound}> Tr{t} for W<T> {{ {rb} }}")
        if "overlap" in muts:
            gb2, rb2 = impl_body(t, sh, "W<S0>", "9u64", "9u64", "W { v: S0 { a: x } }", "W { v: S0 { a: x } }", None)
            both(f"⊐ Tr{t} for W<S0> {{ {gb2} }}", f"impl Tr{t} for W<S0> {{ {rb2} }}")
    inherent = None
    if "inherent" in muts or r.random() < 0.15:
        s = r.randrange(nst)
        t = r.randrange(ntr)
        name = r.choice([mname(t), f"d{t}"])
        inherent = (s, name)
        both(f"⊐ S{s} {{ ƒ {name}(&self) → u64 ! ∅ {{ 55555u64 }} }}", f"impl S{s} {{ fn {name}(&self) -> u64 {{ 55555u64 }} }}")

    # hàm generic
    gens = []
    for i in range(r.randint(1, 3)):
        t = r.randrange(ntr)
        sh = traits[t]
        bounds = [f"Tr{t}"]
        calls_g = [f"x.{mname(t)}()"]
        calls_r = [f"x.{mname(t)}()"]
        if sh["default"] and r.random() < 0.6:
            calls_g.append(f"x.d{t}()")
            calls_r.append(f"x.d{t}()")
        if sh["selfarg"] and r.random() < 0.5:
            calls_g.append(f"x.eq{t}(x)")
            calls_r.append(f"x.eq{t}(x)")
        if sh["selfret"] and r.random() < 0.5:
            calls_g.append(f"x.me{t}().{mname(t)}()")
            calls_r.append(f"x.me{t}().{mname(t)}()")
        if ntr == 2 and r.random() < 0.35:
            u = 1 - t
            bounds.append(f"Tr{u}")
            # đôi khi ràng buộc thứ hai KHÔNG được thân dùng: chỉ việc kiểm tại chỗ gọi mới bác được kiểu thiếu nó
            if not ambiguous and r.random() < 0.6:
                calls_g.append(f"x.{mname(u)}()")
                calls_r.append(f"x.{mname(u)}()")
        if "drop_bound" in muts and i == 0:
            bounds = bounds[1:]
        bg = f"<T: {' + '.join(bounds)}>" if bounds else "<T>"
        eg = calls_g[0]
        er = calls_r[0]
        for cg, cr in zip(calls_g[1:], calls_r[1:]):
            eg = f"({eg}) *% 31u64 +% {cg}"
            er = f"({er}).wrapping_mul(31u64).wrapping_add({cr})"
        both(f"ƒ g{i}{bg}(x: &T) → u64 ! ∅ {{ {eg} }}", f"fn g{i}{bg}(x: &T) -> u64 {{ {er} }}")
        if r.random() < 0.5:
            both(f"ƒ h{i}{bg}(x: &T) → u64 ! ∅ {{ g{i}(x) +% 1u64 }}", f"fn h{i}{bg}(x: &T) -> u64 {{ g{i}(x).wrapping_add(1u64) }}")
            gens.append((f"h{i}", t))
        gens.append((f"g{i}", t))
        if sh["static"] and r.random() < 0.7:
            sb = "" if "static_on_missing" in muts and r.random() < 0.5 else f": Tr{t}"
            both(
                f"ƒ n{i}<T{sb}>(k: u64) → T ! ∅ {{ T::mk{t}(k) }}",
                f"fn n{i}<T{sb}>(k: u64) -> T {{ T::mk{t}(k) }}",
            )
            gens.append((f"n{i}", t, "static"))
    both("ƒ id<T>(x: T) → T ! ∅ { x }", "fn id<T>(x: T) -> T { x }")

    # main
    body_g, body_r = ["μacc ≔ 0u64;"], ["let mut acc = 0u64;"]

    def add(eg, er):
        body_g.append(f"acc ← acc *% 1000003u64 +% {eg};")
        body_r.append(f"acc = acc.wrapping_mul(1000003u64).wrapping_add({er});")

    def let(n, eg, er=None):
        body_g.append(f"{n} ≔ {eg};")
        body_r.append(f"let {n} = {er or eg};")

    vals = []  # (tên, kiểu: ('s', k) | ('w', k) | ('ww', k))
    for i in range(r.randint(2, 4)):
        s = r.randrange(nst)
        depth = r.choice([0, 0, 1, 1, 2])
        e = f"S{s} {{ a: {r.randint(0, 50)}u64 }}"
        for _ in range(depth):
            e = f"W {{ v: {e} }}"
        if r.random() < 0.2:
            e = f"id({e})"
        let(f"v{i}", e)
        vals.append((f"v{i}", s, depth))

    def has(t, s, depth):
        if depth == 0:
            return impls.get((t, s), False)
        return wimpl[t] and has(t, s, depth - 1)

    n = 0
    for _ in range(r.randint(2, 7)):
        name, s, depth = r.choice(vals)
        ok = [t for t in range(ntr) if has(t, s, depth)]
        if not ok and r.random() < 0.9:
            continue
        t = r.choice(ok) if ok and r.random() < 0.92 else r.randrange(ntr)
        sh = traits[t]
        pick = r.randrange(8)
        cands = [x for x in gens if x[1] == t and len(x) == 2]
        if pick == 0 and sh["default"]:
            add(f"{name}.d{t}()", f"{name}.d{t}()")
        elif pick in (1, 2) and cands:
            fn = r.choice(cands)[0]
            add(f"{fn}(&{name})", f"{fn}(&{name})")
        elif pick == 3 and sh["selfarg"]:
            other = r.choice(vals)[0] if r.random() < 0.15 else name
            add(f"{name}.eq{t}(&{other})", f"{name}.eq{t}(&{other})")
        elif pick == 4 and sh["static"] and depth == 0:
            n += 1
            let(f"z{n}", f"S{s}::mk{t}({r.randint(0, 9)}u64)")
            add(f"z{n}.{mname(t)}()", f"z{n}.{mname(t)}()")
        elif pick == 5 and any(len(x) == 3 and x[1] == t for x in gens):
            fn = r.choice([x for x in gens if len(x) == 3 and x[1] == t])[0]
            n += 1
            ty = f"S{s}"
            for _ in range(depth):
                ty = f"W<{ty}>"
            body_g.append(f"z{n}: {ty} ≔ {fn}({r.randint(0, 9)}u64);")
            body_r.append(f"let z{n}: {ty} = {fn}({r.randint(0, 9)}u64);".replace(body_r[-1][:0], ""))
            # cùng đối số ở hai bản
            k = re.search(r"\((\d+)u64\)", body_g[-1]).group(1)
            body_r[-1] = f"let z{n}: {ty} = {fn}({k}u64);"
            add(f"z{n}.{mname(t)}()", f"z{n}.{mname(t)}()")
        elif pick == 6 and "reuse" in muts and r.random() < 0.7:
            n += 1
            let(f"c{n}", name)
            n += 1
            let(f"c{n}", name)
        elif pick == 7 and r.random() < 0.5:
            n += 1
            let(f"c{n}", name)
            add(f"c{n}.{mname(t)}()", f"c{n}.{mname(t)}()")
            vals = [v for v in vals if v[0] != name] + [(f"c{n}", s, depth)]
        else:
            add(f"{name}.{mname(t)}()", f"{name}.{mname(t)}()")
    # generic hai tham số, phương thức generic, impl riêng có ràng buộc, suy kiểu số nguyên
    both("▢ Pair<A, B> { x: A, y: B }", "struct Pair<A, B> { x: A, y: B }")
    pbound = r.choice(["Tr0", "Tr0", ""])
    if pbound:
        both(
            f"⊐<A: {pbound}, B> Pair<A, B> {{ ƒ first(&self) → u64 ! ∅ {{ self.x.{mname(0)}() }} }}",
            f"impl<A: {pbound}, B> Pair<A, B> {{ fn first(&self) -> u64 {{ self.x.{mname(0)}() }} }}",
        )
    both(
        "⊐<A, B> Pair<A, B> { ƒ with<C: Tr0>(&self, c: &C) → u64 ! ∅ { c." + mname(0) + "() +% 3u64 } }",
        "impl<A, B> Pair<A, B> { fn with<C: Tr0>(&self, c: &C) -> u64 { c." + mname(0) + "().wrapping_add(3u64) } }",
    )
    both("ƒ same<T>(a: T, b: T) → T ! ∅ { b }", "fn same<T>(a: T, b: T) -> T { b }")
    both("ƒ two<A, B>(a: A, b: B) → Pair<A, B> ! ∅ { Pair { x: a, y: b } }", "fn two<A, B>(a: A, b: B) -> Pair<A, B> { Pair { x: a, y: b } }")
    for k in range(r.randint(0, 2)):
        nm, s, depth = r.choice(vals)
        other, s2, depth2 = r.choice(vals)
        def fresh(sx, dx):
            e = f"S{sx} {{ a: {r.randint(0, 9)}u64 }}"
            for _ in range(dx):
                e = f"W {{ v: {e} }}"
            return e

        first = fresh(s, depth) if r.random() < 0.85 else nm
        if r.random() < 0.3:
            first = f"same({first}, {fresh(s, depth)})"
        ety = f"S{r.randrange(nst)} {{ a: {r.randint(0, 9)}u64 }}"
        let(f"p{k}", f"two({ety}, {first})")
        if r.random() < 0.6 and pbound:
            add(f"p{k}.first()", f"p{k}.first()")
        a2 = r.choice(vals)[0]
        add(f"p{k}.with(&{a2})", f"p{k}.with(&{a2})")
        add(f"p{k}.x.a", f"p{k}.x.a")
    for k in range(r.randint(0, 3)):
        w = r.choice(["u8", "u16", "u32", "u64"])
        lit = r.choice(["5", "200", "7", "9"]) if r.random() < 0.93 else r.choice(["300", "70000"])
        pick = r.randrange(5)
        if pick == 0:
            body_g.append(f"q{k} ≔ {lit}; r{k}: {w} ≔ q{k};")
            body_r.append(f"let q{k} = {lit}; let r{k}: {w} = q{k};")
        elif pick == 1:
            body_g.append(f"r{k}: {w} ≔ same({lit}, 1{w});")
            body_r.append(f"let r{k}: {w} = same({lit}, 1{w});")
        elif pick == 2:
            body_g.append(f"q{k} ≔ id({lit}); r{k}: {w} ≔ q{k};")
            body_r.append(f"let q{k} = id({lit}); let r{k}: {w} = q{k};")
        elif pick == 3:
            w2 = w if r.random() < 0.85 else r.choice(["u8", "u32", "u64"])
            body_g.append(f"r{k}: {w} ≔ same(1{w}, 2{w2});")
            body_r.append(f"let r{k}: {w} = same(1{w}, 2{w2});")
        else:
            body_g.append(f"t{k} ≔ two({lit}, true); r{k}: {w} ≔ t{k}.x;")
            body_r.append(f"let t{k} = two({lit}, true); let r{k}: {w} = t{k}.x;")
        add(f"r{k} as u64", f"r{k} as u64")
    both(f"ƒ main() → u64 ! ∅ {{ {' '.join(body_g)} acc }}", f"fn main() {{ let r = run(); println!(\"{{}}\", r); }}\nfn run() -> u64 {{ {' '.join(body_r)} acc }}")
    head = "#![allow(dead_code, unused_variables, unused_mut, non_camel_case_types)]"
    return "\n".join(g) + "\n", head + "\n" + "\n".join(rs) + "\n", sorted(muts)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--gritc", required=True)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--cases", type=int, default=500)
    ap.add_argument("--keep")
    a = ap.parse_args()
    d = a.keep or tempfile.mkdtemp(prefix="trait_vs_rustc_")
    os.makedirs(d, exist_ok=True)
    total = collections.Counter()
    groups = collections.defaultdict(list)
    pairs, example = collections.Counter(), {}
    for i in range(a.cases):
        g, rs, muts = make(a.seed, i)
        gp, rp, exe = os.path.join(d, f"t{i}.gt"), os.path.join(d, f"t{i}.rs"), os.path.join(d, f"t{i}.bin")
        open(gp, "w", encoding="utf-8").write(g)
        open(rp, "w", encoding="utf-8").write(rs)
        gc = subprocess.run([a.gritc, "check", gp, "--edition=2", "--json"], capture_output=True, text=True, timeout=300)
        # ICE, panic hay tín hiệu không phải phán quyết "bác"
        if gc.returncode not in (0, 1):
            total["cases"] += 1
            total["GRIT_CRASH"] += 1
            groups[("GRIT_CRASH", gc.returncode)].append(gp)
            continue
        codes = sorted({x["code"] for x in json.loads(gc.stdout)["diagnostics"] if x["code"].startswith("E")})
        if (gc.returncode == 1) != bool(codes):
            sys.exit(f"gritc: mã thoát {gc.returncode} không khớp mã lỗi {codes}: {gp}")
        rc = subprocess.run(["rustc", "--edition=2021", "--error-format=json", "-o", exe, rp], capture_output=True, text=True, timeout=300)
        rcodes = set()
        for line in rc.stderr.splitlines():
            if line.startswith("{"):
                m = json.loads(line)
                if m["level"] == "error" and m.get("code"):
                    rcodes.add(m["code"]["code"])
        rok, gok = rc.returncode == 0, not codes
        total["cases"] += 1
        # rustc bác mà không có mã lỗi = bộ sinh viết sai cú pháp; rustc crash cũng vậy. Grit bác vì cú pháp = chưa hề kiểm kiểu.
        if rc.returncode not in (0, 1) or (not rok and not rcodes) or any(c.startswith(("E01", "E12")) for c in codes):
            total["GENERATOR"] += 1
            groups[("GENERATOR", tuple(codes), tuple(sorted(rcodes)))].append(gp)
            continue
        if rok and gok:
            rv = subprocess.run([exe], capture_output=True, text=True, timeout=60)
            # bốn cách chạy đều phải ra đúng số của rustc: thông dịch và LLVM, giữ check và xoá check đã chứng minh
            wrong = []
            for backend in ("interpreter", "llvm"):
                for checks in ("all", "proven"):
                    gv = subprocess.run([a.gritc, "run", gp, "--edition=2", f"--backend={backend}", f"--checks={checks}"], capture_output=True, text=True, timeout=300)
                    m = re.search(r"main trả về (?:Int\()?(-?\d+)", gv.stdout + gv.stderr)
                    if not (m and rv.returncode == 0 and gv.returncode == 0 and m.group(1) == rv.stdout.strip()):
                        wrong.append((backend, checks))
            if wrong:
                total["DIFF_RUN"] += 1
                groups[("DIFF_RUN", tuple(wrong))].append(gp)
            else:
                total["both_accept"] += 1
        elif not rok and not gok:
            total["both_reject"] += 1
            pairs[(tuple(codes), tuple(sorted(rcodes)))] += 1
            example.setdefault((tuple(codes), tuple(sorted(rcodes))), gp)
        elif gok:
            total["WRONG_ACCEPT"] += 1
            groups[("WRONG_ACCEPT", tuple(sorted(rcodes)), tuple(muts))].append(gp)
        else:
            total["FALSE_REJECT"] += 1
            groups[("FALSE_REJECT", tuple(codes), tuple(muts))].append(gp)
        if rok:
            os.remove(exe)
    print(dict(total))
    for k, v in sorted(groups.items(), key=lambda kv: -len(kv[1]))[:30]:
        print(len(v), k, v[0])
    # hai bên cùng bác nhưng vì lý do khác nhau có thể che một bất đồng: in các cặp mã để soi
    for k, v in pairs.most_common(20):
        print("bác", v, k, example[k])
    print("thư mục:", d)
    failed = ("WRONG_ACCEPT", "FALSE_REJECT", "DIFF_RUN", "GRIT_CRASH", "GENERATOR")
    # bác gần hết thì gần như không so được giá trị nào (bình thường chừng 30% được nhận)
    if total["both_accept"] * 10 < total["cases"]:
        print("quá ít chương trình được cả hai nhận: không tính là đạt")
        sys.exit(1)
    sys.exit(1 if any(total[k] for k in failed) else 0)


if __name__ == "__main__":
    main()
