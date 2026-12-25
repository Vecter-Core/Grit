#!/usr/bin/env python3
"""Đột biến mã nguồn Rust theo dòng (M6, ADR-023 §10a): sinh đột biến, áp từng cái trên MỘT bản sao làm việc, chạy bộ test,
ghi kết quả. Mỗi đột biến cần >=1 test ĐỎ thật (không tính lỗi biên dịch/liên kết); treo = bị bắt.

Dùng:
  python tools/mut.py list  <tệp.rs>...                      # in các đột biến sẽ sinh (không chạy)
  python tools/mut.py run   --workers 3 --out kq.jsonl <tệp.rs>...
  python tools/mut.py report kq.jsonl

Mỗi worker có thư mục riêng `D:/Grit_mut/wN` (sao chép Cargo.*, crates/, tests/) và `target/` riêng; kết quả ghi nối vào
tệp .jsonl nên chạy lại sẽ tiếp tục (bỏ qua đột biến đã có kết quả). Luôn hoàn nguyên tệp sau mỗi đột biến.
Cần PYTHONIOENCODING=utf-8.
"""
import argparse
import concurrent.futures as cf
import hashlib
import json
import os
import re
import shutil
import subprocess
import shutil
BASH = shutil.which("bash") or "bash"  # Windows: CreateProcess ưu tiên System32\bash.exe (WSL); which() theo PATH (Git Bash đứng đầu)
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rust_items import test_item_lines  # noqa: E402

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WORK = os.environ.get("GRIT_MUT_DIR", "D:/Grit_mut")
TEST_CMD = os.environ.get("GRIT_MUT_TEST", "cargo test -p gt-borrowck").split()
TIMEOUT = int(os.environ.get("GRIT_MUT_TIMEOUT", "900"))

# (regex, thay thế, tên) — áp lên MỖI lần xuất hiện trong dòng mã (không phải chú thích)
RULES = [
    (r"(?<![=!<>])==(?!=)", "!=", "== → !="),
    (r"!=(?!=)", "==", "!= → =="),
    (r" <= ", " < ", "<= → <"),
    (r" < ", " <= ", "< → <="),
    (r" >= ", " > ", ">= → >"),
    (r" > ", " >= ", "> → >="),
    (r" && ", " || ", "&& → ||"),
    (r" \|\| ", " && ", "|| → &&"),
    (r"\btrue\b", "false", "true → false"),
    (r"\bfalse\b", "true", "false → true"),
    (r"(if|while|&&|\|\|) !", r"\1 ", "bỏ phủ định"),
    (r"\.any\(", ".all(", "any → all"),
    (r"\.all\(", ".any(", "all → any"),
    (r"Kind::UniqueBorrow", "Kind::SharedBorrow", "UniqueBorrow → SharedBorrow"),
    (r"Kind::SharedBorrow", "Kind::UniqueBorrow", "SharedBorrow → UniqueBorrow"),
    (r"Kind::Read\b", "Kind::Write", "Read → Write"),
    (r"Kind::Write\b", "Kind::Read", "Write → Read"),
    (r"Kind::Move\b", "Kind::Read", "Move → Read"),
    (r"Depth::Deep", "Depth::Shallow", "Deep → Shallow"),
    (r"Depth::Shallow", "Depth::Deep", "Shallow → Deep"),
    (r"BorrowKind::Unique\b", "BorrowKind::Shared", "Unique → Shared"),
    (r"BorrowKind::Shared\b", "BorrowKind::Unique", "Shared → Unique"),
    (r"return false;", "return true;", "return false → true"),
    (r"return true;", "return false;", "return true → false"),
    (r"\bcontinue;", "break;", "continue → break"),
    (r" \+ 1\b", " - 1", "+1 → -1"),
    (r" - 1\b", " + 1", "-1 → +1"),
    (r"\bis_some\(\)", "is_none()", "is_some → is_none"),
    (r"\bis_none\(\)", "is_some()", "is_none → is_some"),
    (r"\.max\(", ".min(", "max → min"),
    (r"\.min\(", ".max(", "min → max"),
    (r"checked_add\(", "checked_sub(", "checked_add → checked_sub"),
    (r"checked_sub\(", "checked_add(", "checked_sub → checked_add"),
    (r"Tri::Yes\b", "Tri::Maybe", "Yes → Maybe"),
    (r"Tri::No\b", "Tri::Maybe", "No → Maybe"),
    (r"\bis_empty\(\)", "!{X}.is_empty()", None),  # xử lý riêng bên dưới (bỏ qua)
]
RULES = [r for r in RULES if r[2] is not None]

