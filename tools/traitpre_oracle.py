"""Sinh các cặp trait/impl có lời gọi hợp lệ theo riêng impl."""
import subprocess
import sys
import tempfile
from pathlib import Path


def check(gritc):
    count = 0
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "probe.gt"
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
