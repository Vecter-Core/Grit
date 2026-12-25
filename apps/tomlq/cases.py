import random
import json


def cases():
    samples = [('x = 1\n[x]', ''), ('[a.b]\nx=[1,2,3]', 'a.b.x[2]'),
               ('x="a#b" # ok', 'x'), ('x=1\nx=2', ''), ('[x', ''),
               ('x = [1,]', ''), ('x = "bad', ''), ('x=1.2', ''),
               ('[a.b]\n[a]\nb=1', ''), ('x=1\nbad', 'x'), ('', '')]
    samples.extend([('x = [ +1_000, -2, [true, false,], ]', 'x[2]'),
                    ('x=1__2', ''), ('x=1e3', ''), ('x=1_2_3', ''),
                    ('x="\\uD800\\uDC00"', ''), ('x = [1,,]', ''),
                    ('x = "+5_0,#"', ''), ('x=[,]', '')])
    rng = random.Random(332)
    for i in range(300):
        value = [rng.randrange(-999, 999), rng.choice([True, False]), ['a #"\\\n', 'Ế']]
        rng.shuffle(value)
        raw = json.dumps(value, ensure_ascii=False)
        if i % 3 == 0:
            raw = raw[:-1] + ", +1_000, ]"
        doc = f'id={i}\n[app.db] # config\n host = {raw} # tail\n'
        samples.append((doc, rng.choice(['', 'id', 'app.db.host', 'app.db.host[2][0]',
                                         'app.db.host[1]', 'app.db.host[3]', 'missing'])))
    return [(str(i), {'in': s.encode()}, ['in'] + ([q] if q else []))
            for i, (s, q) in enumerate(samples)]
