import heapq
import sys

def query(n, edges, op):
    adj = [set() for _ in range(n)]
    for u,v,w in edges:
        adj[u].add(v)
    if op == 'dist':
        d = [float('inf')]*n
        d[0] = 0
        for _ in range(n-1):
            for u,v,w in edges:
                d[v] = min(d[v], d[u]+w)
        for x in d:
            print('-' if x == float('inf') else x)
    elif op == 'path':
        src,dst = map(int,params)
        if not all(x.isascii() and x.isdecimal() and int(x)<n for x in params):
            sys.exit(2)
        queue = [(0,src)]
        best = {src:0}
        parent = {}
        while queue:
            cost,u = heapq.heappop(queue)
            if u==dst:
                path = [u]
                while path[-1]!=src:
                    path.append(parent[path[-1]])
                print(*reversed(path),sep='\n')
                return
            for a,b,w in edges:
                if a==u and cost+w<best.get(b,float('inf')):
                    best[b] = cost+w
                    parent[b] = u
                    heapq.heappush(queue,(cost+w,b))
        print('-')
    elif op == 'mst':
        labels = list(range(n))
        cost = 0
        for u,v,w in sorted(edges,key=lambda e:e[2]):
            a,b = labels[u],labels[v]
            if a != b:
                cost += w
                labels = [a if i == b else i for i in labels]
        print(cost if len(set(labels))==1 else '-')
    elif op == 'scc':
        def reach(u):
            seen = {u}
            stack = [u]
            while stack:
                new = adj[stack.pop()] - seen
                stack.extend(new)
                seen.update(new)
            return seen
        paths = list(map(reach,range(n)))
        for i,p in enumerate(paths):
            print(min(j for j in p if i in paths[j]))
    elif op == 'topo':
        left = set(range(n))
        while left:
            roots = left.difference(*(adj[i] for i in left))
            if not roots:
                print('cycle')
                break
            print(min(roots))
            left.remove(min(roots))
    else:
        sys.exit(2)

try:
    _,path,op,*params = sys.argv
    if params and op!="path":
        sys.exit(2)
    data = open(path,'rb').read()
    if data.strip(b'0123456789 \r\t\n'):
        sys.exit(2)
    n,*a = map(int,data.split())
    edges = list(zip(a[::3],a[1::3],a[2::3]))
    if not 1<=n<=32 or len(a)%3 or any(max(u,v)>=n or w>10**9 for u,v,w in edges):
        sys.exit(2)
    query(n,edges,op)
except (ValueError,OSError):
    sys.exit(2)
