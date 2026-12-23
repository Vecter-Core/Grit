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

    def test_not_ok_when_git_diff_fails(self):
        with tempfile.TemporaryDirectory() as repo:
            def git(*args):
                return subprocess.run(["git", "-c", "user.name=test", "-c", "user.email=t@example.org", *args],
                                      cwd=repo, check=True, capture_output=True, text=True).stdout.strip()

            git("init", "-q")
            git("commit", "-qm", "base", "--allow-empty")
            Path(repo, "crates").mkdir()
            Path(repo, "crates", "a.rs").touch()
            git("add", "-A")
            git("commit", "-qm", "change")
            tree = git("rev-parse", "HEAD^{tree}")
            Path(repo, ".git", "objects", tree[:2], tree[2:]).unlink()
            result = subprocess.run(["bash", SCRIPT, "HEAD~"], cwd=repo, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertNotIn("MAIN_CHECK OK", result.stdout)
