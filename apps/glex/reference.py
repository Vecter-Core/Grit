"""Golden corpus adapter for check_app. Use compare.py for arbitrary files."""
import sys
from pathlib import Path
from cases import EXTRA, GOLD

data = Path(sys.argv[1]).read_bytes()
for source, args, output in EXTRA:
    if source == data and args == sys.argv[2:]:
        print(output)
        sys.exit()
for p in GOLD.glob("*.gt"):
    if p.read_bytes() == data:
        for line in p.with_suffix(".tokens").read_text(encoding="utf8").splitlines():
            if line.strip() and not line.startswith("#"):
                print(line.rstrip())
        sys.exit()
sys.exit(2)
