#!/usr/bin/env python3
"""So phán quyết vét cạn của `⌥` (E0305) với `match` của rustc (E0004) trên chương trình ngẫu nhiên.

Mỗi ca là MỘT hàm, viết hai lần (Grit và Rust) từ cùng một cây mẫu: bool, mọi độ rộng số nguyên với khoảng sát biên, char,
`Option`, tuple, enum và struct lồng, `&T` ở ngoài cùng, mẫu "hoặc", hằng làm mẫu, nhánh có điều kiện. Kết quả:
- `WRONG_ACCEPT`: Grit nhận mà rustc bảo thiếu nhánh (lỗi nặng);
- `FALSE_REJECT`: Grit báo E0305 mà rustc bảo đủ;
- `OTHER`: Grit báo mã khác (bộ sinh sai hoặc lỗ hổng khác, phải soi);
- `u128_needs_wildcard`: khác biệt đã quyết định (ADR-041), không tính là lỗi.
Chỗ cú pháp Grit hẹp hơn Rust nên bộ sinh tránh: hằng ở đầu khoảng, `..=b` không có đầu, literal/khoảng qua `&T`.
Số ca rustc báo có mẫu không tới được (Grit chưa cảnh báo) cũng được đếm.

Dùng: python3 tools/match_vs_rustc.py --gritc <đường dẫn> [--seed 1] [--files 100] [--big] [--keep <thư mục>]
"""
import argparse
import collections
import json
import os
import random
import subprocess
import sys
import tempfile

INTS = {}
for bits in (8, 16, 32, 64, 128):
    INTS[f"u{bits}"] = (0, 2**bits - 1)
    INTS[f"i{bits}"] = (-(2 ** (bits - 1)), 2 ** (bits - 1) - 1)
MAX_ARMS = 40


# `--big`: biến thể tải lớn, lồng nhau, nhiều `_` (đường "hàng toàn `_`" và trần ngân sách của `⌥`, FB-WILD-1).
BIG = False


