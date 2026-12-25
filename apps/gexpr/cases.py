import random


def cases():
    return [(s, {"x": s.encode()}, ["x"]) for s in (
        "a+b*c", "a ⇒ b ⇒ c", "a < b == c", "a..b..c", "a +",
        "f(a+b,c)[x].y? * g()", "¬a ∧ b ∨ c", "&!x as T", "t.0.1",
        "a - b - c", "-(x + y) *% 2", "a..=b+1", "a ∈ b", "a[..]", "a[1..]", "a[..b+1]", "x as 2",
    )]


def random_inputs():
    rng = random.Random(20261225)
    pick = rng.choice

    def atom(depth):
        x = pick(["a", "b", "x1", "123", "true", "v[i]", "t.0", "f(x,y)", "g()", "r?"])
        if depth and rng.randrange(3) == 0:
            x = "(" + chain(depth - 1) + ")"
        return pick(["", "", "-", "¬", "*", "&", "&!"]) + x

    def chain(depth):
        s = atom(depth)
        used = set()
        for _ in range(rng.randrange(1, 6)):
            op = pick("+ - * / % +% -% *% +^ -^ *^ +? -? *? ∧ ∨ ⇒ < ≥ ≠ == ∈ .. ..= as".split())
            group = "cmp" if op in "<≥≠==∈" else "range" if op.startswith("..") else ""
            if group and group in used:
                op = "+"
            used.add(group)
            s += " " + op + " " + ("i32" if op == "as" else atom(depth))
        return s

    for _ in range(1200):
        yield chain(2)


if __name__ == "__main__":
    from pathlib import Path
    import subprocess
    import sys
    import tempfile
    from reference import parse

    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "expr.gt"
        for n, s in enumerate(random_inputs(), 1):
            path.write_text(s, encoding="utf8")
            output = subprocess.check_output([sys.argv[1], path], timeout=5)
            expected = (parse(s) + "\n").encode()
            if output != expected:
                raise SystemExit((s, output, expected))
        print(n, "matched")
