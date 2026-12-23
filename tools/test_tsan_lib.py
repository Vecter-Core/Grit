import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LEAK = "WARNING: ThreadSanitizer: thread leak"
RACE = "==12==WARNING: ThreadSanitizer: data race"


@unittest.skipIf(os.name == "nt", "TSan chỉ chạy trên Linux")
class TSan(unittest.TestCase):
    def test_zero_runs_is_refused(self):
        for n in ("0", "x", "-1"):
            r = subprocess.run(["bash", "tools/tsan_check.sh", n], cwd=ROOT, capture_output=True, text=True,
                               env=dict(os.environ, GRITC="/bin/true"))
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)

    def invoke(self, code, log, rc=0):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp, "log")
            path.write_text(log)
            result = subprocess.run(["bash", "-c", "source tools/tsan_lib.sh || exit 3; " + code,
                                     "test", path, str(rc)], cwd=ROOT, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            return result.stdout.strip(), path.exists()

    def test_reports(self):
        for line, expected in [(RACE, "1 1"), (LEAK, "0 1"), ("noise", "0 0"),
                               ("ERROR: ThreadSanitizer: SEGV", "1 1"),
                               ("FATAL: ThreadSanitizer", "1 1"), (RACE+"\n"+LEAK, "1 2")]:
            with self.subTest(line=line):
                out, _ = self.invoke('echo "$(races "$1") $(tsan_reports "$1")"', line)
                self.assertEqual(out, expected)

    def test_exit(self):
        for rc in (0, 66, 1, 124, 139):
            for log in ("", LEAK, RACE):
                with self.subTest(rc=rc, log=log):
                    good = rc == 0 or (rc == 66 and log)
                    out, _ = self.invoke('if bad_exit "$2" "$1"; then echo bad; else echo ok; fi', log, rc)
                    self.assertEqual(out, "ok" if good else "bad")

    def test_sample(self):
        for rc, log, kept in [(0, "", False), (66, "", True), (139, "", True),
                              (0, LEAK, True), (66, RACE, True)]:
            with self.subTest(rc=rc, log=log):
                _, exists = self.invoke('reports=0; bad_exit=0; sample_result "$2" "$1"', log, rc)
                self.assertEqual(exists, kept)

    def test_bad_control(self):
        for kind, log in [("neg", ""), ("pos", RACE)]:
            with self.subTest(kind=kind):
                out, _ = self.invoke(
                    'OUT=$(dirname "$1"); CR=1; ctl_fail=0; rate_lines=""; '
                    'timeout() { cat "$3"; return 124; }; '
                    f'control fixture {kind} "$1" TSAN; echo "$ctl_fail"', log)
                self.assertIn("bad_exit=1", out)
                self.assertTrue(out.endswith("\n1"))
