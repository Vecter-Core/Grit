import json
import re
import sys
import tomllib
from pathlib import Path


def check(v):
    if isinstance(v, list):
        for item in v:
            check(item)
    elif type(v) not in (int, str, bool):
        raise ValueError


def compact(s):
    # tomllib đã kiểm cú pháp. Chỉ giữ token thuộc tập con.
    tokens = []
    while s and not s.startswith('#'):
        m = re.match(r'"(?:[^"\\]|\\.)*"|[+-]?[0-9][0-9_]*|true|false|[][ ,]', s)
        if not m:
            raise ValueError
        word = m[0]
        if word[0] in '+-0123456789':
            word = word.removeprefix('+').replace('_', '')
        if word == ']' and tokens and tokens[-1] == ',':
            tokens.pop()
        tokens.append(word)
        s = s[m.end():].lstrip()
    return ''.join(tokens)


def run(filename, path=None):
    source = Path(filename).read_bytes().decode()
    tomllib.loads(source)
    result = []
    values = {}
    table = ''
    for line in source.split('\n'):
        s = line.strip()
        if not s or s.startswith('#'):
            continue
        if s.startswith('['):
            table = re.fullmatch(r'\[\s*([\w.-]+)\s*\]\s*(?:#.*)?', s, re.ASCII)[1]
            result.append(f'[{table}]')
        else:
            key, value = s.split('=', 1)
            key = key.strip()
            if not re.fullmatch(r'[\w-]+', key, re.ASCII):
                raise ValueError
            value = value.lstrip()
            token = compact(value)
            check(json.loads(token))
            values[(table + '.' if table else '') + key] = token
            result.append(f'{key} = {token}')
    if path is not None:
        key, *indices = path.split('[')
        token = values[key]
        for part in indices:
            if not re.fullmatch(r'[0-9]+\]', part) or not token.startswith('['):
                sys.exit(1)
            pos = 1
            for index in range(int(part[:-1]) + 1):
                if token[pos] == ']':
                    sys.exit(1)
                begin = pos
                _, pos = json.JSONDecoder().raw_decode(token, pos)
                if token[pos] == ']':
                    if index != int(part[:-1]):
                        sys.exit(1)
                    break
                pos += 1
            token = token[begin:pos].removesuffix(',')
        result = [token]
    sys.stdout.buffer.write(''.join(s + '\n' for s in result).encode())


try:
    run(*sys.argv[1:])
except KeyError:
    sys.exit(1)
except (ValueError, TypeError, OSError):
    sys.exit(2)
