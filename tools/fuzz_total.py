#!/usr/bin/env python3
"""Tổng fuzz TÍCH LUỸ từ docs/FUZZ_LOG.jsonl (ADR-037). Dùng: python tools/fuzz_total.py [--json]
Chỉ tính các dòng status=ok (phiên chạy hết giờ, không lỗi) và status=historical (số liệu cũ ghi tay từ HISTORY.md, gắn nhãn riêng).
Phiên `fail` KHÔNG được tính vào giờ nhưng được báo (và phải được điều tra); `skipped_busy` chỉ đếm số lần bỏ qua."""
import hashlib, json, os, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOG = os.environ.get("FUZZ_LOG_PATH") or os.path.join(ROOT, "docs", "FUZZ_LOG.jsonl")  # FUZZ_LOG_PATH: chỉ để test độc lập với nhật ký thật
TARGET_HOURS = 24.0  # GRIT_PLAN §7 #2 (sửa bởi ADR-037): mỗi loại (lexer, parser)


# V4-34: phụ thuộc thường không optional, kiểm bằng test_fuzz_sources.py.
DRIVER_SOURCES = [
    "crates/gt-ast/src",
    "crates/gt-borrowck/src",
    "crates/gt-conc/src",
    "crates/gt-dataflow/src",
    "crates/gt-diag/src",
    "crates/gt-driver/src",
    "crates/gt-effects/src",
    "crates/gt-fmt/src",
    "crates/gt-invcheck/src",
    "crates/gt-kernel/src",
    "crates/gt-lexer/src",
    "crates/gt-mir/src",
    "crates/gt-oblig/src",
    "crates/gt-parser/src",
    "crates/gt-rank/src",
    "crates/gt-resolve/src",
    "crates/gt-secrets/src",
    "crates/gt-span/src",
    "crates/gt-stack/src",
    "crates/gt-term/src",
    "crates/gt-types/src",
]

SRC_DIRS = {
    "lex": ["crates/gt-lexer/src", "crates/gt-lexer/fuzz/fuzz_targets"],
    "check": [*DRIVER_SOURCES, "crates/gt-driver/fuzz/fuzz_targets/check.rs"],
    "lsp": [*DRIVER_SOURCES, "crates/gt-driver/fuzz/fuzz_targets/lsp_frame.rs"],
    "parse": ["crates/gt-parser/src", "crates/gt-parser/fuzz/fuzz_targets", "crates/gt-lexer/src", "crates/gt-ast/src", "crates/gt-span/src", "crates/gt-diag/src"],
}


def current_hash(target):
    """Băm NGUỒN hiện tại (cùng công thức `tools/fuzz_session.sh`: sha1 của `git ls-files -s <thư mục>` , 12 ký tự đầu)."""
    out = subprocess.run(["git", "ls-files", "-s", *SRC_DIRS[target]], cwd=ROOT, capture_output=True).stdout
    return hashlib.sha1(out).hexdigest()[:12]


def seconds_on_hash_by_source(target, h, path=LOG):
    """Như `seconds_on_hash` nhưng tách theo nguồn (`source`; dòng không có trường này = "windows"). Trả dict nguồn -> giây ĐỒNG HỒ."""
    t = {}
    if os.path.exists(path):
        for ln in open(path, encoding="utf-8"):
            ln = ln.strip()
            if ln.startswith("{"):
                d = json.loads(ln)
                if d.get("target") == target and d.get("status") == "ok" and d.get("src") == h:
                    k = d.get("source", "windows")
                    t[k] = t.get(k, 0) + d["seconds"]
    return t


def seconds_on_hash(target, h, path=LOG):
    """Tổng giây phiên `ok` của `target` có `src == h` (dòng cũ không có `src` KHÔNG được tính)."""
    t = 0
    if os.path.exists(path):
        for ln in open(path, encoding="utf-8"):
            ln = ln.strip()
            if ln.startswith("{"):
                d = json.loads(ln)
                if d.get("target") == target and d.get("status") == "ok" and d.get("src") == h:
                    t += d["seconds"]
    return t


