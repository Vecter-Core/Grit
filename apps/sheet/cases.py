import random

def cases():
    rng = random.Random(239)
    sheets = ['', 'A0=2','A1=1\nA1=2','A1','B1=1/0\nA2=B1+2\nC3=Z2',
              'A1=B1\nB1=A1\nC1=A1\nD1=IF(1,3,A1)',
              'A1=-9223372036854775808\nA2=A1/-1\nA3=A1-1\nA4=-A1',
              'A1=9223372036854775807+1\nB1=9000000000*9000000000',
              'A1=IF(0,A1,IF(1,5,1/0))\nA10=7\nA2=-9/2',
              'A1=B2 * (3 + C1)\nB2=3\nC1=4', 'A1=SUM(A1:B9)',
              'A1=2+\nA2=1*(3', 'A1=9223372036854775807\nA2=1\nA3=SUM(A1:A2)']
    keys = [f'{c}{i}' for c in 'ABCDEFGHIJKLMNOPQRSTUVWXYZ' for i in range(1,100)]
    sheets.append(''.join(f'{k}={v}+1\n' for k,v in zip(keys,keys[1:]+['0'])))
    for _ in range(310):
        rows = [f'{c}{i} = {rng.randint(-10,10)}' for c in 'AB' for i in range(1,5)]
        for i in range(1,9):
            a = rng.choice(['A1','B3','Z2',f'C{rng.randrange(1,9)}',str(rng.randrange(-5,6))])
            f = rng.choice(['SUM','MAX','MIN'])
            op = rng.choice('+-*/')
            rows.append(f'C{i} = IF(A2>B2,{a} {op} (B1+A3),{f}(A1:B4))')
        rng.shuffle(rows)
        sheets.append('\n'.join(rows))
    return [(str(i),{'s':s.encode()},['s']) for i,s in enumerate(sheets)]
