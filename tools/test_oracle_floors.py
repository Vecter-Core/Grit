#!/usr/bin/env python3
"""Các bộ so phải ĐỎ khi gritc bác (gần) hết hoặc khi một cách chạy không hề được so. Dùng gritc giả; cần `rustc`.
    python3 -m unittest tools.test_oracle_floors"""
import os, shutil, stat, subprocess, sys, tempfile, unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FAKE = f'''#!{sys.executable}
import hashlib, json, os, sys
a = sys.argv[1:]
open(os.environ["FAKE_LOG"], "a").write(" ".join(a) + "\\n")
path = next((x for x in a[1:] if x.endswith(".gt")), "main.gt")
src = open(path, "rb").read() if os.path.isfile(path) else b""
accept = hashlib.sha1(src).digest()[0] % 20 < int(os.environ["FAKE_ACCEPT"])
if not accept:
    print(json.dumps({{"diagnostics": [{{"code": "E0502"}}]}}, separators=(",", ":")) if "--json" in a else "error[E0502]: giả")
    sys.exit(1)
print(json.dumps({{"diagnostics": []}}) if "--json" in a else "main trả về 0")
'''


@unittest.skipUnless(shutil.which("rustc"), "cần rustc")
# gritc giả là script có shebang: Windows không chạy được nó qua `subprocess` (các bộ so được thử trên Linux là đủ)
@unittest.skipIf(os.name == "nt", "gritc giả cần shebang")
class Floors(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="floors-")
        self.addCleanup(shutil.rmtree, self.dir)
        self.gritc = os.path.join(self.dir, "gritc")
        with open(self.gritc, "w", encoding="utf-8") as f:
            f.write(FAKE)
        os.chmod(self.gritc, os.stat(self.gritc).st_mode | stat.S_IXUSR)
        self.log = os.path.join(self.dir, "log")

    def tool(self, accept, name, *args):
        env = dict(os.environ, FAKE_LOG=self.log, FAKE_ACCEPT=str(accept), TMPDIR=self.dir)
        return subprocess.run([sys.executable, os.path.join(ROOT, "tools", name), *args], capture_output=True, text=True, env=env, timeout=300)

    def test_borrow_diff_fails_when_gritc_rejects_everything(self):
        self.assertNotEqual(self.tool(0, "borrow_rustc_diff.py", self.gritc, "60", "1").returncode, 0)

    def test_borrow_overwrite_diff_fails_when_gritc_rejects_everything(self):
        self.assertEqual(self.tool(0, "borrow_overwrite_diff.py", self.gritc, "30", "0").returncode, 1)

    def test_diff_fuzz_fails_when_gritc_rejects_nearly_everything(self):
        self.assertEqual(self.tool(1, "diff_fuzz.py", "flow", "--count", "200", "--llvm-every", "0", "--gritc", self.gritc).returncode, 2)

    def test_trait_and_run_oracles_run_both_backends_and_both_check_modes(self):
        for name, args in (("trait_vs_rustc.py", ["--cases", "40"]), ("run_vs_rustc.py", ["num", "--count", "5"])):
            open(self.log, "w").close()
            self.tool(20, name, *args, "--gritc", self.gritc)
            with open(self.log, encoding="utf-8") as f:
                runs = [line.split() for line in f if line.startswith("run ")]
            for backend in ("interpreter", "llvm"):
                for checks in ("all", "proven"):
                    self.assertTrue(any(f"--backend={backend}" in r and f"--checks={checks}" in r for r in runs), (name, backend, checks))


if __name__ == "__main__":
    unittest.main()
