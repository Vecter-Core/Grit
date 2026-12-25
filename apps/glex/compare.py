"""python3 apps/glex/compare.py /path/glex /path/dump [1|2]"""
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]


def mutate(data, rng, mode):
    b = bytearray(data)
    i = rng.randrange(len(b)) if b else 0
    if mode == 0 and b:
        b[i] ^= rng.randrange(1, 256)
    elif mode == 1 and b:
        del b[i]
    else:
        b.insert(i, rng.randrange(256))
    return bytes(b)


def run(exe, path, edition):
    return subprocess.check_output([exe, path, edition], timeout=10)


def main(grit, rust, edition="1"):
    paths = sorted(p for d in ("tests", "lib", "apps", "examples")
                   for p in (ROOT / d).rglob("*.gt"))
    outputs = []
    for exe in (grit, rust):
        start = time.perf_counter()
        outputs.append([run(exe, p, edition) for p in paths])
        print(exe, len(paths), time.perf_counter() - start, flush=True)
    bad = 0
    for path, a, b in zip(paths, *outputs):
        if a != b:
            bad += 1
            print(path, a[:60], b[:60])
    print("files", len(paths), "differences", bad, flush=True)
    rng = random.Random(20261225)
    errors = 0
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "mut.gt"
        for i in range(2000):
            src = rng.choice(paths)
            path.write_bytes(mutate(src.read_bytes(), rng, i % 3))
            a, b = (run(exe, path, edition) for exe in (grit, rust))
            if a != b:
                errors += 1
                print(i, src, a[:60], b[:60])
    print("mutations", 2000, "differences", errors)
    return int(bool(bad or errors))


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
