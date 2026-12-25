from pathlib import Path

GOLD = Path(__file__).resolve().parents[2] / "tests" / "lexer"
EXTRA = [
    (b"/* /* */ */", [], "E0101 1 1"),
    (b"x\n\xff", [], "E0101 2 1"),
    (b"? |", ["2"], "QUESTION\nPIPE"),
    (b"?", [], "E0101 1 1"),
    (b'"\\q"', [], "E0101 1 2"),
    (b"1i37", [], "E0101 1 1"),
    ("xа".encode(), [], "E1203 1 1"),
    ("e\u0301".encode(), [], "E1204 1 1"),
]


def cases():
    result = [(p.stem, {p.name: p.read_bytes()}, [p.name]) for p in sorted(GOLD.glob("*.gt"))]
    return result + [(str(i), {"x": data}, ["x", *args])
                     for i, (data, args, _) in enumerate(EXTRA)]
