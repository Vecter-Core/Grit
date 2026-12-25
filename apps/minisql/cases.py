import csv
import io
import random


def cases():
    rng = random.Random(5832)
    header = 'city,n,label\n'
    data = header + 'B,10,"a,b"\nA,-2,"a""b"\nB,9,x\n'
    tests = [(data, q) for q in [
        'SELECT city,n WHERE NOT (n<0 OR city=\'A\') ORDER BY n DESC',
        'SELECT city,COUNT(*),SUM(n) GROUP BY city ORDER BY city',
        'SELECT SUM(n),COUNT(*) WHERE n>100', 'SELECT label,n ORDER BY n',
        'SELECT city WHERE n=10 OR n=9 AND n<0', 'SELECT missing',
        'SELECT n WHERE (n>2', 'SELECT n WHERE city=\'x', 'SELECT n LIMIT -1',
        'SELECT n,COUNT(*)', 'SELECT n WHERE', 'SELECT n WHERE n===1',
        'SELECT city ORDER BY missing', 'SELECT n,', 'SELECT SUM(label)']]
    tests += [(header, 'SELECT COUNT(*)'), (header + 'a,b\n', 'SELECT n'),
              ('n\n9223372036854775807\n1\n', 'SELECT SUM(n)'),
              ('n\n"unterminated', 'SELECT n')]
    tests += [('x,y\n" a ",1\n"",2\n', 'SELECT x'),
              ('x,y\n" a ",1\n"",2\n', 'SELECT x,y'),
              ('x,x\n1,2\n', 'SELECT x'),
              ('x,y\n0,1\n-0,2\n0,3\n', 'SELECT x,SUM(y) GROUP BY x ORDER BY x'),
              ('x,y\n1,2\n', 'SELECT x WHERE NOT NOT (y=2 AND x<3)'),
              ('a\n1\n', 'SELECT a WHERE a = 9223372036854775808')]
    for i in range(300):
        f = io.StringIO()
        f.write(header)
        writer = csv.writer(f)
        for _ in range(rng.randrange(15)):
            writer.writerow([rng.choice(['A', 'B', 'Huế']), rng.randrange(-10, 30),
                             rng.choice(['a,b', 'x', 'a"b', 'two\nlines', ' a ', ''])])
        op = rng.choice(['=', '!=', '<', '>', '<=', '>='])
        cond = f'n{op}{rng.randrange(-10, 25)}'
        predicate = rng.choice(['', ' WHERE ' + cond,
                                f" WHERE NOT ({cond} OR city='A') AND label!='x'",
                                f" WHERE city='B' OR {cond} AND NOT n=0"])
        item, group, order = rng.choice([
            ('city,COUNT(*),SUM(n)', ' GROUP BY city', 'city'),
            ('label,n,city', '', 'n'), ('label,city', '', 'label'),
            ('COUNT(*),SUM(n)', '', '')])
        sort = ' ORDER BY ' + order + rng.choice([' DESC', '']) if order else ''
        tests.append((f.getvalue(), f'SELECT {item}{predicate}{group}{sort} LIMIT {i % 9}'))
    return [(str(i), {'in': s.encode()}, ['in', q]) for i, (s, q) in enumerate(tests)]
