"""TEMP/TMP của bản sao tools/mut.py: POSIX giữ nguyên dấu `/` (bộ test ghi tệp tạm không lỗi baseline trên Linux)."""
import importlib.util
import os
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
spec = importlib.util.spec_from_file_location("mut", os.path.join(ROOT, "tools", "mut.py"))
mut = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mut)


class TmpDir(unittest.TestCase):
    def test_env_tmp_matches_platform(self):
        w = mut.Worker(0)
        e = w.env()
        want = f"{w.dir}/tmp".replace("/", "\\") if os.name == "nt" else f"{w.dir}/tmp"
        self.assertEqual(e["TEMP"], want)
        self.assertEqual(e["TMP"], want)
        if os.name != "nt":
            self.assertNotIn("\\", e["TEMP"])


if __name__ == "__main__":
    unittest.main()