# `if COND {` (kể cả `} else if COND {`) trên một dòng
IF_RE = re.compile(r"^(\s*(?:\} else )?)if (?!let )(.+?) \{\s*$")

# xoá nguyên một câu lệnh (một dòng) có tác dụng phụ lên bảng/tập
DELETE_RE = re.compile(
    r"^(\s*)((self|out|v|acc|res|work|ls|us|stack|ops)\b[\w\.\[\]]*\.(push|insert|remove|extend|union_with|subtract|clear|add_region|constrain|relate)\(.*\)\??;)\s*$"
)


def code_part(line):
    """Phần mã của một dòng (bỏ chú thích `//`; không xử lý chuỗi chứa `//`, chấp nhận)."""
    i = line.find("//")
    return line if i < 0 else line[:i]


def skip_line(line, in_test):
    t = line.strip()
    return (
        in_test
        or not t
        or t.startswith("//")
        or t.startswith("#[")
        or t.startswith("#![")
        or t.startswith("///")
        or t.startswith("use ")
    )


def gen_file(path):
    with open(path, encoding="utf-8", newline="") as f:
        text = f.read()
    crlf = "\r\n" in text
    lines = text.replace("\r\n", "\n").split("\n")
    out = []
    in_test = test_item_lines(lines)
    for ln, line in enumerate(lines):
        if skip_line(line, ln in in_test):
            continue
        code = code_part(line)
        for pat, rep, name in RULES:
            for m in re.finditer(pat, code):
                new = code[: m.start()] + m.expand(rep) + code[m.end():] + line[len(code):]
                if new != line:
                    out.append((path, ln, name, line, new))
        m = IF_RE.match(code)
        if m:
            pre, cond = m.group(1), m.group(2)
            for rep, name in (("true", "condition → true"), ("false", "condition → false"), (f"!({cond})", "condition → phủ định")):
                out.append((path, ln, name, line, f"{pre}if {rep} {{" + line[len(code):]))
        m = DELETE_RE.match(code)
        if m:
            out.append((path, ln, "xoá câu lệnh", line, m.group(1) + "{}; // đã xoá"))
    uniq, seen = [], set()
    for p, ln, name, old, new in out:
        k = (p, ln, new)
        if k not in seen:
            seen.add(k)
            uniq.append((p, ln, name, old, new))
    return uniq, crlf


GUARD = os.path.join(ROOT, "tools", "track_guard.sh").replace("\\", "/")
TRACK_SNAP = os.path.join(os.environ.get("TEMP", "."), f"mut_track_{os.getpid()}.txt")


def track_snapshot():
    """lưới tệp-đã-theo-dõi (lệnh Giang 2026-10-16 mục 0e): chụp kho THẬT trước lô"""
    subprocess.run([BASH, GUARD, "snapshot", TRACK_SNAP.replace("\\", "/"), ROOT.replace("\\", "/")], check=True)


def track_verify():
    """sau MỖI đột biến: kho thật không được đổi (mut.py chỉ ghi trong bản sao D:/Grit_mut/wN). Trả (ok, thông báo)"""
    r = subprocess.run([BASH, GUARD, "verify", TRACK_SNAP.replace("\\", "/"), ROOT.replace("\\", "/")],
                       capture_output=True, text=True, encoding="utf-8", errors="replace")
    return r.returncode == 0, r.stdout.strip()


def mid(path, ln, new):
    return hashlib.sha1(f"{path}:{ln}:{new}".encode("utf-8")).hexdigest()[:12]


def verdict(code, out):
    """Phán quyết từ mã thoát + đầu ra của lệnh test. Không biên dịch được, hoặc CHÍNH lệnh test bị giết (hết bộ nhớ…) ⇒ `invalid`, không tính là bị bắt."""
    if code == 0:
        return "survived"
    if "test result: FAILED" in out:
        return "killed"
    if code < 0 or code in (137, 143) or re.search(r"(?m)^error\[|could not compile", out):
        return "invalid"
    # `cargo test --no-fail-fast` kết thúc bằng `error: 4 targets failed:`: test đã chạy và đỏ, không phải lỗi biên dịch
    if re.search(r"(?m)^error: (\d+ targets? failed|test failed)", out):
        return "killed"
    if re.search(r"(?m)^error:", out) and "panicked" not in out:
        return "invalid"
    return "killed"


