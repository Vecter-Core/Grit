"""Kiểm thử tools/diff_fuzz.py: bộ sinh lặp lại được theo hạt, và — quan trọng nhất — mọi kiểu lệch đều phải được BÁO (không lọt).
Không cần gritc: chạy giả."""
import contextlib
import io
import os
import sys
import unittest
from concurrent.futures import ThreadPoolExecutor
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import diff_fuzz  # noqa: E402


class Generators(unittest.TestCase):
    def test_same_seed_same_program_even_when_run_in_parallel(self):
        for name, gen in diff_fuzz.GENERATORS.items():
            seeds = list(range(40))
            alone = [gen(s) for s in seeds]
            with ThreadPoolExecutor(4) as pool:
                self.assertEqual(list(pool.map(gen, seeds)), alone, name)
            for extra, mains in alone:
                self.assertTrue(mains and all("ƒ main(" in m for m in mains), name)


def fake_run(table):
    """table[(backend, checks)] = (mã, stdout); thiếu thì như thông dịch `all`."""
    return lambda main, backend, checks: table.get((backend, checks), table[("interpreter", "all")])


def classify(table, check=0, llvm=True):
    return diff_fuzz.classify(lambda main: check, fake_run(table), ["m"], llvm)[0]


class Classify(unittest.TestCase):
    ALL = ("interpreter", "all")
    PROVEN = ("interpreter", "proven")

    def test_equal_runs_are_ok_and_aborts_are_counted(self):
        self.assertEqual(classify({self.ALL: (0, "v")}), "ok")
        self.assertEqual(classify({self.ALL: (70, "")}), "ok-abort")
        self.assertEqual(classify({self.ALL: (0, "v")}, check=1), "red")

    def test_every_kind_of_difference_is_reported(self):
        self.assertEqual(classify({self.ALL: (70, ""), self.PROVEN: (0, "v")}), "DIFF")
        self.assertEqual(classify({self.ALL: (0, "1"), self.PROVEN: (0, "2")}), "DIFF")
        self.assertEqual(classify({self.ALL: (0, "v"), ("llvm", "proven"): (70, "")}), "BACKEND")
        self.assertEqual(classify({self.ALL: (70, ""), ("llvm", "all"): (0, "v")}), "BACKEND")

    def test_interpreter_and_llvm_are_compared_on_the_value_of_main_not_only_the_exit_code(self):
        interp = (0, "chạy xong (backend: interpreter); main trả về Int(7, U64)\n")
        self.assertEqual(classify({self.ALL: interp, ("llvm", "all"): (0, "chạy xong (backend: llvm); main trả về 7\n"),
                                   ("llvm", "proven"): (0, "chạy xong (backend: llvm); main trả về 7\n")}), "ok")
        for checks in ("all", "proven"):
            table = {self.ALL: interp, ("llvm", "all"): (0, "chạy xong (backend: llvm); main trả về 7\n"),
                     ("llvm", "proven"): (0, "chạy xong (backend: llvm); main trả về 7\n")}
            table[("llvm", checks)] = (0, "chạy xong (backend: llvm); main trả về 8\n")
            self.assertEqual(classify(table), "BACKEND", checks)

    def test_internal_errors_are_reported_from_check_and_from_run(self):
        for code in (2, 3, 101, -11):
            self.assertEqual(classify({self.ALL: (0, "")}, check=code), "ICE", code)
            self.assertEqual(classify({self.ALL: (0, ""), self.PROVEN: (code, "")}), "ICE", code)
            self.assertEqual(classify({self.ALL: (0, ""), ("llvm", "all"): (code, "")}), "ICE", code)

    def test_a_run_that_stops_ending_only_on_one_side_is_reported(self):
        for stuck in (71, diff_fuzz.TIMEOUT):
            for done in (0, 70):
                self.assertEqual(classify({self.ALL: (done, ""), self.PROVEN: (stuck, "")}), "DIFF", (done, stuck))
                table = {self.ALL: (done, ""), ("llvm", "proven"): (diff_fuzz.TIMEOUT, "")}
                self.assertEqual(classify(table), "BACKEND", done)

    def test_a_main_rejected_by_gritc_is_not_counted_as_a_clean_run(self):
        self.assertEqual(classify({self.ALL: (1, "")}), "red")
        self.assertEqual(classify({self.ALL: (1, ""), self.PROVEN: (0, "v")}), "DIFF")

    def test_fuel_and_timeout_are_counted_apart(self):
        self.assertEqual(classify({self.ALL: (71, ""), self.PROVEN: (70, "")}), "fuel")
        self.assertEqual(classify({self.ALL: (diff_fuzz.TIMEOUT, "")}), "timeout")

    def test_secret_wipe_counts_that_differ_or_are_missing_are_reported(self):
        same = lambda main, profile: "n=1"
        self.assertEqual(diff_fuzz.classify_wipes("ok", same, "m")[0], "ok")
        self.assertEqual(diff_fuzz.classify_wipes("ok-abort", lambda m, p: p, "m")[0], "WIPE")
        self.assertEqual(diff_fuzz.classify_wipes("ok", lambda m, p: None, "m")[0], "WIPE")
        self.assertEqual(diff_fuzz.classify_wipes("red", lambda m, p: None, "m")[0], "red")

    def test_conc_compares_the_threaded_program_with_the_sequential_one(self):
        def run_of(threaded, sequential):
            return lambda main, backend, checks: threaded if main == "spawn" else sequential

        check, mains = (lambda main: 0), ["spawn", "seq"]
        self.assertEqual(diff_fuzz.classify_conc(check, run_of((0, "1"), (0, "1")), mains)[0], "ok")
        self.assertEqual(diff_fuzz.classify_conc(check, run_of((0, "2"), (0, "1")), mains)[0], "BACKEND")
        self.assertEqual(diff_fuzz.classify_conc(check, run_of((70, ""), (0, "1")), mains)[0], "BACKEND")
        self.assertEqual(diff_fuzz.classify_conc(lambda m: int(m == "seq"), run_of((0, ""), (0, "")), mains)[0], "DIFF")
        self.assertEqual(diff_fuzz.classify_conc(lambda m: 101, run_of((0, ""), (0, "")), mains)[0], "ICE")

    def test_recursion_reports_an_accepted_program_that_runs_out_of_fuel(self):
        out = diff_fuzz.classify_recursion(lambda m: 0, fake_run({self.ALL: (71, "")}), ["a", "b"], None)
        self.assertEqual(out[0], "FUEL")
        old = diff_fuzz.classify_recursion(lambda m: 0, fake_run({self.ALL: (71, "")}), ["a", "b"], lambda m: 0)
        self.assertEqual(old[0], "old")


class Main(unittest.TestCase):
    def run_main(self, tag):
        with mock.patch.object(diff_fuzz, "one", lambda opts, seed: (tag, seed, "")), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return diff_fuzz.main(["slice", "--count", "3", "--gritc", __file__])

    def test_exit_code(self):
        self.assertEqual(self.run_main("ok"), 0)
        for tag in diff_fuzz.FINDINGS:
            self.assertEqual(self.run_main(tag), 1, tag)
        # không chạy được chương trình nào thì không được coi là sạch
        self.assertEqual(self.run_main("red"), 2)


if __name__ == "__main__":
    unittest.main()
