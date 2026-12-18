"""V4-34: kiểm danh sách băm độc lập bằng Cargo.toml."""
import subprocess
import sys
import tomllib
import unittest
from pathlib import Path

from tools import fuzz_total

ROOT = Path(fuzz_total.ROOT)
DRIVER = ROOT / "crates/gt-driver"


def dependencies(crate):
    manifest = tomllib.loads((crate / "Cargo.toml").read_text(encoding="utf-8"))
    for dep in manifest.get("dependencies", {}).values():
        if isinstance(dep, dict) and "path" in dep and not dep.get("optional"):
            yield (crate / dep["path"]).resolve()


def driver_sources():
    seen = set()
    pending = [DRIVER]
    while pending:
        crate = pending.pop()
        if crate not in seen:
            seen.add(crate)
            pending.extend(dependencies(crate))
    return {(crate / "src").relative_to(ROOT).as_posix() for crate in seen}


class FuzzSources(unittest.TestCase):
    def test_driver_sources(self):
        for target, harness in (("check", "check"), ("lsp", "lsp_frame")):
            with self.subTest(target=target):
                required = driver_sources() | {f"crates/gt-driver/fuzz/fuzz_targets/{harness}.rs"}
                self.assertFalse(required.difference(fuzz_total.SRC_DIRS[target]))

    def test_session_cli(self):
        for target, paths in fuzz_total.SRC_DIRS.items():
            with self.subTest(target=target):
                output = subprocess.check_output(
                    [sys.executable, fuzz_total.__file__, "--src-dirs", target], text=True
                )
                self.assertEqual(output.strip(), " ".join(paths))