class Worker:
    def __init__(self, n):
        self.n = n
        self.dir = f"{WORK}/w{n}"
        self.lock = threading.Lock()

    def prepare(self):
        os.makedirs(self.dir, exist_ok=True)
        for item in ("Cargo.toml", "Cargo.lock"):
            shutil.copy(os.path.join(ROOT, item), self.dir)
        for d in ("crates", "tests", "lib", "docs", "examples", "runtime", "tools", "apps", "capstone", "editors"):  # có test đọc ba thư mục cuối (rig in_repo, lsp vscode_manifest)
            src, dst = os.path.join(ROOT, d), os.path.join(self.dir, d)
            if os.path.isdir(src):
                shutil.rmtree(dst, ignore_errors=True)
                shutil.copytree(src, dst, ignore=shutil.ignore_patterns("target", "fuzz", "mutants.out"))
        os.makedirs(f"{self.dir}/tmp", exist_ok=True)
        if os.environ.get("GRIT_MUT_NO_OPT") == "1":
            # bản sao làm việc biên dịch gt-oblig ở opt-level 0 (nhanh hơn nhiều; chỉ dùng với bộ test nhỏ, KHÔNG với vét cạn/oracle)
            cp = os.path.join(self.dir, "Cargo.toml")
            with open(cp, encoding="utf-8", newline="") as f:
                t = f.read()
            t = t.replace("opt-level = 2", "opt-level = 0")
            with open(cp, "w", encoding="utf-8", newline="") as f:
                f.write(t)
        for root, _, files in os.walk(f"{self.dir}/crates"):
            for fn in files:
                if fn.endswith(".rs"):
                    os.utime(os.path.join(root, fn), None)

    def tmp_dir(self):
        """TEMP/TMP của bản sao: kiểu Windows (dấu \\) trên nt, đường dẫn POSIX nguyên trên Linux."""
        p = f"{self.dir}/tmp"
        return p.replace("/", "\\") if os.name == "nt" else p

    def env(self):
        e = dict(os.environ)
        e.update(
            CARGO_TARGET_DIR=f"{self.dir}/target",
            TEMP=self.tmp_dir(),
            TMP=self.tmp_dir(),
            CARGO_INCREMENTAL="1",
            CARGO_PROFILE_DEV_DEBUG="0",
            CARGO_BUILD_JOBS="2",
            GT_ORACLE_PROGRAMS=os.environ.get("GT_ORACLE_PROGRAMS", "3000"),
            PYTHONIOENCODING="utf-8",
        )
        return e

    def run_tests(self, timeout=None):
        for attempt in range(4):
            proc = subprocess.Popen(TEST_CMD, cwd=self.dir, env=self.env(), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                    text=True, encoding="utf-8", errors="replace", start_new_session=(os.name != "nt"))
            try:
                so, se = proc.communicate(timeout=timeout or TIMEOUT)
            except subprocess.TimeoutExpired:
                # treo = bị bắt; giết CẢ CÂY (tệp thực thi test mồ côi vẫn chạy và khoá `target/`)
                if os.name == "nt":
                    subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)], capture_output=True)
                else:
                    # POSIX: tiến trình test chạy trong nhóm riêng (start_new_session) ⇒ giết cả nhóm
                    import signal
                    try:
                        os.killpg(proc.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                so, se = proc.communicate()
                return "killed", "timeout", proc.returncode, (so + se)[-400:]
            out = so + se

            if re.search(r"LNK1104|LNK1108|os error 1455|os error 32\b", out):
                continue
            v = verdict(proc.returncode, out)
            return v, out[-300:] if v == "invalid" else "", proc.returncode, out[-400:]
        return "invalid", "liên kết lỗi 4 lần", proc.returncode, out[-400:]

    def apply(self, path, ln, new, crlf):
        rel = os.path.relpath(path, ROOT)
        target = os.path.join(self.dir, rel)
        with open(target, encoding="utf-8", newline="") as f:
            orig = f.read()
        lines = orig.replace("\r\n", "\n").split("\n")
        lines[ln] = new
        mutated = "\n".join(lines)
        if crlf:
            mutated = mutated.replace("\n", "\r\n")
        with open(target, "w", encoding="utf-8", newline="") as f:
            f.write(mutated)
        return target, orig

    def evaluate(self, m, crlf):
        path, ln, name, old, new = m
        with self.lock:
            target, orig = self.apply(path, ln, new, crlf)
            try:
                status, note, exit_code, tail = self.run_tests()
            finally:
                with open(target, "w", encoding="utf-8", newline="") as f:
                    f.write(orig)
                os.utime(target, None)  # mtime MỚI để cargo biên dịch lại bản gốc (tránh artifact cũ của đột biến)
        return {"id": mid(path, ln, new), "file": os.path.relpath(path, ROOT).replace("\\", "/"), "line": ln + 1,
                "rule": name, "old": old.strip(), "new": new.strip(), "status": status, "note": note, "source": "tự động",
                "exit_code": exit_code, "tail": tail}


def cmd_list(args):
    n = 0
    for p in args.files:
        ms, _ = gen_file(p)
        for _, ln, name, old, new in ms:
            print(f"{os.path.relpath(p, ROOT)}:{ln + 1}: [{name}] {old.strip()}  ⇒  {new.strip()}")
            n += 1
    print(f"-- {n} đột biến")


def load_done(path):
    """id các đột biến đã có dòng trong tệp kết quả (bỏ qua dòng hỏng/dở do bị ngắt giữa chừng)."""
    done = set()
    if os.path.exists(path):
        with open(path, encoding="utf-8") as f:
            for ln in f:
                if not ln.strip():
                    continue
                try:
                    done.add(json.loads(ln)["id"])
                except (ValueError, KeyError):
                    pass
    return done


def cmd_run(args):
    # tệp kết quả đã có dòng mà không nói --resume ⇒ từ chối (tránh vô tình trộn hai lô); --resume ⇒ bỏ qua đột biến đã có dòng
    if not args.resume and os.path.exists(args.out) and os.path.getsize(args.out) > 0:
        sys.exit(f"{args.out} đã có kết quả: dùng --resume để chạy tiếp (bỏ qua đột biến đã có dòng) hoặc xoá tệp.")
    if os.path.exists(args.out) and os.path.getsize(args.out) > 0:
        with open(args.out, "rb") as f:
            f.seek(-1, os.SEEK_END)
            torn = f.read(1) != b"\n"
        if torn:  # phiên trước bị ngắt giữa lúc ghi một dòng: kết thúc dòng dở để dòng mới không dính vào nó
            with open(args.out, "a", encoding="utf-8", newline="") as f:
                f.write("\n")
    done = load_done(args.out)
    only = None
    if args.only_survivors:
        # khoá theo (tệp, văn bản đã đột biến): số dòng/ID đổi khi mã nguồn dịch chuyển
        only = {(r["file"], r["new"]) for r in map(json.loads, open(args.only_survivors, encoding="utf-8"))
                if r["status"] == "survived"}
    todo = []
    for p in args.files:
        ms, crlf = gen_file(p)
        for m in ms:
            i = mid(m[0], m[1], m[4])
            key = (os.path.relpath(m[0], ROOT).replace("\\", "/"), m[4].strip())
            lines_env = os.environ.get("GRIT_MUT_LINES")  # vd: prover.rs:226,env.rs:88 (chỉ các dòng này)
            if lines_env and f"{os.path.basename(m[0])}:{m[1] + 1}" not in lines_env.split(","):
                continue
            if i not in done and (only is None or key in only):
                todo.append((m, crlf))
    if args.limit:
        todo = todo[: args.limit]
    print(f"{len(todo)} đột biến cần chạy ({len(done)} đã có kết quả)", flush=True)
    track_snapshot()
    workers = [Worker(i) for i in range(args.workers)]
    for w in workers:
        w.prepare()
    # BASELINE: bộ test phải XANH trên mã chưa đột biến, nếu không mọi đột biến đều "bị bắt" một cách giả tạo
    with cf.ThreadPoolExecutor(max_workers=len(workers)) as ex:
        base = list(ex.map(lambda w: w.run_tests(timeout=3600), workers))
    for w, (st, note, _, _) in zip(workers, base):
        if st != "survived":
            sys.exit(f"BASELINE ĐỎ ở worker {w.n} ({st}): {note} — không chạy đột biến.")
    print("baseline xanh ở mọi worker", flush=True)
    deadline = (time.time() + args.max_seconds) if args.max_seconds else None  # tính SAU baseline
    q = list(reversed(todo))
    qlock = threading.Lock()
    wlock = threading.Lock()
    counts = {"killed": 0, "survived": 0, "invalid": 0}

    def loop(w):
        while True:
            with qlock:
                if not q:
                    return
                if deadline and time.time() > deadline:
                    q.clear()  # hết thời gian lô: dừng SẠCH giữa hai đột biến (kết quả đã ghi; chạy tiếp bằng --resume)
                    print("hết --max-seconds: dừng lô; chạy lại với --resume", flush=True)
                    return
                m, crlf = q.pop()
            res = w.evaluate(m, crlf)
            ok, msg = track_verify()
            if not ok:
                # tệp đã theo dõi của kho THẬT đổi trong lúc chạy đột biến: dừng LỚN TIẾNG, ghi vào kết quả, KHÔNG âm thầm tiếp tục
                res = dict(res, status="invalid", note="TRACK_CHANGED: " + msg[:400])
                with wlock:
                    with open(args.out, "a", encoding="utf-8") as f:
                        f.write(json.dumps(res, ensure_ascii=False) + chr(10))
                print("!!!!! " + msg, flush=True)
                os._exit(3)
            with wlock:
                counts[res["status"]] += 1
                with open(args.out, "a", encoding="utf-8") as f:
                    f.write(json.dumps(res, ensure_ascii=False) + "\n")
                print(f"[{sum(counts.values())}/{len(todo)}] {res['status']:8} {res['file']}:{res['line']} {res['rule']}", flush=True)

    with cf.ThreadPoolExecutor(max_workers=len(workers)) as ex:
        list(ex.map(loop, workers))
    print(counts)


def cmd_report(args):
    rows = [json.loads(ln) for ln in open(args.file, encoding="utf-8") if ln.strip()]
    c = {}
    for r in rows:
        c[r["status"]] = c.get(r["status"], 0) + 1
    print("tổng:", len(rows), c)
    for r in rows:
        if r["status"] == "survived":
            print(f"SỐNG SÓT {r['file']}:{r['line']} [{r['rule']}] {r['old']}  ⇒  {r['new']}")


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    a = sub.add_parser("list")
    a.add_argument("files", nargs="+")
    b = sub.add_parser("run")
    b.add_argument("--workers", type=int, default=1)
    b.add_argument("--out", required=True)
    b.add_argument("--limit", type=int, default=0)
    b.add_argument("--resume", action="store_true", help="chạy tiếp: bỏ qua đột biến đã có dòng trong --out (bắt buộc khi --out đã có nội dung)")
    b.add_argument("--max-seconds", type=int, default=0, help="dừng lô sau chừng này giây (kiểm giữa hai đột biến); lô ngắn ≤ ~15 phút, chạy tiếp bằng --resume")
    b.add_argument("--only-survivors", help="chỉ chạy lại các đột biến đang SỐNG SÓT trong tệp .jsonl này (đã sửa mã/test từ lần trước)")
    b.add_argument("files", nargs="+")
    c = sub.add_parser("report")
    c.add_argument("file")
    args = ap.parse_args()
    if args.cmd == "list":
        args.files = [os.path.abspath(f) for f in args.files]
        cmd_list(args)
    elif args.cmd == "run":
        # S2.c (GÓI 3): lô nặng tự từ chối khi preflight FAIL
        rp = os.path.join(os.path.dirname(os.path.abspath(__file__)), "require_preflight.sh")
        if subprocess.run([BASH, rp.replace("\\", "/")], stdin=subprocess.DEVNULL).returncode != 0:
            print("PREFLIGHT FAIL: mut.py run từ chối chạy", file=sys.stderr)
            sys.exit(2)
        args.files = [os.path.abspath(f) for f in args.files]
        cmd_run(args)
    else:
        cmd_report(args)


if __name__ == "__main__":
    main()
