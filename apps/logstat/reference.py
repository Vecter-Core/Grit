#!/usr/bin/env python3
"""Bản tham chiếu của logstat viết theo README.md, không dịch từ mã Grit."""
import csv
import fnmatch
import io
import json
import math
import re
import sys
from datetime import datetime, timedelta, timezone
from fractions import Fraction

STAMP = re.compile(r"(\d{4})-(\d\d)-(\d\d)(?:[Tt ](\d\d):(\d\d)(?::(\d\d)(?:\.\d+)?)?(Z|z|[+-]\d\d:\d\d)?)?\Z", re.ASCII)


def instant(text):
    m = STAMP.match(text)
    if not m:
        return None
    y, mo, d, h, mi, s, zone = m.groups()
    try:
        t = datetime(int(y), int(mo), int(d), int(h or 0), int(mi or 0), int(s or 0), tzinfo=timezone.utc)
    except ValueError:
        return None
    if zone and zone not in "Zz":
        zh, zm = int(zone[1:3]), int(zone[4:])
        if zh >= 24 or zm >= 60:
            return None
        delta = timedelta(hours=zh, minutes=zm)
        t = t - delta if zone[0] == "+" else t + delta
    return t


def number(text):
    return int(text) if re.fullmatch(r"[0-9]+", text) and int(text) < 2**64 else None


def glob(text, pattern):
    # fnmatch coi [ ] là lớp ký tự; logstat thì không.
    return fnmatch.fnmatchcase(text, pattern.replace("[", "[[]"))


def read(path):
    data = open(path, "rb").read().decode("utf-8")
    if path.endswith((".jsonl", ".ndjson")):
        for line in data.split("\n"):
            if line.strip():
                obj = json.loads(line)
                yield {k: v if isinstance(v, str) else json.dumps(v, separators=(",", ":"), ensure_ascii=False) for k, v in obj.items()}
    else:
        rows = csv.reader(io.StringIO(data, newline=""))
        head = next(rows, [])
        for row in rows:
            yield dict(zip(head, row))


def main(argv):
    opt = {"--group": "level", "--value": "latency_ms", "--time": "ts", "--sort": "key", "-o": "table", "--top": "0"}
    wheres, files, since, until = [], [], None, None
    args = iter(argv)
    for a in args:
        if a == "--where":
            wheres.append(re.fullmatch(r"([^=!~<>]+)(=|!=|~|>|<)(.*)", next(args), re.S).groups())
        elif a == "--since":
            since = instant(next(args))
        elif a == "--until":
            until = instant(next(args))
        elif a in opt:
            opt[a] = next(args)
        else:
            files.append(a)
    groups, matched = {}, 0
    for path in files:
        for row in read(path):
            when = instant(row.get(opt["--time"], ""))
            if when:
                row[opt["--time"]] = when.strftime("%Y-%m-%dT%H:%M:%SZ")
            if (since or until) and not when:
                continue
            if (since and when < since) or (until and when >= until):
                continue
            ok = True
            for col, op, want in wheres:
                have = row.get(col, "")
                if op == "=":
                    ok &= have == want
                elif op == "!=":
                    ok &= have != want
                elif op == "~":
                    ok &= glob(have, want)
                else:
                    n = number(have)
                    ok &= n is not None and (n > int(want) if op == ">" else n < int(want))
            if not ok:
                continue
            matched += 1
            cut = {"day": 10, "hour": 13}.get(opt["--group"])
            key = row.get(opt["--time"] if cut else opt["--group"], "")
            if cut:
                key = key.encode()[:cut].decode("utf-8", "replace")
            g = groups.setdefault(key, [0, []])
            g[0] += 1
            n = number(row.get(opt["--value"], ""))
            if n is not None:
                g[1].append(n)

    def stats(key, count, values):
        values.sort()
        if not values:
            return [key, str(count), "", "", "", "", "", ""]

        def rank(p):
            return values[max(math.ceil(Fraction(p * len(values), 100)), 1) - 1]

        avg = round(Fraction(sum(values), len(values)) * 100)  # round() của Fraction làm tròn hoà về chẵn
        return [key, str(count), str(sum(values)), str(values[0]), str(values[-1]), f"{avg // 100}.{avg % 100:02d}", str(rank(50)), str(rank(95))]

    items = sorted(groups.items(), key=lambda kv: kv[0].encode())
    if opt["--sort"] != "key":
        def score(kv):
            v = sorted(kv[1][1])
            return {"count": kv[1][0], "sum": sum(v), "max": v[-1] if v else 0,
                    "p95": v[max(math.ceil(Fraction(95 * len(v), 100)), 1) - 1] if v else 0}[opt["--sort"]]
        items.sort(key=score, reverse=True)  # sort ổn định, giữ khoá tăng khi hoà
    if int(opt["--top"]):
        items = items[: int(opt["--top"])]
    head = ["group", "count", "sum", "min", "max", "avg", "p50", "p95"]
    rows = [stats(k, c, v) for k, (c, v) in items]
    out = io.StringIO(newline="")
    if opt["-o"] == "table":
        widths = [max(len(r[i]) for r in [head] + rows) for i in range(8)]
        for r in [head] + rows:
            out.write(r[0].ljust(widths[0]) + "".join("  " + r[i].rjust(widths[i]) for i in range(1, 8)) + "\n")
    elif opt["-o"] == "csv":
        for r in [head] + rows:
            cells = []
            for c in r:
                quote = any(x in c for x in ',"\r\n') or c[:1] in (" ", "\t") or c[-1:] in (" ", "\t")
                cells.append('"' + c.replace('"', '""') + '"' if quote else c)
            out.write(",".join(cells) + "\r\n")
    else:
        objs = []
        for r in rows:
            fields = [f'"group":{json.dumps(r[0], ensure_ascii=False)}'] + [f'"{h}":{c or "null"}' for h, c in zip(head[1:], r[1:])]
            objs.append("{" + ",".join(fields) + "}")
        out.write("[" + ",".join(objs) + "]\n")
    sys.stdout.buffer.write(out.getvalue().encode())
    return 0 if matched else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
