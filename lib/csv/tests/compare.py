"""python3 lib/csv/tests/compare.py /path/to/gritc"""
import csv
import io
import random
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

lib = Path(__file__).resolve().parents[2]
rng = random.Random(712934)
with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    for package in ('std', 'csv'):
        shutil.copytree(lib / package / 'src', root, dirs_exist_ok=True)
    (root / 'main.gt').write_text('''ƒ main() ! {io,mem,div} {
  env ≔ root_env();
  a ≔ Arena::new();
  μv ≔ Vec::new(&a);
  parts ≔ [env.arg(1usize).as_bytes(),env.arg(2usize).as_bytes(),env.arg(3usize).as_bytes()];
  n ≔ ⎇ env.arg_count() == 4usize { 1usize } ⇝ { 3usize };
  csv::write_record_into(&!v,&parts[..n],44u8);
  t ≔ ⌥ csv::parse(&a,v.as_slice(),44u8) { Ok(x) ↦ x, Err(_) ↦ core::exit(2u32) };
  ⎇ csv::records(&t) ≠ 1usize ∨ csv::fields(&t,0usize) ≠ n { core::exit(3u32) } ⇝ { }
  μi ≔ 0usize;
  ⟳ i < n ↓ n - i {
    ⎇ ¬csv::field_eq(&t,0usize,i,env.arg(i+1)) { core::exit(4u32) } ⇝ { }
    i ← i+1;
  }
  root_out().write_bytes(v.as_slice());
}''')
    exe = root / 'probe.exe'
    subprocess.run([sys.argv[1], 'build', root, '--backend=llvm', '-o', exe], check=True)
    for i in range(600):
        row = [''.join(rng.choices('abẾ,"\r\n', k=rng.randrange(10))) for _ in range(3)]
        if i % 2 == 0:
            row = ['' if i % 6 == 0 else row[0]]
        args = row + (['', ''] if len(row) == 1 else ['three'])
        actual = subprocess.check_output([exe, *args])
        expected = io.StringIO(newline='')
        csv.writer(expected).writerow(row)
        assert actual == expected.getvalue().encode(), (row, actual)
        assert list(csv.reader(io.StringIO(actual.decode(), newline=''))) == [row]
    print('CSV 600 rows')
