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
        proc = subprocess.run([gritc, command, "--json", *(["--backend=interpreter"] if command == "run" else []), path], capture_output=True, timeout=20)
        if proc.returncode not in (0, 1, 70):
            raise RuntimeError((path, proc.returncode, proc.stdout, proc.stderr))
        return proc.returncode, json.loads(proc.stdout)

    status, report = invoke("check")
    codes = sorted(d["code"] for d in report["diagnostics"])
    if status or not re.search(r"ƒ\s+main\s*\(", path.read_text(encoding="utf8")):
        return status, codes, None
    rc, report = invoke("run")
    return status, codes, (rc, report["run"])



def generated():
    for ty, value in [("str", '"hi"'), ("[i32]", "s")]:
        prefix = "" if ty == "str" else "a: [i32; 1] ≔ [1]; s: &[i32] ≔ &a;"
        yield "E0301", f"ƒ take(f: ƒ() → {ty} ! ∅) ! ∅ {{ }}"
        for field in ["T", "(i32, T)", "[T; 2]", "Option<T>"]:
            yield "E0301", f"""▢ Boxed<T> {{ payload: {field} }}
ƒ mk<T>(x: &T) → Option<Boxed<T>> ! ∅ {{ Option::None }}
ƒ main() → i32 ! ∅ {{ {prefix} z ≔ mk({value}); 1 }}"""
    for name in ["U", "V"]:
        yield "E0311", f"""⊏ A {{ ƒ a(&self) → i32 ! ∅; }}
▢ S<T> {{ v: T }}
⊐ <T, {name}> A for S<T> {{ ƒ a(&self) → i32 ! ∅ {{ 1 }} }}"""
    for body in ["Loop", "(i32, Loop)", "Option<Loop>"]:
        yield "E0301", f"≡ Loop ≔ {body};"


def main(gritc):
    pairs = runs = errors = 0
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "probe.gt"
        for count, (code, source) in enumerate(generated(), 1):
            path.write_text(source, encoding="utf8")
            status, codes, _ = verdict(gritc, path)
            if status != 1 or set(codes) != {code}:
                errors += 1
                print(count, code, status, codes)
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
    print(count, "generated,", pairs, "pairs,", runs, "run pairs,", errors, "differences")
    return int(errors > 0 or runs < 12 or pairs < 29 or count < 15)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
