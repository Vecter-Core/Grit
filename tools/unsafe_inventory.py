#!/usr/bin/env python3
"""Kiểm kê `unsafe` TỰ ĐỘNG (UNSAFE-01, GÓI 3 S2.a).

Dùng: python tools/unsafe_inventory.py [--write] [thư_mục_gốc]
- Đếm mỗi token từ khoá unsafe trong src, build.rs và gốc lib/bin khai trong Cargo.toml
  (bỏ qua chú thích, chuỗi, thư mục tests/fuzz/target).
- So với `docs/unsafe_baseline.json` {"allowed_crates": [...], "files": {đường dẫn: số}}. LỖI nếu: một tệp có SỐ LƯỢNG VƯỢT baseline (kể cả tệp mới);
  hoặc một crate KHÔNG nằm trong allowed_crates mà không cấm unsafe tại mọi gốc (`#![forbid(unsafe_code)]` hoặc `[lints] workspace = true` với workspace `unsafe_code = "forbid"`).
- `--write` ghi baseline từ trạng thái hiện tại (chỉ dùng sau khi ĐỌC từng chỗ unsafe mới và ghi lý do ở docs/KNOWN_LIMITATIONS hoặc chú thích SAFETY).
Đây là kiểm kê chữ nghĩa (không phải phân tích an toàn): không chứng minh các chỗ unsafe đúng.
"""
from __future__ import annotations

import json
import os
import re
import sys
import tomllib
from pathlib import Path

BASELINE = os.path.join("docs", "unsafe_baseline.json")
RAW = re.compile(r'[bc]?r(#*)"')
CHAR = re.compile(r"b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^\\'])'")


def tokens(text):
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c.isspace():
            i += 1
        elif text.startswith("//", i):
            end = text.find("\n", i)
            i = n if end < 0 else end
        elif text.startswith("/*", i):
            depth, i = 1, i + 2
            while depth:
                if i >= n:
                    raise ValueError("EOF trong chú thích")
                if text.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif text.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    i += 1
        elif m := RAW.match(text, i):
            end = '"' + m[1]
            j = text.find(end, m.end())
            if j < 0:
                raise ValueError("EOF trong chuỗi raw")
            i = j + len(end)
            yield '""'
        elif text.startswith(('"', 'b"', 'c"'), i):
            i += 1 if c == '"' else 2
            while i < n and text[i] != '"':
                i += 2 if text[i] == "\\" else 1
            if i >= n:
                raise ValueError("EOF trong chuỗi")
            i += 1
            yield '""'
        elif m := CHAR.match(text, i):
            i = m.end()
            yield "''"
        elif text.startswith("b'", i) or (c == "'" and not text[i+1:i+2].isidentifier()):
            raise ValueError("literal ký tự chưa đóng")
        elif c.isidentifier() or c == "'":
            start = i
            if c == "'":
                i += 1  # lifetime
            if text.startswith("r#", i) and text[i+2:i+3].isidentifier():
                i += 2
            i += 1
            while i < n and ("a" + text[i]).isidentifier():
                i += 1
            yield text[start:i]
        else:
            yield c
            i += 1


def read_tokens(path):
    try:
        return list(tokens(Path(path).read_text(encoding="utf-8-sig")))
    except ValueError as exc:
        raise ValueError(f"{path}: {exc}") from exc


def count_file(path: str) -> int:
    return read_tokens(path).count("unsafe")


def forbidden(ts):
    # Chỉ duyệt chuỗi thuộc tính trong ở đầu crate, bỏ qua nhóm lồng.
    i = 0
    while ts[i:i+3] == ["#", "!", "["]:
        start = i + 3
        i = start
        depth = 1
        while depth and i < len(ts):
            depth += (ts[i] == "[") - (ts[i] == "]")
            i += 1
        if depth:
            return False
        attr = ts[start:i-1]
        if attr[:2] == ["forbid", "("] and attr[-1] == ")":
            arg = []
            for token in [*attr[2:-1], ","]:
                if token == "," and depth == 0:
                    if arg == ["unsafe_code"]:
                        return True
                    arg = []
                else:
                    depth += (token in ("(", "[", "{")) - (token in (")", "]", "}"))
                    arg.append(token)
    return False


def manifest(path):
    return tomllib.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}