class Case:
    def __init__(self, r, tag):
        self.r = r
        self.tag = tag
        self.decls = []  # (grit, rust)
        self.consts = []  # (grit, rust)
        self.n = 0

    def name(self, p):
        self.n += 1
        return f"{p}{self.tag}x{self.n}"

    # ---- kiểu ----
    def ty(self, depth):
        r = self.r
        k = r.randrange(10 if depth < 3 else 4)
        if k == 0:
            return ("bool",)
        if k in (1, 2):
            return ("int", r.choice(list(INTS)) if r.random() < 0.6 else r.choice(["u8", "i8"]))
        if k == 3:
            return ("char",)
        if k == 4:
            return ("opt", self.ty(depth + 1))
        if k == 5:
            return ("tup", [self.ty(depth + 1) for _ in range(r.randint(2, 3))])
        if k in (6, 7, 8):
            vs = [[self.ty(depth + 1) for _ in range(r.choice([0, 0, 1, 1, 2] + ([3, 5, 6] if BIG else [])))] for _ in range(r.randint(1, 4))]
            name = self.name("E")
            g = ", ".join(
                f"{name}v{i}" + (f"({', '.join(self.tg(t) for t in a)})" if a else "") for i, a in enumerate(vs)
            )
            rs = ", ".join(
                f"{name}v{i}" + (f"({', '.join(self.tg(t) for t in a)})" if a else "") for i, a in enumerate(vs)
            )
            self.decls.append((f"⊔ {name} {{ {g} }}", f"#[allow(dead_code)] enum {name} {{ {rs} }}"))
            return ("enum", name, vs)
        fs = [self.ty(depth + 1) for _ in range(r.randint(1, 6 if BIG else 3))]
        name = self.name("S")
        body = ", ".join(f"f{i}: {self.tg(t)}" for i, t in enumerate(fs))
        self.decls.append((f"▢ {name} {{ {body} }}", f"#[allow(dead_code)] struct {name} {{ {body} }}"))
        return ("struct", name, fs)

    def tg(self, t):
        k = t[0]
        if k in ("bool", "char"):
            return k
        if k == "int":
            return t[1]
        if k == "opt":
            return f"Option<{self.tg(t[1])}>"
        if k == "tup":
            return "(" + ", ".join(self.tg(x) for x in t[1]) + ")"
        return t[1]

    # ---- mẫu ----
    def cover(self, t):
        """Danh sách mẫu (cây) phủ HẾT kiểu `t`."""
        r = self.r
        if r.random() < (0.45 if BIG else 0.12):
            return [("wild",)]
        k = t[0]
        if k == "bool":
            return [("lit", "true"), ("lit", "false")]
        if k == "int":
            lo, hi = INTS[t[1]]
            cuts = set()
            for _ in range(r.randint(0, 3)):
                cuts.add(
                    r.choice([lo, lo + 1, hi - 1, -1, 0, 1, r.randint(lo, hi), r.randint(lo, hi)])
                )
            cuts = sorted(c for c in cuts if lo <= c < hi)
            out, a = [], lo
            for c in cuts + [hi]:
                out.append(("range", t[1], a, c))
                a = c + 1
            return out
        if k == "char":
            cuts = sorted({ord(r.choice("0AMazy")) for _ in range(r.randint(1, 3))})
            out, a = [], None
            for c in cuts:
                out.append(("crange", a, c))
                a = c + 1
            out.append(("crange", a, None))
            return out
        if k == "opt":
            return [("none",)] + [("some", p) for p in self.cover(t[1])]
        if k == "tup":
            return [("tup", ps) for ps in self.product(t[1])]
        if k == "struct":
            return [("struct", t[1], ps) for ps in self.product(t[2])]
        out = []
        for i, args in enumerate(t[2]):
            if not args:
                out.append(("variant", t[1], i, []))
            else:
                out += [("variant", t[1], i, ps) for ps in self.product(args)]
        return out

    def product(self, ts):
        rows = [[]]
        for t in ts:
            cov = self.cover(t)
            rows = [row + [p] for row in rows for p in cov]
            if len(rows) > MAX_ARMS:
                rows = [row[:-1] + [("wild",)] for row in rows[:: max(1, len(cov))]][:MAX_ARMS] or [[("wild",)]]
        return rows

    def perturb(self, p):
        """Làm lệch một chỗ trong mẫu (thu hẹp khoảng, thay `_`)."""
        r = self.r
        k = p[0]
        if k == "range":
            _, it, a, b = p
            if a == b:
                lo, hi = INTS[it]
                c = a + 1 if a < hi else a - 1
                return ("range", it, c, c)
            return ("range", it, a + 1, b) if r.random() < 0.5 else ("range", it, a, b - 1)
        if k == "crange":
            _, a, b = p
            if a is not None and (b is None or a < b):
                return ("crange", a + 1, b)
            if b is not None:
                return ("crange", a, b - 1) if a is None or a < b else ("crange", b + 1, b + 1)
        if k == "some":
            return ("some", self.perturb(p[1]))
        if k == "tup" and p[1]:
            i = r.randrange(len(p[1]))
            return ("tup", p[1][:i] + [self.perturb(p[1][i])] + p[1][i + 1 :])
        if k == "struct":
            i = r.randrange(len(p[2]))
            return ("struct", p[1], p[2][:i] + [self.perturb(p[2][i])] + p[2][i + 1 :])
        if k == "variant" and p[3]:
            i = r.randrange(len(p[3]))
            return ("variant", p[1], p[2], p[3][:i] + [self.perturb(p[3][i])] + p[3][i + 1 :])
        return p

    def merge_or(self, a, b):
        """Gộp hai mẫu thành "hoặc" ở chỗ KHÁC NHAU duy nhất nếu có (or lồng), không thì ở ngoài."""
        if a[0] == b[0]:
            key = {"tup": 1, "struct": 2, "variant": 3}.get(a[0])
            if a[0] == "some":
                return ("some", self.merge_or(a[1], b[1]))
            if key and a[:key] == b[:key]:
                diff = [i for i, (x, y) in enumerate(zip(a[key], b[key])) if x != y]
                if len(diff) == 1:
                    i = diff[0]
                    kids = a[key][:i] + [self.merge_or(a[key][i], b[key][i])] + a[key][i + 1 :]
                    return a[:key] + (kids,)
        return ("or", [a, b])

    def arms(self, t):
        r = self.r
        pats = self.cover(t)[:MAX_ARMS]
        r.shuffle(pats)
        while len(pats) > 1 and r.random() < 0.35:
            i, j = r.sample(range(len(pats)), 2)
            m = self.merge_or(pats[i], pats[j])
            pats = [p for k, p in enumerate(pats) if k not in (i, j)] + [m]
        mode = r.randrange(6)
        if mode == 0 and len(pats) > 1:
            pats.pop(r.randrange(len(pats)))
        elif mode == 1:
            i = r.randrange(len(pats))
            pats[i] = self.perturb(pats[i])
        elif mode == 2:
            extra = self.cover(t)
            pats.insert(r.randrange(len(pats) + 1), r.choice(extra))
        arms = [(p, False) for p in pats]
        if r.random() < 0.3:
            i = r.randrange(len(arms))
            arms[i] = (arms[i][0], True)
            if r.random() < 0.5:
                arms.append((arms[i][0], False))
        return arms

    # ---- in ----
    def lit(self, it, v):
        s = f"{v}{it}"
        if self.r.random() < 0.15:
            name = self.name("K")
            self.consts.append((f"□ {name}: {it} ≔ {s};", f"const {name}: {it} = {s};"))
            return name
        return s

    def text(self, p, binds, nested=False):
        r = self.r
        k = p[0]
        if k == "wild":
            if binds and r.random() < 0.2:
                return self.name("b")
            return "_"
        if k == "lit":
            return p[1]
        if k == "range":
            _, it, a, b = p
            lo, hi = INTS[it]
            if a == b and r.random() < 0.7:
                return self.lit(it, a)
            # hằng ở ĐẦU KHOẢNG không phải cú pháp Grit (chỉ cả mẫu là một tên hằng)
            forms = [f"{a}{it}..={b}{it}"]
            if a == lo and b < hi:
                # Grit chỉ có `..b` (loại trừ), không có `..=b`
                forms.append(f"..{b + 1}{it}")
            if b == hi:
                forms.append(f"{a}{it}..")
            if b < hi:
                forms.append(f"{a}{it}..{b + 1}{it}")
            return r.choice(forms)
        if k == "crange":
            _, a, b = p
            q = lambda c: "'" + chr(c) + "'"
            if a is None and b is None:
                return "_"
            if a is None:
                return f"..{q(b + 1)}"
            if b is None:
                return f"{q(a)}.."
            return q(a) if a == b else f"{q(a)}..={q(b)}"
        if k == "none":
            return "None"
        if k == "some":
            return f"Some({self.text(p[1], binds, True)})"
        if k == "tup":
            return "(" + ", ".join(self.text(x, binds, True) for x in p[1]) + ")"
        if k == "struct":
            return f"{p[1]} {{ " + ", ".join(f"f{i}: {self.text(x, binds, True)}" for i, x in enumerate(p[2])) + " }"
        if k == "variant":
            args = f"({', '.join(self.text(x, binds, True) for x in p[3])})" if p[3] else ""
            return f"{p[1]}::{p[1]}v{p[2]}{args}"
        parts = [self.text(x, False, True) for x in p[1]]
        s = " | ".join(parts)
        return s


