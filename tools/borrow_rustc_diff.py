#!/usr/bin/env python3
"""Đối chiếu bộ kiểm mượn với rustc trên chương trình ngẫu nhiên viết song song bằng Grit và Rust (struct có một hoặc hai lifetime, `&`, `&!`, gán
qua tham chiếu, gán trường, dựng struct, gọi hàm có chữ ký lifetime, phạm vi lồng).

Grit nhận mà rustc bác = nghi SÓT LỖI (thoát 1). Grit bác mà rustc nhận = mất chính xác, chỉ đếm.
Dùng: python3 tools/borrow_rustc_diff.py <gritc> <số chương trình> <hạt giống> [--show-lost K]
"""
import collections
import os
import random
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

INT = ("i",)


def gt(t, lts):
    """Kiểu Grit; `lts` là bộ lặp tên lifetime hoặc None (kiểu trong thân, không cần viết)."""
    if t == INT:
        return "u32"
    if t[0] == "s":
        return t[1] + "<" + ", ".join(next(lts) for _ in range(t[2])) + ">"
    if t[0] == "g":
        return "G<%s, %s>" % (next(lts), gt(t[1], lts))
    return ("&!" if t[0] == "m" else "&") + next(lts) + " " + gt(t[1], lts)


def rs(t, lts):
    if t == INT:
        return "u32"
    if t[0] == "s":
        return t[1] + "<" + ", ".join(next(lts) for _ in range(t[2])) + ">"
    if t[0] == "g":
        return "G<%s, %s>" % (next(lts), rs(t[1], lts))
    return "&" + next(lts) + (" mut " if t[0] == "m" else " ") + rs(t[1], lts)


def slots(t):
    return 0 if t in (INT, ("A",)) else t[2] if t[0] == "s" else 1 + slots(t[1])


