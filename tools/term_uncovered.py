#!/usr/bin/env python3
"""In các dòng ở bộ nhận của gt-term mà bộ test gt-term chưa chạy tới.

Dùng: python3 tools/term_uncovered.py [--all] [--all-tests] [--reuse]
Cần `rustup component add llvm-tools-preview`. Bỏ qua dòng chỉ để bác (`return None;`, `return false;`,
`continue;`, nhánh `=> false`) trừ khi có `--all`. Đo theo dòng: vế điều kiện trong cùng một dòng không hiện.
Dựng vào thư mục riêng (`GRIT_COV_DIR`, mặc định `target/term-cov`), không đụng `target/` thường.
"""
import glob
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.abspath(os.environ.get("GRIT_COV_DIR", os.path.join(ROOT, "target", "term-cov")))
# quá chậm khi đo độ phủ (oracle rộng); `--all-tests` chạy cả chúng
SLOW = ("ghost_wide_oracle", "term_oracle")
REJECTS = re.compile(
    r"^\s*(\}\s*)?(return (None|false|Err\(.*\));|continue;|break;|(_|.*None.*) => (false|None|return (false|None)),?|"
    r"else \{|\}|\{|\)|\],?|false|None)?,?\s*(//.*)?$"
)


def run(cmd, env=None, **kw):
    return subprocess.run(cmd, cwd=ROOT, env=env, check=True, **kw)


def main():
    show_all = "--all" in sys.argv[1:]
    env = dict(os.environ, CARGO_TARGET_DIR=OUT, CARGO_INCREMENTAL="0", CARGO_PROFILE_TEST_DEBUG="0")
    env["RUSTFLAGS"] = (env.get("RUSTFLAGS", "") + " -C instrument-coverage").strip()
    env["LLVM_PROFILE_FILE"] = os.path.join(OUT, "prof", "%p-%m.profraw")
    sysroot = run(["rustc", "--print", "sysroot"], capture_output=True, text=True).stdout.strip()
    host = re.search(r"host: (\S+)", run(["rustc", "-vV"], capture_output=True, text=True).stdout).group(1)
    tools = os.path.join(sysroot, "lib", "rustlib", host, "bin")
    reuse = "--reuse" in sys.argv[1:]  # dùng lại hồ sơ của lần chạy trước, chỉ in lại
    for old in [] if reuse else glob.glob(os.path.join(OUT, "prof", "*.profraw")):
        os.remove(old)
    cargo = ["cargo", "test", "-p", "gt-term", "--locked"]
    built = run(cargo + ["--no-run", "--message-format=json"], env, capture_output=True, text=True).stdout
    bins = []
    for line in built.splitlines():
        msg = json.loads(line)
        if msg.get("reason") == "compiler-artifact" and msg.get("executable") and msg["profile"]["test"]:
            name = msg["target"]["name"]
            if name not in SLOW or "--all-tests" in sys.argv[1:]:
                bins.append(msg["executable"])
    crate = os.path.join(ROOT, "crates", "gt-term")
    for i, exe in enumerate([] if reuse else bins):
        print(f"[{i + 1}/{len(bins)}] {os.path.basename(exe)}", file=sys.stderr, flush=True)
        subprocess.run([exe, "--test-threads=2", "-q"], cwd=crate, env=env, check=True, stdout=subprocess.DEVNULL)
    data = os.path.join(OUT, "term.profdata")
    run([os.path.join(tools, "llvm-profdata"), "merge", "-sparse", "-o", data]
        + glob.glob(os.path.join(OUT, "prof", "*.profraw")))
    objects = [bins[0]] + [a for b in bins[1:] for a in ("-object", b)]
    lcov = run([os.path.join(tools, "llvm-cov"), "export", "-format=lcov", "-instr-profile", data] + objects,
               env, capture_output=True, text=True).stdout
    src = os.path.join(ROOT, "crates", "gt-term", "src") + os.sep
    path, missed = None, {}
    for line in lcov.splitlines():
        if line.startswith("SF:"):
            p = os.path.normpath(line[3:])
            path = p if p.startswith(src) else None
        elif path and line.startswith("DA:"):
            number, hits = line[3:].split(",")[:2]
            if hits == "0":
                missed.setdefault(path, []).append(int(number))
    total = 0
    for path in sorted(missed):
        text = open(path, encoding="utf-8").read().split("\n")
        # khối `#[cfg(test)]` ở cuối tệp không phải bộ nhận
        end = next((i for i, t in enumerate(text) if t.strip() == "#[cfg(test)]"), len(text))
        lines = [n for n in missed[path] if n <= end and (show_all or not REJECTS.match(text[n - 1]))]
        for n in lines:
            print(f"{os.path.relpath(path, ROOT)}:{n}: {text[n - 1].strip()}")
        total += len(lines)
    print(f"{total} dòng chưa chạm", file=sys.stderr)


if __name__ == "__main__":
    main()
