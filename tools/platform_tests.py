#!/usr/bin/env python3
"""GÓI 5 S2.a: kiểm kê test CHỈ-MỘT-NỀN và test bị #[ignore]. Quét tĩnh các hàm #[test] có thuộc tính cfg(windows|unix|target_os|not(windows|unix)) hoặc #[ignore] ngay phía trên.
Mỗi mục PHẢI có trong docs/PLATFORM_TESTS.md (dòng bảng bắt đầu bằng `| `path::hàm` |`) và ngược lại; #[ignore] PHẢI có lý do (`#[ignore = "..."]`).
Dùng: python tools/platform_tests.py [--list]   (thoát 1 nếu lệch)."""
import os
import re
import sys
from collections import Counter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DOC = os.path.join(ROOT, "docs", "PLATFORM_TESTS.md")
CFG = re.compile(r"#\[cfg(?:_attr)?\(.*\b(?:windows|unix|target_os|target_family)\b")
IGN = re.compile(r"#\[ignore(?P<rest>[^\]]*)\]")
OFF = re.compile(r'#!?\[cfg\(feature = "(?!llvm")')  # cờ không bật mặc định ⇒ `--list` không có test này
FN = re.compile(r"\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)")


def scan(root=ROOT):
    found, bad = {}, []
    for base in ("crates", "runtime", "tools"):
        for dp, dn, fs in os.walk(os.path.join(root, base)):
            dn[:] = [d for d in dn if d not in ("target", ".git")]
            for fn in fs:
                if not fn.endswith(".rs"):
                    continue
                path = os.path.join(dp, fn)
                rel = os.path.relpath(path, root).replace(os.sep, "/")
                lines = open(path, encoding="utf-8", errors="replace").read().split("\n")
                for i, l in enumerate(lines):
                    m = FN.match(l)
                    if not m:
                        continue
                    attrs = []
                    j = i - 1
                    while j >= 0 and (not lines[j].strip() or lines[j].strip().startswith(("#[", "//"))):
                        attrs.append(lines[j])
                        j -= 1
                    text = "\n".join(attrs)
                    if "#[test]" not in text:
                        continue
                    kinds = []
                    if CFG.search(text):
                        kinds.append("cfg")
                    g = IGN.search(text)
                    if g:
                        kinds.append("ignore")
                        if "=" not in g.group("rest"):
                            bad.append(f"{rel}::{m.group(1)}: #[ignore] KHÔNG có lý do")
                    if kinds:
                        found[f"{rel}::{m.group(1)}"] = "+".join(kinds)
    return found, bad


def unlisted(root=ROOT):
    """Test của workspace thiếu trong hai danh sách `docs/platform_tests_*.list` (CI so khớp tuyệt đối với `cargo test -- --list`).
    Test nằm trong `src/` phải ghi kèm đường dẫn module, vd `env::tests::ten`. Chỉ xét chiều thiếu: test do macro sinh không quét tĩnh được."""
    listed = []
    for name in ("platform_tests_windows.list", "platform_tests_unix_only.list"):
        with open(os.path.join(root, "docs", name), encoding="utf-8") as f:
            listed += f.read().split()
    have = Counter(x.rsplit("::", 1)[-1] for x in listed)
    pathed = {x.rsplit("::", 1)[-1] for x in listed if "::" in x}
    need, bad = Counter(), []
    for dp, dn, fs in os.walk(os.path.join(root, "crates")):
        dn[:] = [d for d in dn if d not in ("target", "fuzz")]
        for fn in fs:
            if not fn.endswith(".rs"):
                continue
            path = os.path.join(dp, fn)
            rel = os.path.relpath(path, root).replace(os.sep, "/")
            lines = open(path, encoding="utf-8", errors="replace").read().split("\n")
            if any(l.startswith("#![") and OFF.match(l) for l in lines):
                continue
            for i, l in enumerate(lines):
                m = FN.match(l)
                j = i - 1
                while j >= 0 and (not lines[j].strip() or lines[j].strip().startswith(("#[", "//"))):
                    j -= 1
                attrs = [x.strip() for x in lines[j + 1:i]]
                if not m or "#[test]" not in attrs or any(OFF.match(x) for x in attrs):
                    continue
                name = m.group(1)
                need[name] += 1
                if rel.split("/")[2] == "src" and name not in pathed:
                    bad.append(f"{rel}::{name}: danh sách phải ghi kèm đường dẫn module")
    bad += [f"{n}: có {c} test trong mã, {have[n]} dòng trong danh sách" for n, c in sorted(need.items()) if have[n] < c]
    return bad


def documented():
    out = set()
    if os.path.isfile(DOC):
        for l in open(DOC, encoding="utf-8"):
            m = re.match(r"\|\s*`([^`|]+::\w+)`\s*\|", l)
            if m:
                out.add(m.group(1))
    return out


def main():
    found, bad = scan()
    doc = documented()
    if "--list" in sys.argv:
        for k, v in sorted(found.items()):
            print(f"{k}\t{v}")
        return 0
    errs = list(bad) + unlisted()
    errs += [f"chưa ghi trong docs/PLATFORM_TESTS.md: {k}" for k in sorted(set(found) - doc)]
    errs += [f"PLATFORM_TESTS.md ghi nhưng không còn trong mã: {k}" for k in sorted(doc - set(found))]
    if errs:
        print("PLATFORM_TESTS_FAIL")
        print("\n".join(errs))
        return 1
    print(f"PLATFORM_TESTS_OK ({len(found)} test một-nền/ignore đều có lý do và có trong tài liệu)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
