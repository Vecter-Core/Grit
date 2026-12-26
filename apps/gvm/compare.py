"""Run from repo root after building gritc and runtime."""
import sys
import tempfile
from pathlib import Path

from cases import SEED, random_inputs
from reference import interpret

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from check_app import build, run

with tempfile.TemporaryDirectory() as d:
    exe = str(Path(d) / "gvm.exe")
    inputs = list(random_inputs())
    if len(set(inputs)) < 2000:
        raise SystemExit("need 2000 distinct programs")
    for profile in ("dev", "release-o2"):
        build("gvm", profile, exe, sys.argv[1] if len(sys.argv) > 1 else "target/debug/gritc")
        passed = 0
        for i, source in enumerate(inputs):
            (Path(d) / "x").write_bytes(source)
            expected = interpret(source)
            raw = run([exe], d, ["x", "--raw"], d)
            fast = run([exe], d, ["x"], d)
            if not expected == raw == fast:
                raise SystemExit(f"{profile} seed={SEED} i={i} {source!r}\n"
                                 f"python={expected} raw={raw} optimized={fast}")
            passed += expected[0] == 0
        print(f"{profile} seed={SEED} matched={len(inputs)} success={passed} errors={len(inputs)-passed}")
