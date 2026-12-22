"""Đảo thứ tự các khối impl hoàn chỉnh ở cột đầu trong corpus."""
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile


def reverse_impls(source):
    blocks = []
    for start in re.finditer(r"^⊐", source, re.M):
        depth = 0
        for token in re.finditer(r'//[^\n]*|"(?:\\.|[^"\\])*"|[{}]', source[start.start():]):
            if token.group() == "{":
                depth += 1
            elif token.group() == "}":
                depth -= 1
                if depth == 0:
                    blocks.append((start.start(), start.start() + token.end()))
                    break
    if len(blocks) >= 2:
        chunks = [source[a:b] for a, b in blocks]
        for (a, b), chunk in zip(reversed(blocks), chunks):
            source = source[:a] + chunk + source[b:]
        return source


def verdict(gritc, path):
    def invoke(command):
        proc = subprocess.run([gritc, command, "--json", "--backend=interpreter", path], capture_output=True, timeout=20)
        if proc.returncode not in (0, 1, 70):
            raise RuntimeError((path, proc.returncode, proc.stdout, proc.stderr))
        return proc.returncode, json.loads(proc.stdout)

    status, report = invoke("check")
    codes = sorted(d["code"] for d in report["diagnostics"])
    if status or not re.search(r"ƒ\s+main\s*\(", path.read_text(encoding="utf8")):
        return status, codes, None
    rc, report = invoke("run")
    return status, codes, (rc, report["run"])


def main(gritc):
    pairs = runs = errors = 0
    with tempfile.TemporaryDirectory() as directory:
        for case in sorted(Path("tests").glob("*/*.gt")):
            source = case.read_text(encoding="utf8", errors="replace")
            other = reverse_impls(source)
            if other is None:
                continue
            path = Path(directory) / case.name
            path.write_text(source, encoding="utf8")
            before = verdict(gritc, path)
            path.write_text(other, encoding="utf8")
            after = verdict(gritc, path)
            pairs += 1
            runs += before[2] is not None
            if before != after:
                print(case, before, after)
                errors += 1
    print(pairs, "pairs,", runs, "run pairs,", errors, "differences")
    return int(errors > 0 or runs == 0)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