GT_PRELUDE = """ƒ eat(x: u32) ! ∅ { }
▢ G<'a, T> { g0: &'a T, g1: T }
▢ D<'a, 'b> { d0: &'a u32, d1: &'b u32 }
ƒ same<T>(x: T, y: T) → T ! ∅ { x }
ƒ idr<'r, T>(x: &'r T) → &'r T ! ∅ { x }
ƒ peel<'c, 'a>(x: &'c &'a u32) → &'c u32 ! ∅ { *x }
ƒ mk<'p, 'q>(ar: &'p Arena, b: &'q u32) → &'p &'q u32 ! {mem} { ar.alloc(b) }"""
RS_PRELUDE = """fn eat(_x: u32) { }
struct G<'a, T> { g0: &'a T, g1: T }
struct D<'a, 'b> { d0: &'a u32, d1: &'b u32 }
fn same<T>(x: T, _y: T) -> T { x }
fn idr<'r, T>(x: &'r T) -> &'r T { x }
fn peel<'c, 'a>(x: &'c &'a u32) -> &'c u32 { *x }
fn mk<'p, 'q>(ar: &'p Arena, b: &'q u32) -> &'p &'q u32 { ar.alloc(b) }
struct Arena;
impl Arena { fn new() -> Arena { Arena } fn alloc<T>(&self, _x: T) -> &T { loop { } } }
impl Drop for Arena { fn drop(&mut self) { } }"""


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.structs = {}
        self.fns = []
        self.g, self.s = [], []
        self.k = 0

    def ty(self, depth, names):
        r = self.r
        x = r.random()
        if names and x < 0.2:
            n = r.choice(names)
            return ("s", n, self.structs[n][0])
        if depth > 0 and x < 0.27:
            return ("g", self.ty(depth - 1, []))
        if depth == 0 or x < 0.6:
            return (r.choice("rm"), INT)
        return (r.choice("rrm"), self.ty(depth - 1, names))

    def decls(self):
        r = self.r
        for i in range(r.randint(1, 2)):
            name = "SP"[i]
            fields = [self.ty(1, list(self.structs)) for _ in range(r.randint(1, 3))]
            n = sum(map(slots, fields))
            pool = r.sample(["'a", "'b"], r.choice([1, 2, 2]))
            lts = [r.choice(pool) for _ in range(n)]
            used = sorted(set(lts))
            if len(used) == 1:
                lts, used = ["'a"] * n, ["'a"]
            self.structs[name] = (len(used), fields)
            for out, f, sep in ((self.g, gt, "▢"), (self.s, rs, "struct")):
                it = iter(lts)
                out.append(
                    "%s %s<%s> { %s }" % (sep, name, ", ".join(used), ", ".join("f%d: %s" % (j, f(t, it)) for j, t in enumerate(fields)))
                )
        for i in range(r.randint(0, 2)):
            params = [self.ty(1, list(self.structs)) for _ in range(r.randint(1, 3))]
            ret = r.choice([INT, self.ty(1, list(self.structs)), self.ty(0, list(self.structs))])
            names = ["'a", "'b", "'c"][: r.randint(1, 3)]
            pl = [[r.choice(names) for _ in range(slots(t))] for t in params]
            seen = sorted({x for p in pl for x in p})
            rl = [r.choice(seen) for _ in range(slots(ret))]
            env = [["p%d" % j, t, r.random() < 0.5] for j, t in enumerate(params)]
            gb, sb = self.block(env, r.randint(0, 3), 1)
            eg, es = self.expr(ret, env, 2)
            sig = "%s<%s>" % ("fn%d" % i, ", ".join(seen))
            self.g.append(
                "ƒ %s(%s) → %s ! {mem} { %s%s }"
                % (sig, ", ".join("%sp%d: %s" % ("μ" if env[j][2] else "", j, gt(t, iter(pl[j]))) for j, t in enumerate(params)), gt(ret, iter(rl)), gb, eg)
            )
            self.s.append(
                "fn %s(%s) -> %s { %s%s }"
                % (sig, ", ".join("%sp%d: %s" % ("mut " if env[j][2] else "", j, rs(t, iter(pl[j]))) for j, t in enumerate(params)), rs(ret, iter(rl)), sb, es)
            )
            self.fns.append(("fn%d" % i, params, ret))

    def places(self, want, env, depth=4, mut=False):
        """Các chỗ có kiểu `want`: (văn bản, qua `&`?)."""
        out = []

        def go(txt, t, d, ok):
            if t == want and ok:
                out.append(txt)
            if d == 0:
                return
            if t[0] in "rm":
                go("(*%s)" % txt, t[1], d - 1, t[0] == "m" or not mut)
            elif t[0] == "s":
                for j, f in enumerate(self.structs[t[1]][1]):
                    go("%s.f%d" % (txt, j), f, d - 1, ok)
            elif t[0] == "g":
                go(txt + ".g0", ("r", t[1]), d - 1, ok)
                go(txt + ".g1", t[1], d - 1, ok)

        for n, t, m in env:
            go(n, t, depth, m or not mut)
        return out

    def expr(self, t, env, d):
        """(Grit, Rust) của một biểu thức kiểu `t`."""
        r = self.r
        opts = []
        pl = self.places(t, env)
        if pl:
            opts += [lambda: (lambda p: (p, p))(r.choice(pl))] * 3
        if t == INT:
            opts.append(lambda: ("1u32", "1u32"))
        elif t[0] in "rm":
            tgt = self.places(t[1], env, mut=t[0] == "m")
            if tgt:
                pre = ("&!", "&mut ") if t[0] == "m" else ("&", "&")
                opts += [lambda: (lambda p: (pre[0] + p, pre[1] + p))(r.choice(tgt))] * 5
            if t[0] == "r" and d > 0:

                def lib():
                    has = any(v[0] == "ar" for v in env)
                    how = r.choice(["idr", "peel"] + ["ar.alloc", "mk"] * has)
                    inner = {"ar.alloc": t[1], "idr": t, "peel": ("r", t), "mk": t[1]}[how]
                    if how == "peel" and t[1] != INT or how == "mk" and t[1] != ("r", INT):
                        return None
                    e = self.expr(inner, env, d - 1)
                    call = "mk(&ar, %s)" if how == "mk" else how + "(%s)"
                    return e and tuple(call % x for x in e)

                opts += [lib] * 3
        elif t[0] == "g" and d > 0:

            def pair():
                a, b = self.expr(("r", t[1]), env, d - 1), self.expr(t[1], env, d - 1)
                return tuple("G { g0: %s, g1: %s }" % (a[k], b[k]) for k in (0, 1))

            opts += [pair] * 4
        elif d > 0:

            def build():
                fs = [self.expr(f, env, d - 1) for f in self.structs[t[1]][1]]
                if any(f is None for f in fs):
                    return None
                return tuple("%s { %s }" % (t[1], ", ".join("f%d: %s" % (j, f[k]) for j, f in enumerate(fs))) for k in (0, 1))

            opts += [build] * 4
        if d > 0 and t != INT:

            def same():
                a, b = self.expr(t, env, d - 1), self.expr(t, env, d - 1)
                return tuple("same(%s, %s)" % (a[k], b[k]) for k in (0, 1))

            opts.append(same)
        if d > 0:
            for n, ps, ret in self.fns:
                if ret == t:

                    def call(n=n, ps=ps):
                        a = [self.expr(p, env, d - 1) for p in ps]
                        if any(x is None for x in a):
                            return None
                        return tuple("%s(%s)" % (n, ", ".join(x[k] for x in a)) for k in (0, 1))

                    opts += [call] * 2
        r.shuffle(opts)
        for o in opts:
            e = o()
            if e:
                return e
        # không dựng được: biểu thức luôn đúng kiểu ở cả hai ngôn ngữ, không trả về
        return ("never()", "never()") if t != INT else ("1u32", "1u32")

    def chain(self, env):
        """Mượn một biến, chuyển khoản vay qua vài hàm, rồi có thể ghi biến và đọc lại khoản vay: đúng dạng một quan hệ vùng bị bỏ sót gây hại."""
        r = self.r
        vs = [v[0] for v in env if v[1] == INT and v[2]]
        if not vs:
            return "", ""
        v = r.choice(vs)
        e = "&" + v
        ops = ["idr(%s)", "same(%s, %s)", "same(%s, &{o})", "G { g0: %s, g1: 1u32 }.g0", "D { d0: %s, d1: &{o} }.d0", "D { d0: &{o}, d1: %s }.d1"]
        if any(x[0] == "ar" for x in env):
            ops += ["peel(mk(&ar, %s))", "*mk(&ar, %s)", "peel(ar.alloc(%s))"] * 2
        for _ in range(r.randint(1, 3)):
            op = r.choice(ops).replace("{o}", r.choice(vs))
            e = op.replace("%s", e)
        z = "x%d" % self.k
        self.k += 1
        tail = ("%s ← 1u32; " % v) * (r.random() < 0.6) + ("eat(*%s); " % z) * (r.random() < 0.6)
        return "%s ≔ %s; %s" % (z, e, tail), "let %s = %s; %s" % (z, e, tail.replace("←", "="))

    def block(self, env, n, depth):
        r = self.r
        env = list(env)
        g, s = "", ""
        for _ in range(n):
            x = r.random()
            if x < 0.05 and not any(v[0] == "ar" for v in env):
                g += "ar ≔ Arena::new(); "
                s += "let ar = Arena::new(); "
                env.append(["ar", ("A",), False])
            elif x < 0.15:
                v = "x%d" % self.k
                self.k += 1
                m = r.random() < 0.7
                g += "%s%s ≔ %du32; " % ("μ" if m else "", v, self.k)
                s += "let %s%s = %du32; " % ("mut " if m else "", v, self.k)
                env.append([v, INT, m])
            elif x < 0.5:
                t = r.choice([self.ty(1, list(self.structs)), ("s", *r.choice([(n, v[0]) for n, v in self.structs.items()])), ("g", self.ty(0, []))])
                e = self.expr(t, env, 2)
                if "never" in e[0]:
                    continue
                v = "x%d" % self.k
                self.k += 1
                m = r.random() < 0.7
                g += "%s%s ≔ %s; " % ("μ" if m else "", v, e[0])
                s += "let %s%s = %s; " % ("mut " if m else "", v, e[1])
                env.append([v, t, m])
            elif x < 0.6:
                a = self.chain(env)
                g, s = g + a[0], s + a[1]
            elif x < 0.76:
                cands = [t for t in [INT, ("r", INT), ("m", INT), ("r", ("r", INT)), *[("s", n, v[0]) for n, v in self.structs.items()]]]
                r.shuffle(cands)
                for t in cands:
                    pl = self.places(t, env, mut=True)
                    e = self.expr(t, env, 1) if pl else None
                    if e and "never" not in e[0]:
                        p = r.choice(pl)
                        g += "%s ← %s; " % (p, e[0])
                        s += "%s = %s; " % (p, e[1])
                        # Ghi trường của một local: rustc coi đó là một lần DÙNG local, Grit thì không (giá trị cũ của trường không bao giờ được
                        # đọc nữa nên không mất an toàn). Đọc lại ngay sau đó để hai bên xét cùng một điều.
                        root = re.search(r"\w+", p).group(0)
                        back = self.places(INT, [v for v in env if v[0] == root])
                        if back and p != root:
                            q = r.choice(back)
                            g += "eat(%s); " % q
                            s += "eat(%s); " % q
                        break
            elif x < 0.9:
                pl = self.places(INT, env)
                if pl:
                    p = r.choice(pl)
                    g += "eat(%s); " % p
                    s += "eat(%s); " % p
            elif depth > 0:
                a, b = self.block(env, r.randint(1, 4), depth - 1)
                g += "{ %s}; " % a
                s += "{ %s}; " % b
        return g, s

    def program(self):
        self.g.append(GT_PRELUDE)
        self.s.append(RS_PRELUDE)
        self.decls()
        g, s = self.block([], self.r.randint(5, 11), 2)
        self.g.append("ƒ top() ! {mem} { %s}\nƒ main() ! ∅ { }" % g)
        self.s.append("fn top() { %s}" % s)
        return "\n".join(self.g) + "\n", "\n".join(self.s) + "\n"


