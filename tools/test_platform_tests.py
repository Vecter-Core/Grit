"""GÓI 5 S2.a: kiểm kê test một-nền/ignore khớp docs/PLATFORM_TESTS.md; ignore không lý do bị bắt."""
import os
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "tools"))
import platform_tests as pt  # noqa: E402


class PlatformTests(unittest.TestCase):
    def test_repo_matches_doc(self):
        found, bad = pt.scan()
        self.assertEqual(bad, [], "ignore không lý do")
        self.assertEqual(sorted(set(found) - pt.documented()), [])
        self.assertEqual(sorted(pt.documented() - set(found)), [])
        self.assertEqual(pt.unlisted(), [])

    def test_unlisted_tests_are_caught(self):
        d = tempfile.mkdtemp(prefix="plat-")
        for sub in ("crates/x/tests", "crates/x/src", "docs"):
            os.makedirs(os.path.join(d, sub))
        for rel, text in {
            "crates/x/tests/a.rs": "#[test]\nfn t1() {}\n#[test]\nfn t2() {}\n#[test]\n#[cfg(feature = \"research\")]\nfn t3() {}\n",
            "crates/x/src/env.rs": "mod tests {\n    #[test]\n    fn t4() {}\n    #[test]\n    fn t5() {}\n}\n",
            "docs/platform_tests_windows.list": "t1\nt4\nenv::tests::t5\n",
            "docs/platform_tests_unix_only.list": "",
        }.items():
            with open(os.path.join(d, rel), "w", encoding="utf-8") as f:
                f.write(text)
        bad = pt.unlisted(d)
        self.assertEqual(len(bad), 2, bad)
        self.assertIn("t4", bad[0])
        self.assertIn("t2", bad[1])

    def test_ignore_without_reason_is_caught(self):
        d = tempfile.mkdtemp(prefix="plat-")
        os.makedirs(os.path.join(d, "crates", "x", "tests"))
        with open(os.path.join(d, "crates", "x", "tests", "a.rs"), "w", encoding="utf-8") as f:
            f.write("#[test]\n#[ignore]\nfn t1() {}\n#[test]\n#[ignore = \"có lý do\"]\nfn t2() {}\n#[cfg(windows)]\n#[test]\nfn t3() {}\n")
        found, bad = pt.scan(d)
        self.assertEqual(len(bad), 1)
        self.assertIn("t1", bad[0])
        self.assertEqual(sorted(k.split("::")[1] for k in found), ["t1", "t2", "t3"])


    def test_wider_cfg_forms_are_seen(self):
        d = tempfile.mkdtemp(prefix="plat-")
        os.makedirs(os.path.join(d, "crates", "x", "tests"))
        with open(os.path.join(d, "crates", "x", "tests", "a.rs"), "w", encoding="utf-8") as f:
            f.write("#[cfg(all(unix, not(target_os = \"macos\")))]\n#[test]\nfn t1() {}\n#[cfg(target_family = \"unix\")]\n\n#[test]\nfn t2() {}\n"
                    "#[cfg_attr(windows, ignore)]\n#[test]\nfn t3() {}\n#[cfg(feature = \"llvm\")]\n#[test]\nfn t4() {}\n")
        found, _ = pt.scan(d)
        self.assertEqual(sorted(k.split("::")[1] for k in found), ["t1", "t2", "t3"])


if __name__ == "__main__":
    unittest.main()
