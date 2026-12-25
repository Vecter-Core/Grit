import random

def cases():
    rng = random.Random(205)
    graphs = ['4 0 1 1 0 2 9 0 3 6 1 2 2 2 3 1','','0','1 0','2 1 2 0','3 0 1 1 1 0 2','1','32 0 31 1000000000','1 -1 0 0','1 0 0 18446744073709551616']
    for _ in range(80):
        n = rng.randrange(1,20)
        graphs.append(str(n)+''.join(f'\n{rng.randrange(n)} {rng.randrange(n)} {rng.randrange(12)}' for _ in range(rng.randrange(n*n))))
    tests = [(op+str(i),{'g':g.encode()},['g',op]) for i,g in enumerate(graphs) for op in ('dist','mst','scc','topo')]
    for i,g in enumerate(graphs):
        n = max(1,int((g or '1').split()[0]))
        tests.append((f'path{i}',{'g':g.encode()},['g','path',str(n-1),'0']))
    return tests