def main():
    gritc, n, seed = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    show = int(sys.argv[sys.argv.index("--show-lost") + 1]) if "--show-lost" in sys.argv else 0
    tally, lost, codes = collections.Counter(), [], collections.Counter()
    bad = []

    def one(k):
        g, s = Gen(seed * 1_000_003 + k).program()
        if "never" in g:
            return "bỏ (không dựng được)", None, g, s, ""
        with tempfile.TemporaryDirectory() as d:
            gp, sp = os.path.join(d, "p.gt"), os.path.join(d, "p.rs")
            open(gp, "w", encoding="utf-8").write(g)
            open(sp, "w", encoding="utf-8").write(s)
            a = subprocess.run([gritc, "check", "--json", gp], capture_output=True, text=True, timeout=60)
            b = subprocess.run(
                ["rustc", "--edition=2021", "--crate-type=lib", "--emit=metadata", "-Awarnings", "-o", os.path.join(d, "o"), sp],
                capture_output=True,
                text=True,
                timeout=60,
            )
        gc = sorted(set(re.findall(r'"code":"(E\d+)"', a.stdout)))
        rc = sorted(set(re.findall(r"^error\[(E\d+)\]", b.stderr, re.M))) or (["E?"] if b.returncode else [])
        if a.returncode not in (0, 1):
            return "ICE", k, g, s, a.stdout[-600:]
        return ("nhận" if not gc else "bác", "nhận" if not rc else "bác"), k, g, s, "%s | %s" % (gc, rc)

    with ThreadPoolExecutor(os.cpu_count() or 2) as ex:
        for v, k, g, s, info in ex.map(one, range(n)):
            tally[str(v)] += 1
            if v == ("nhận", "bác") or v == "ICE":
                bad.append((k, g, s, info))
            if v == ("bác", "nhận"):
                lost.append((len(g), k, g, s, info))
            if isinstance(v, tuple):
                codes[info] += 1
    print(dict(tally))
    print(codes.most_common(12))
    for k, g, s, info in bad[:5]:
        print("=== NGHI SÓT LỖI #%d %s\n%s\n%s" % (k, info, g, s))
    for _, k, g, s, info in sorted(lost)[:show]:
        print("--- mất chính xác #%d %s\n%s" % (k, info, g))
    print("SỐ NGHI SÓT:", len(bad))
    # bác gần hết thì không thấy được lỗi nhận sai lẫn lỗi từ chối oan (bình thường chừng 45% được cả hai nhận)
    if tally[str(("nhận", "nhận"))] * 5 < n:
        print("quá ít chương trình được cả hai nhận: không tính là đạt")
        sys.exit(1)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