def totals(path=LOG):
    t = {}
    if not os.path.exists(path):
        return t
    for ln in open(path, encoding="utf-8"):
        ln = ln.strip()
        if not ln.startswith("{"):
            continue
        d = json.loads(ln)
        k = t.setdefault(d["target"], {"seconds": 0, "runs": 0, "sessions": 0, "historical_seconds": 0, "fail": 0, "skipped_busy": 0})
        s = d.get("status")
        if s == "ok":
            k["seconds"] += d["seconds"]
            k["runs"] += d["runs"]
            k["sessions"] += 1
        elif s == "historical":
            k["seconds"] += d["seconds"]
            k["historical_seconds"] += d["seconds"]
            k["runs"] += d["runs"]
            k["sessions"] += d.get("sessions", 1)
        elif s == "fail":
            k["fail"] += 1
        elif s == "skipped_busy":
            k["skipped_busy"] += 1
    return t


def hashed_files(target):
    """Danh sách tệp (đường dẫn trong chỉ mục git) mà băm nguồn của `target` bao phủ: đổi bất kỳ tệp nào ⇒ băm đổi ⇒ giờ cũ KHÔNG còn tính."""
    out = subprocess.run(["git", "ls-files", *SRC_DIRS[target]], cwd=ROOT, capture_output=True, text=True, encoding="utf-8").stdout
    return [x for x in out.splitlines() if x]


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    if sys.argv[1:2] == ["--src-dirs"]:
        if len(sys.argv) != 3 or sys.argv[2] not in SRC_DIRS:
            sys.exit("--src-dirs <lex|parse|check|lsp>")
        print(*SRC_DIRS[sys.argv[2]])
        return
    if "--kind-done" in sys.argv:
        k = sys.argv[sys.argv.index("--kind-done") + 1]
        sys.exit(0 if seconds_on_hash(k, current_hash(k)) >= TARGET_HOURS * 3600 else 1)
    if "--hash" in sys.argv:
        print(current_hash(sys.argv[sys.argv.index("--hash") + 1]))
        return
    if "--list-files" in sys.argv:
        for target in ("lex", "parse"):
            print(f"{target}: {len(hashed_files(target))} tệp được băm (băm {current_hash(target)}):")
            for f in hashed_files(target):
                print("  " + f)
        return
    if "--done-on-current-hash" in sys.argv:
        ok = all(seconds_on_hash(k, current_hash(k)) >= TARGET_HOURS * 3600 for k in ("lex", "parse"))
        sys.exit(0 if ok else 1)
    t = totals()
    if "--json" in sys.argv:
        print(json.dumps(t, sort_keys=True))
        return
    for target in ("lex", "parse"):
        k = t.get(target, {"seconds": 0, "runs": 0, "sessions": 0, "historical_seconds": 0, "fail": 0, "skipped_busy": 0})
        h = k["seconds"] / 3600
        print(
            f"{target}: {h:.2f} giờ tích luỹ / {TARGET_HOURS:.0f} giờ ({100 * h / TARGET_HOURS:.1f}%), {k['sessions']} phiên "
            f"(trong đó {k['historical_seconds'] / 3600:.2f} giờ là số liệu cũ ghi tay), {k['runs']} lượt, phiên lỗi {k['fail']}, bỏ qua do máy bận {k['skipped_busy']}"
        )
    if "lsp" in t:
        k = t["lsp"]
        print(f"lsp: {k['seconds'] / 3600:.2f} giờ tích luỹ, {k['sessions']} phiên, {k['runs']} lượt, phiên lỗi {k['fail']} (Q-LSP6: KHÔNG tính vào 24 giờ của #2); trên băm hiện tại {current_hash('lsp')}: {seconds_on_hash('lsp', current_hash('lsp')) / 3600:.2f} giờ")
    for target in ("lex", "parse"):
        h = current_hash(target)
        by = seconds_on_hash_by_source(target, h)
        print(f"  {target}: theo nguồn trên băm {h}: " + (", ".join(f"{k} {v / 3600:.2f} giờ" for k, v in sorted(by.items())) or "chưa có") + " (đồng hồ treo tường)")
        print(f"  {target}: GIỜ TRÊN BĂM HIỆN TẠI {h}: {seconds_on_hash(target, h) / 3600:.2f} giờ / {TARGET_HOURS:.0f}  ({len(hashed_files(target))} tệp được băm; `python tools/fuzz_total.py --list-files` để xem)")


if __name__ == "__main__":
    main()
