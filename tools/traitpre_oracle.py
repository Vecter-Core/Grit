"""Sinh các cặp trait/impl có lời gọi hợp lệ theo riêng impl."""
import subprocess
import sys
import tempfile
from pathlib import Path


def generated_pairs():
    for shadow in ("⊐ S { ƒ size(&self) → i32 ! ∅ { 1 } }", ""):
        yield "method", not shadow, f"""⊏ Tr {{ ƒ size(&self) → i32 ! ∅; ƒ f(&self) → i32 ! ∅ ⊳ self.size() > 0; }}
▢ S {{ a: i32 }}
{shadow}
⊐ Tr for S {{ ƒ size(&self) → i32 ! ∅ {{ 0 }} ƒ f(&self) → i32 ! ∅ ⊳ self.size() > 0 {{ 7 }} }}
ƒ main() → i32 ! ∅ {{ s ≔ S {{ a: 1 }}; s.f() }}
"""
    for end, array, op in [(3, "a", "≥"), (2, "a", "≥"), (3, "b", "≥"), (3, "a", ">")]:
        valid = (end, array, op) == (3, "a", "≥")
        yield "quantifier", valid, f"""⊏ Tr {{ ƒ f(&self, a: [i32; 3], b: [i32; 3]) → i32 ! ∅ ⊳ ∀ i ∈ 0..3 : a[i] ≥ 0; }}
▢ S {{ a: i32 }}
⊐ Tr for S {{ ƒ f(&self, a: [i32; 3], b: [i32; 3]) → i32 ! ∅ ⊳ ∀ j ∈ 0..{end} : {array}[j] {op} 0 {{ 1 }} }}
ƒ main() → i32 ! ∅ {{ s ≔ S {{ a: 1 }}; s.f([1,2,3], [1,2,3]) }}
"""
    for ty in ("i64", "i128"):
        yield "cast", ty == "i64", f"""⊏ Tr {{ ƒ f(&self, n: i32) → i32 ! ∅ ⊳ (n as i64) > 0; }}
▢ S {{ a: i32 }}
⊐ Tr for S {{ ƒ f(&self, x: i32) → i32 ! ∅ ⊳ (x as {ty}) > 0 {{ 1 }} }}
ƒ main() → i32 ! ∅ {{ s ≔ S {{ a: 1 }}; s.f(3) }}
"""


def check(gritc):
    count = 0
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "probe.gt"
        for form, valid, source in generated_pairs():
            path.write_text(source, encoding="utf-8")
            run = subprocess.run([gritc, "check", path, "--json"],
                                 capture_output=True, encoding="utf-8")
            log = run.stdout + run.stderr
            if run.returncode != (0 if valid else 1) or (not valid and "E0901" not in log):
                raise SystemExit(f"{form=} {valid=} exit={run.returncode} {log}")
            count += 1
        for kind, left, right in [("⊳", "n", "x"), ("⊲", "result", "result")]:
            for bound in range(3):
                trait = f"{kind} {left} > {bound}"
                for impl, valid in [
                    ("", False),
                    (f"{kind} {right} > {bound + 1}", False),
                    (f"{kind} {right} > {bound}", True),
                ]:
                    path.write_text(f"""⊏ Tr {{ ƒ f(&self, n: i32) → i32 ! ∅ {trait}; }}
▢ S {{ a: i32 }}
⊐ Tr for S {{ ƒ f(&self, x: i32) → i32 ! ∅ {impl} {{ 5 }} }}
ƒ main() → i32 ! ∅ {{ s ≔ S {{ a: 1 }}; s.f(5) }}
""", encoding="utf-8")
                    run = subprocess.run([gritc, "check", path, "--json"],
                                         capture_output=True, encoding="utf-8")
                    log = run.stdout + run.stderr
                    if run.returncode != (0 if valid else 1) or (not valid and "E0901" not in log):
                        raise SystemExit(f"{trait=} {impl=} exit={run.returncode} {log}")
                    count += 1
    print(f"{count} mẫu đạt")


if __name__ == "__main__":
    check(sys.argv[1])