def rust_files(src_dir: str):
    for base, dirs, files in os.walk(src_dir):
        dirs[:] = [d for d in dirs if d not in ("tests", "fuzz", "target", "benches")]
        for n in files:
            if n.endswith(".rs"):
                yield os.path.join(base, n)


def scan(root: str) -> tuple[dict[str, int], list[str]]:
    """Trả ({tệp: số unsafe} chỉ tệp có > 0, danh sách crate thiếu cấm unsafe)."""
    counts: dict[str, int] = {}
    unforbidden: list[str] = []
    crates_dir = os.path.join(root, "crates")
    dirs = []
    if os.path.isdir(crates_dir):
        dirs += [os.path.join(crates_dir, c) for c in sorted(os.listdir(crates_dir)) if os.path.isdir(os.path.join(crates_dir, c))]
    rt = os.path.join(root, "runtime", "gt-rt")
    if os.path.isdir(rt):
        dirs.append(rt)
    workspace = manifest(Path(root) / "Cargo.toml").get("workspace", {})
    ws_forbid = workspace.get("lints", {}).get("rust", {}).get("unsafe_code") == "forbid"
    for c in dirs:
        rel_c = os.path.relpath(c, root).replace("\\", "/")
        crate = Path(c)
        src = crate / "src"
        cfg = manifest(crate / "Cargo.toml")
        roots = {p for p in (src / "lib.rs", src / "main.rs") if p.is_file()}
        roots.update((src / "bin").glob("*.rs"))
        roots.update((src / "bin").glob("*/main.rs"))
        for target in [cfg.get("lib", {}), *cfg.get("bin", [])]:
            if "path" in target:
                roots.add(crate / target["path"])
        files = roots.union(map(Path, rust_files(src)))
        if (crate / "build.rs").is_file():
            files.add(crate / "build.rs")
        attr = bool(roots)
        for path in sorted(files):
            ts = read_tokens(path)
            if path in roots and not forbidden(ts):
                attr = False
            if n := ts.count("unsafe"):
                counts[os.path.relpath(path, root).replace("\\", "/")] = n
        ws_lints = ws_forbid and cfg.get("lints", {}).get("workspace") is True
        if not (ws_lints or attr):
            unforbidden.append(rel_c)
    return counts, unforbidden


def check(root: str) -> list[str]:
    bp = os.path.join(root, BASELINE)
    base = json.load(open(bp, encoding="utf-8")) if os.path.isfile(bp) else {"allowed_crates": [], "files": {}}
    allowed = set(base.get("allowed_crates", []))
    files = base.get("files", {})
    counts, unforbidden = scan(root)
    problems = []
    for f, n in sorted(counts.items()):
        b = files.get(f, 0)
        if n > b:
            problems.append(f"{f}: {n} chỗ unsafe > baseline {b} (đọc chỗ mới, ghi lý do/SAFETY rồi `--write`)")
    for c in unforbidden:
        name = c.split("/")[-1]
        if name not in allowed and c not in allowed:
            problems.append(f"{c}: crate không cấm unsafe (thiếu forbid(unsafe_code) / [lints] workspace) và không nằm trong allowed_crates")
    return problems


def main(argv: list[str]) -> int:
    write = "--write" in argv
    rest = [a for a in argv if not a.startswith("--")]
    root = os.path.abspath(rest[0]) if rest else os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    if write:
        counts, unforbidden = scan(root)
        allowed = sorted({c.split("/")[-1] for c in unforbidden})
        os.makedirs(os.path.join(root, "docs"), exist_ok=True)
        with open(os.path.join(root, BASELINE), "w", encoding="utf-8", newline="\n") as f:
            json.dump({"allowed_crates": allowed, "files": dict(sorted(counts.items()))}, f, ensure_ascii=False, indent=2)
            f.write("\n")
        print(f"UNSAFE_BASELINE_WRITTEN {len(counts)} tệp, crate được phép: {allowed}")
        return 0
    problems = check(root)
    if problems:
        print("UNSAFE_INVENTORY_RED")
        for p in problems:
            print("  " + p)
        return 1
    counts, _ = scan(root)
    print(f"UNSAFE_INVENTORY_OK {sum(counts.values())} chỗ trong {len(counts)} tệp")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except (ValueError, OSError) as exc:
        sys.exit(f"UNSAFE_INVENTORY_RED {exc}")
