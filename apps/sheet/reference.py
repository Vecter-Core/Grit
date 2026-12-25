import re
import sys
import operator

name = r'[A-Z][1-9][0-9]?'
ops = {'+':operator.add,'-':operator.sub,'*':operator.mul,
       '<':operator.lt,'>':operator.gt,'=':operator.eq}
priority = {'<':1,'>':1,'=':1,'+':2,'-':2,'*':3,'/':3}

def parse(s):
    tokens = re.findall(r'SUM|MIN|MAX|IF|[A-Z][0-9]+|[0-9]+|\S',s)[::-1]
    def need(x):
        if tokens.pop()!=x:
            raise ValueError
    def expr(level):
        x = tokens.pop()
        if x=='(':
            node = expr(1)
            need(')')
        elif x=='IF':
            need('(')
            cond = expr(1)
            need(',')
            yes = expr(1)
            need(',')
            node = (x,cond,yes,expr(1))
            need(')')
        elif x in ('SUM','MIN','MAX'):
            need('(')
            lo = tokens.pop()
            need(':')
            hi = tokens.pop()
            need(')')
            if not all(re.fullmatch(name,t) for t in (lo,hi)):
                raise ValueError
            node = (x,lo,hi)
        elif x=='-':
            node = ('int',-int(tokens.pop())) if tokens and tokens[-1].isdigit() else ('neg',expr(4))
        elif x.isdigit():
            node = ('int',int(x))
        elif re.fullmatch(name,x):
            node = ('ref',x)
        else:
            raise ValueError
        while tokens and priority.get(tokens[-1],0)>=level:
            op = tokens.pop()
            node = (op,node,expr(priority[op]+1))
        return node
    tree = expr(1)
    if tokens:
        raise ValueError
    return tree

def checked(x):
    if not -(2**63)<=x<2**63:
        raise ArithmeticError('#OVERFLOW')
    return int(x)

def evaluate(tree):
    op,*args = tree
    if op=='int':
        return checked(args[0])
    if op=='ref':
        return lookup(args[0])
    if op=='neg':
        return checked(-evaluate(args[0]))
    if op=='IF':
        return evaluate(args[1] if evaluate(args[0]) else args[2])
    if op in ('SUM','MIN','MAX'):
        a,b = args
        cells = (lookup(chr(c)+str(i)) for c in range(ord(a[0]),ord(b[0])+1)
                 for i in range(int(a[1:]),int(b[1:])+1))
        if op=='SUM':
            acc = next(cells)
            for x in cells:
                acc = checked(acc+x)
            return acc
        return (min if op=='MIN' else max)(cells)
    a,b = map(evaluate,args)
    if op=='/':
        if not b:
            raise ArithmeticError('#DIV0')
        return checked(abs(a)//abs(b)*(-1 if (a<0)!=(b<0) else 1))
    return checked(ops[op](a,b))

values = {}
active = set()
formulas = {}

def lookup(key):
    if key in active:
        raise ArithmeticError('#CYCLE')
    if key not in formulas:
        raise ArithmeticError('#EMPTY')
    if key not in values:
        active.add(key)
        try:
            values[key] = evaluate(parse(formulas[key]))
        except ArithmeticError as e:
            values[key] = str(e)
        except (ValueError,IndexError,StopIteration):
            values[key] = '#SYNTAX'
        active.remove(key)
    if isinstance(values[key],str):
        raise ArithmeticError(values[key])
    return values[key]

try:
    _,path = sys.argv
    for line in open(path,encoding='ascii'):
        if line.strip():
            key,formula = line.split('=',1)
            key = key.strip()
            if not re.fullmatch(name,key) or key in formulas:
                sys.exit(2)
            formulas[key] = formula
except (OSError,ValueError):
    sys.exit(2)
sys.setrecursionlimit(30000)
for key in sorted(formulas,key=lambda k:(k[0],int(k[1:]))):
    try:
        v = lookup(key)
    except ArithmeticError as e:
        v = str(e)
    print(key,'=',v)
