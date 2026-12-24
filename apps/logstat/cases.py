"""Bộ ca cho logstat: vài ca tay và nhiều ca sinh ngẫu nhiên có hạt giống cố định."""
import csv
import io
import json
import random

LEVELS = ["info", "warn", "error", "debug"]
SERVICES = ["api", "db", "web, ui", 'q"uote', "Việt Nam", "cache-1", "cache-22", ""]
COLUMNS = ["ts", "level", "service", "latency_ms"]


def stamp(r):
    base = f"2026-{r.randint(1, 3):02d}-{r.randint(1, 3):02d}"
    kind = r.randrange(6)
    if kind == 0:
        return base
    if kind == 1:
        return "bogus"
    clock = f"{r.randrange(24):02d}:{r.randrange(60):02d}"
    if kind >= 3:
        clock += f":{r.randrange(60):02d}"
    if kind == 4:
        clock += ".25"
    zone = r.choice(["Z", "", "+07:00", "-03:30"]) if kind >= 3 else ""
    return base + r.choice("T ") + clock + zone


def record(r):
    value = r.choice([str(r.randrange(50)), str(r.randrange(100000)), str(r.randrange(10)), "", "n/a"])
    return {"ts": stamp(r), "level": r.choice(LEVELS), "service": r.choice(SERVICES), "latency_ms": value}


def as_csv(rows, columns):
    out = io.StringIO(newline="")
    w = csv.writer(out)
    w.writerow(columns)
    for row in rows:
        w.writerow([row[c] for c in columns])
    return out.getvalue().encode()


def as_jsonl(rows):
    lines = []
    for row in rows:
        obj = dict(row)
        if obj["latency_ms"].isdigit():
            obj["latency_ms"] = int(obj["latency_ms"])
        lines.append(json.dumps(obj, ensure_ascii=False))
    return ("\n".join(lines) + "\n\n").encode()


def options(r):
    args = []
    if r.random() < 0.8:
        args += ["--group", r.choice(["level", "service", "day", "hour", "missing"])]
    if r.random() < 0.5:
        args += ["--sort", r.choice(["key", "count", "sum", "max", "p95"])]
    if r.random() < 0.3:
        args += ["--top", str(r.randint(1, 4))]
    if r.random() < 0.7:
        args += ["-o", r.choice(["table", "csv", "json"])]
    if r.random() < 0.25:
        args += ["--since", r.choice(["2026-01-02", "2026-02-01T12:00", "2026-01-01T00:00:00+07:00"])]
    if r.random() < 0.25:
        args += ["--until", r.choice(["2026-03-01", "2026-02-02T00:00:00Z"])]
    for _ in range(r.choice([0, 0, 1, 2])):
        args += ["--where", r.choice(["level=error", "level!=info", "service~cache-?", "service~*a*", "service~V?ệt*",
                                      "latency_ms>20", "latency_ms<1000", "service=web, ui", "ts~2026-01-*"])]
    return args


def cases():
    out = [
        ("header_only", {"a.csv": b"ts,level,service,latency_ms\n"}, ["{d}/a.csv"]),
        ("empty_jsonl", {"a.jsonl": b""}, ["-o", "json", "{d}/a.jsonl"]),
        ("tie_rounding", {"a.csv": b"level,latency_ms\n" + b"x,0\n" * 7 + b"x,1\n"}, ["{d}/a.csv"]),
        ("big_values", {"a.csv": b"level,latency_ms\nx,9223372036854775807\nx,9223372036854775807\n"}, ["-o", "csv", "{d}/a.csv"]),
    ]
    r = random.Random(20261224)
    for i in range(90):
        rows = [record(r) for _ in range(r.choice([1, 2, 5, 20, 60]))]
        cut = r.randint(0, len(rows))
        columns = list(COLUMNS)
        r.shuffle(columns)
        files = {"a.csv": as_csv(rows[:cut], columns), "b.jsonl": as_jsonl(rows[cut:])}
        out.append((f"random_{i}", files, options(r) + ["{d}/a.csv", "{d}/b.jsonl"]))
    return out
