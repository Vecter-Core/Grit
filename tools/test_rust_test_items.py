"""`#[cfg(test)]` chỉ che ĐÚNG một mục: mã sản phẩm phía sau vẫn phải được quét fail-open và sinh đột biến (FB-TOOLX-1)."""
import os
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fail_open_scan as fo
import mut
from rust_items import strip_comment, test_item_lines

SRC = """#[cfg(test)]
mod testkit;

pub fn product(x: Option<u32>, y: u32) -> u32 {
    if y == 1 {
        return 0;
    }
    x.unwrap_or(7)
}

#[cfg(test)]
mod tests {
    fn hidden(x: Option<u32>) -> u32 {
        x.unwrap_or(8)
    }
}

pub fn after(x: Option<u32>) -> u32 {
    x.unwrap_or(9)
}
"""


class TestItems(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = os.path.join(self.tmp.name, "crates", "gt-types", "src", "lib.rs")
        os.makedirs(os.path.dirname(self.path))
        with open(self.path, "w", encoding="utf-8") as f:
            f.write(SRC)
        old = fo.ROOT
        fo.ROOT = self.tmp.name
        self.addCleanup(setattr, fo, "ROOT", old)

    def test_baseline_scan_sees_code_after_a_test_item(self):
        self.assertEqual([h["code"] for h in fo.scan_baseline()], ["x.unwrap_or(7)", "x.unwrap_or(9)"])

    def test_ledger_scan_sees_code_after_a_test_item(self):
        self.assertEqual([h["text"] for h in fo.scan()], ["x.unwrap_or(7)", "x.unwrap_or(9)"])

    def test_mutants_are_generated_after_a_test_item(self):
        lines = {m[1] + 1 for m in mut.gen_file(self.path)[0]}
        self.assertIn(5, lines)
        self.assertNotIn(14, lines)


class CommentCut(unittest.TestCase):
    def test_slashes_inside_a_string_do_not_start_a_comment(self):
        line = 'let x = s.strip_prefix("//").unwrap_or_default(); // "chú thích"'
        self.assertEqual(strip_comment(line), 'let x = s.strip_prefix("//").unwrap_or_default(); ')
        self.assertEqual(strip_comment("a('\"') // b"), "a('\"') ")
        self.assertEqual(strip_comment("f::<'a>(x) // 'y'"), "f::<'a>(x) ")


class ItemEnd(unittest.TestCase):
    """FB-TOOLX-2: mục test không có ngoặc nhọn mà xuống dòng không được che luôn hàm sản phẩm phía sau."""

    def hidden(self, src):
        lines = src.split("\n")
        return {lines[i] for i in test_item_lines(lines)}

    def test_wrapped_items_stop_at_their_semicolon(self):
        prod = "\npub fn prod() -> bool {\n    true\n}\n"
        for item in ("const LIMIT: usize =\n    100 + 200;", "use a::{\n    b,\n    c,\n};", "type T =\n    Vec<u8>;",
                     "static S: &[u8] =\n    &[1, 2];", "fn t<T>(x: T)\nwhere\n    T: Copy,\n{\n    f(x);\n}", "mod m;", "struct S {\n    a: u8,\n}"):
            with self.subTest(item=item):
                got = self.hidden("#[cfg(test)]\n" + item + "\n" + prod)
                self.assertNotIn("pub fn prod() -> bool {", got)
                self.assertTrue(set(item.split("\n")) <= got, got)


class MutVerdict(unittest.TestCase):
    def test_compile_error_is_never_a_kill(self):
        for code, out, want in [
            (101, "test foo_panicked ... ok\ntest result: ok. 1 passed\nerror[E0308]: x\nerror: could not compile `a`", "invalid"),
            (-9, "", "invalid"),
            (137, "", "invalid"),
            (101, "thread 'a' panicked at x\ntest result: FAILED. 0 passed; 1 failed\nerror: test failed", "killed"),
            (101, "test a ... ok\nerror: 4 targets failed:\n    `-p a --lib`", "killed"),
            (101, "error[E0308]: x\nerror: 1 target failed:\n    `-p a --lib`", "invalid"),
            (0, "test result: ok", "survived"),
            (1, "", "killed"),
        ]:
            with self.subTest(out=out, code=code):
                self.assertEqual(mut.verdict(code, out), want)


if __name__ == "__main__":
    unittest.main()
