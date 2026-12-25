"""python3 lib/toml/tests/compare.py /path/to/gritc (Python 3.11+)."""
import json
import random
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

lib = Path(__file__).resolve().parents[2]
rng = random.Random(2512)

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    for package in ('std', 'json', 'toml'):
        shutil.copytree(lib / package / 'src', root, dirs_exist_ok=True)
    main = lib.parent / 'apps/tomlq/src/main.gt'
    (root / 'main.gt').write_text(main.read_text().replace(
        'toml::read(&a, text.as_str(), false)', 'toml::parse(&a, text.as_str())'))
    exe = root / 'probe.exe'
    subprocess.run([sys.argv[1], 'build', root, '--backend=llvm', '-o', exe], check=True)

    def run(src, *query):
        (root / 'in').write_text(src, encoding='utf8', newline='')
        return subprocess.run([exe, 'in', *query], cwd=root, capture_output=True)

    for i in range(600):
        values = [rng.randint(-10**12, 10**12), rng.random(), rng.choice([True, False]),
                  ''.join(rng.choices('aẾ #"\\\n', k=rng.randrange(20))), [], [i, -i]]
        rng.shuffle(values)
        raw = json.dumps(values, ensure_ascii=False)[:-1] + ',+1_234.5_6e-0_2,]'
        src = f'id={i}\r\n[a.b{i}] # test\nx={raw} # end\n'
        expected = tomllib.loads(src)
        result = run(src)
        assert result.returncode == 0 and tomllib.loads(result.stdout.decode()) == expected, (src, result)
        k = rng.randrange(7)
        hit = run(src, f'a.b{i}.x[{k}]')
        assert hit.returncode == 0 and json.loads(hit.stdout) == expected['a'][f'b{i}']['x'][k]
    bad = ['01', '1.', '1._2', '1e', '+', '1e+_3', '2__1', 'truee', 'null', '[,]',
           '[1,,]', '[1 2]', '"abc', r'"\/"', r'"\uD800"', '1\nx=2', '1\n[a.x]', '1\r']
    for value in bad:
        src = '[a]\nx=' + value
        try:
            tomllib.loads(src)
        except tomllib.TOMLDecodeError:
            result = run(src)
            assert result.returncode == 2 and not result.stdout and min(map(int, result.stderr.split(b':'))) > 0, result
        else:
            raise AssertionError(src)
    unsupported = ['"x"=1', 'a.b=1', '[a . b]', 'x={a=1}', '[[a]]',
                   'x=2000-01-01', 'x=0x10', 'x=inf', 'x=nan', "x='text'",
                   'x="""a\nb"""', 'x=[1,\n2]', 'x="a\tb"', r'x="\U00000041"']
    for src in unsupported:
        tomllib.loads(src)
        result = run(src)
        assert result.returncode == 2 and result.stderr and not result.stdout, result
    print('TOML', 600, 'valid + lookups,', len(bad), 'invalid,',
          len(unsupported), 'documented exclusions')
