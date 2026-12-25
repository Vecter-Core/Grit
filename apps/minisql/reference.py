import csv
import operator
import re
import sys

OPS = dict(zip(['=', '!=', '<', '<=', '>', '>='],
               [operator.eq, operator.ne, operator.lt, operator.le, operator.gt, operator.ge]))


def require(ok):
    if not ok:
        raise ValueError


def number(s):
    require(re.fullmatch('-?[0-9]+', s))
    value = int(s)
    require(-2**63 <= value < 2**63)
    return value


def key(s):
    try:
        return (0, number(s))
    except ValueError:
        return (1, s)


class Query:
    def __init__(self, query, names):
        self.tokens = re.findall(r"'[^']*'|[!<>=]=?|-?[a-zA-Z0-9_]+|\S", query)[::-1]
        self.names = names

    def take(self, token):
        if self.tokens and self.tokens[-1] == token:
            self.tokens.pop()
            return True
        return False

    def col(self):
        name = self.tokens.pop()
        require(name in self.names)
        return name

    def atom(self):
        if self.take('NOT'):
            inner = self.atom()
            return lambda row: not inner(row)
        if self.take('('):
            inner = self.expr()
            require(self.take(')'))
            return inner
        col = self.col()
        compare = OPS[self.tokens.pop()]
        literal = self.tokens.pop()
        if literal.startswith("'") and len(literal) >= 2:
            return lambda row: compare(row[col], literal[1:-1])
        rhs = number(literal)
        return lambda row: compare(number(row[col]), rhs)

    def term(self):
        parts = [self.atom()]
        while self.take('AND'):
            parts.append(self.atom())
        return lambda row: all([part(row) for part in parts])

    def expr(self):
        terms = [self.term()]
        while self.take('OR'):
            terms.append(self.term())
        return lambda row: any([term(row) for term in terms])

    def item(self):
        if self.take('COUNT'):
            require(self.take('(') and self.take('*') and self.take(')'))
            return 'COUNT(*)'
        if self.take('SUM'):
            require(self.take('('))
            name = self.col()
            require(self.take(')'))
            return f'SUM({name})'
        return self.col()

    def execute(self, rows):
        require(self.take('SELECT'))
        items = [self.item()]
        while self.take(','):
            items.append(self.item())
        if self.take('WHERE'):
            rows = list(filter(self.expr(), rows))
        group = order = None
        if self.take('GROUP'):
            require(self.take('BY'))
            group = self.col()
        if self.take('ORDER'):
            require(self.take('BY'))
            order = self.col()
            desc = self.take('DESC')
        limit = len(rows) + 1
        if self.take('LIMIT'):
            token = self.tokens.pop()
            require(token.isdigit())
            limit = int(token)
            require(limit < 2**64)
        require(not self.tokens)
        if group or any('(' in item for item in items):
            require(all('(' in item or item == group for item in items))
            require(not order or order == group)
            groups = {} if group else {None: []}
            for row in rows:
                groups.setdefault(row.get(group), []).append(row)
            batches = list(groups.values())
        else:
            batches = [[row] for row in rows]
        if order:
            batches.sort(key=lambda batch: key(batch[0][order]), reverse=desc)
        return [items] + [[reduce_item(item, batch) for item in items]
                          for batch in batches[:limit]]


def reduce_item(item, batch):
    if item == 'COUNT(*)':
        return len(batch)
    if item.startswith('SUM('):
        total = 0
        for row in batch:
            total += number(row[item[4:-1]])
            require(-2**63 <= total < 2**63)
        return total
    return batch[0][item]


def quote(value, single):
    s = str(value)
    if (single and not s) or s.strip(' \t\r\n\v\f') != s or any(c in s for c in ',"\r\n'):
        return '"' + s.replace('"', '""') + '"'
    return s


try:
    _, filename, query = sys.argv
    with open(filename, newline='', encoding='utf8') as f:
        reader = csv.reader(f, strict=True)
        names = next(reader)
        require(names and len(set(names)) == len(names))
        require(all(re.fullmatch('[a-zA-Z_][a-zA-Z_0-9]*', name) for name in names))
        rows = [dict(zip(names, row, strict=True)) for row in reader]
    results = Query(query, names).execute(rows)
    sys.stdout.reconfigure(newline='', encoding='utf8')
    for row in results:
        print(','.join(quote(v, len(row) == 1) for v in row))
except (StopIteration, OSError, csv.Error, ValueError, KeyError, IndexError):
    sys.exit(2)