def make_case(seed, idx):
    r = random.Random(seed * 100003 + idx)
    c = Case(r, idx)
    t = c.ty(0)
    # qua `&T` Grit chỉ cho mẫu PHÁ CẤU TRÚC (ADR-040): literal/khoảng trên `&u8` là E0301, nên `&` chỉ đặt ngoài kiểu có cấu trúc
    ref = t[0] in ("opt", "tup", "enum", "struct") and r.random() < 0.2
    u128 = "u128" in json.dumps([t, c.decls])
    arms = c.arms(t)
    grit, rust = [], []
    for p, guard in arms:
        # không bind trong mẫu "hoặc" hay nhánh có điều kiện (Grit đòi `Copy`, E0323)
        state = r.getstate()
        s = c.text(p, not guard)
        del state
        grit.append(f"{s}{' ⎇ g' if guard else ''} ↦ 0u32")
        rust.append(f"{s}{' if g' if guard else ''} => 0u32")
    amp = "&" if ref else ""
    g = f"ƒ f{idx}(v: {amp}{c.tg(t)}, g: bool) → u32 ! ∅ {{ ⌥ v {{ {', '.join(grit)} }} }}"
    rs = f"pub fn f{idx}(v: {amp}{c.tg(t)}, g: bool) -> u32 {{ match v {{ {', '.join(rust)} }} }}"
    return c.decls + c.consts, g, rs, u128


def grit_verdicts(gritc, path, env):
    p = subprocess.run(
        [gritc, "check", path, "--edition=2", "--json"], capture_output=True, text=True, timeout=300, env=env
    )
    out = collections.defaultdict(set)
    # mã 2 (ICE), 3, 101 (panic) hay tín hiệu không phải phán quyết: dừng hẳn, không được tính là nhận
    if p.returncode not in (0, 1):
        sys.exit(f"gritc lỗi (mã {p.returncode}): {path}\n{p.stderr[-800:]}{p.stdout[-800:]}")
    try:
        data = json.loads(p.stdout)
    except json.JSONDecodeError:
        sys.exit(f"gritc không in JSON (mã {p.returncode}): {path}\n{p.stderr[-800:]}")
    for d in data["diagnostics"]:
        if not d["code"].startswith("E"):
            continue
        span = d.get("span") or d["spans"][0]
        line = span["start"]["line"]
        out[line].add(d["code"])
    if (p.returncode == 1) != bool(out):
        sys.exit(f"gritc: mã thoát {p.returncode} không khớp số lỗi: {path}")
    return out


