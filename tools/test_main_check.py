import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().with_name("main_check.sh")


class MainCheck(unittest.TestCase):
    def test_paths(self):
        for name, rc in [("crates/x/src/tests/evil.rs", 1), ("crates/x/y/tests/z.rs", 1),
                         ("crates/x/tests/a.rs", 0), ("docs/a", 0), ("README.md", 0)]:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as repo:
                def git(*args):
                    subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=t@example.org",
                                    *args], cwd=repo, check=True)

                git("init", "-q")
                git("commit", "-qm", "base", "--allow-empty")
                path = Path(repo, name)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.touch()
                git("add", name)
                git("commit", "-qm", "change")
                result = subprocess.run(["bash", SCRIPT, "HEAD~"], cwd=repo,
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode, rc, result.stdout)
                self.assertIn("MAIN_CHECK NOT_OK" if rc else "MAIN_CHECK OK", result.stdout)
