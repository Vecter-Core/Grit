"""Recursive descent, one production per precedence level."""
import re
import sys
from pathlib import Path

LEVELS = [
    ".. ..=", "⇒", "∨", "∧", "== ≠ < > ≤ ≥ ∈",
    "+ - +% -% +^ -^ +? -?", "* / % *% *^ *?", "as",
]
OPS = [level.split() for level in LEVELS]
PREFIX = "¬ - * & &!".split()
SYMBOLS = sorted(set(sum(OPS, PREFIX) + list("(),.[]?")) - {"as"}, key=len, reverse=True)
TOKEN = re.compile(r'\w+|' + '|'.join(map(re.escape, SYMBOLS)) + r'|\S')


def parse(source):
    tokens = TOKEN.findall(source)[::-1]

    def peek():
        return tokens[-1] if tokens else None

    def expect(s):
        if tokens.pop() != s:
            raise ValueError

    def unary():
        if peek() in PREFIX:
            return f"({tokens.pop()}{unary()})"
        value = tokens.pop()
        if value == "(":
            value = expr()
            expect(")")
        elif not re.fullmatch(r"\w+", value):
            raise ValueError
        while peek() in ("?", ".", "[", "("):
            op = tokens.pop()
            if op == ".":
                op += tokens.pop()
            elif op == "[":
                op += expr() + "]"
                expect("]")
            elif op == "(":
                args = []
                if peek() != ")":
                    args.append(expr())
                    while peek() == ",":
                        tokens.pop()
                        args.append(expr())
                expect(")")
                op += ",".join(args) + ")"
            value = f"({value}{op})"
        return value

    def expr(level=0):
        if level == len(OPS):
            return unary()
        value = "" if level == 0 and peek() == ".." else expr(level + 1)
        while peek() in OPS[level]:
            op = tokens.pop()
            if op == "as" and not re.fullmatch(r"[A-Za-z_]\w*", peek() or ""):
                raise ValueError
            if op == ".." and peek() in (None, "]", ")", ","):
                return "(" + (value + " " if value else "") + "..)"
            rhs = expr(level if level == 1 else level + 1)
            value = f"({value} {op} {rhs})" if value else f"({op} {rhs})"
            if level in (0, 4):
                break
        return value

    result = expr()
    if tokens:
        raise ValueError
    return result


if __name__ == "__main__":
    try:
        print(parse(Path(sys.argv[1]).read_text(encoding="utf8")))
    except (ValueError, IndexError):
        sys.exit(2)