def rust_verdicts(path, outdir):
    p = subprocess.run(
        ["rustc", "--edition=2021", "--crate-type=lib", "--emit=metadata", "--error-format=json", "--out-dir", outdir, path],
        capture_output=True, text=True, timeout=300,
    )
    errs, unreachable = collections.defaultdict(set), collections.Counter()
    if p.returncode not in (0, 1):
        sys.exit(f"rustc lỗi (mã {p.returncode}): {path}\n{p.stderr[-800:]}")
    for line in p.stderr.splitlines():
        if not line.startswith("{"):
            continue
        d = json.loads(line)
        code = (d.get("code") or {}).get("code")
        spans = [s for s in d.get("spans", []) if s["is_primary"]]
        if d["level"] == "error":
            # lỗi cú pháp không có mã: vẫn phải thấy (dòng 0 nếu không có chỗ), trừ dòng tổng kết
            if spans or not d["message"].startswith("aborting due to"):
                errs[spans[0]["line_start"] if spans else 0].add(code or "không mã")
        elif not spans:
            continue
        elif code == "unreachable_patterns":
            unreachable[spans[0]["line_start"]] += 1
    if (p.returncode == 1) != bool(errs):
        sys.exit(f"rustc: mã thoát {p.returncode} không khớp số lỗi: {path}")
    return errs, unreachable


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--gritc", required=True)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--files", type=int, default=100)
    ap.add_argument("--per-file", type=int, default=20)
    ap.add_argument("--keep")
    ap.add_argument("--big", action="store_true", help="biến thể và struct nhiều trường, nhiều `_`")
    # `u128_needs_wildcard` là từ chối oan được tha: chạy không có `u128` để chắc việc tha không che lỗi khác
    ap.add_argument("--no-u128", action="store_true")
    a = ap.parse_args()
    global BIG
    BIG = a.big
    if a.no_u128:
        del INTS["u128"]
    d = a.keep or tempfile.mkdtemp(prefix="match_vs_rustc_")
    os.makedirs(d, exist_ok=True)
    env = dict(os.environ)
    total = collections.Counter()
    bad = []
    for f in range(a.files):
        gl, rl, owner = [], [], {}
        rl.append("#![allow(unused_variables, dead_code, non_upper_case_globals, non_camel_case_types)]")
        gl.append("// sinh bởi tools/match_vs_rustc.py")
        for i in range(a.per_file):
            idx = f * a.per_file + i
            decls, g, rs, u128 = make_case(a.seed, idx)
            for gd, rd in decls:
                gl.append(gd)
                rl.append(rd)
            # cùng số dòng cho hàm ở hai bản
            while len(gl) < len(rl):
                gl.append("")
            while len(rl) < len(gl):
                rl.append("")
            gl.append(g)
            rl.append(rs)
            owner[len(gl)] = (idx, u128)
        gl.append("ƒ main() ! ∅ { }")
        gp, rp = os.path.join(d, f"m{f}.gt"), os.path.join(d, f"m{f}.rs")
        open(gp, "w", encoding="utf-8").write("\n".join(gl) + "\n")
        open(rp, "w", encoding="utf-8").write("\n".join(rl) + "\n")
        ge = grit_verdicts(a.gritc, gp, env)
        re_, unreach = rust_verdicts(rp, d)
        # Một lỗi KHÁC E0305/E0004 ở bất kỳ đâu có thể chặn việc kiểm các hàm còn lại: "không có lỗi" khi đó KHÔNG phải là nhận,
        # nên bỏ phán quyết của CẢ tệp và đếm là hỏng.
        other_g = {c for cs in ge.values() for c in cs} - {"E0305"}
        other_r = {c for cs in re_.values() for c in cs} - {"E0004"}
        stray = (set(ge) | set(re_)) - set(owner)
        if other_g or other_r or stray:
            key = "GENERATOR" if other_r else "OTHER"
            total["cases"] += len(owner)
            total[key] += len(owner)
            bad.append((key, gp, sorted(other_g), sorted(other_r), sorted(stray)))
            continue
        for line, (idx, u128) in owner.items():
            g, r_ = ge.get(line, set()), re_.get(line, set())
            total["cases"] += 1
            if unreach.get(line):
                total["rustc_unreachable"] += 1
            key = {(False, False): "both_accept", (True, True): "both_reject",
                   (False, True): "WRONG_ACCEPT", (True, False): "FALSE_REJECT"}[("E0305" in g, "E0004" in r_)]
            # ADR-041: miền `u128` không mô hình hoá, chỉ `_`/tên mới vét cạn
            if key == "FALSE_REJECT" and u128:
                key = "u128_needs_wildcard"
            total[key] += 1
            if key.isupper():
                bad.append((key, gp, line))
    print(dict(total))
    for b in bad[:25]:
        print(*b)
    print("thư mục:", d)
    if total["both_accept"] * 3 < total["cases"]:
        print("quá ít ca được cả hai nhận: không tính là đạt")
        sys.exit(1)
    sys.exit(1 if total["WRONG_ACCEPT"] or total["FALSE_REJECT"] or total["OTHER"] or total["GENERATOR"] else 0)


if __name__ == "__main__":
    main()
