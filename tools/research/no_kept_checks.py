# R14 §B5: đếm hàm không còn check chưa chứng minh (gritc check --checks=proven --json), theo gói không cần std.
# Dùng (từ gốc repo): python3 tools/research/no_kept_checks.py [đường-dẫn-gritc]. Số gần đúng: tên hàm lấy bằng regex.
import json, subprocess, sys, glob, os, re
G=sys.argv[1] if len(sys.argv) > 1 else "target/release/gritc"
tot_fn=0; zero=0; rows=[]
for pkg in sorted(glob.glob('./examples/*/')+glob.glob('./apps/*/')+glob.glob('./lib/*/')):
    src=os.path.join(pkg,'src')
    if not os.path.isdir(src): continue
    r=subprocess.run([G,'check',src,'--checks=proven','--json'],capture_output=True,text=True)
    try: d=json.loads(r.stdout)
    except Exception: rows.append((pkg,'no-json')); continue
    if d.get('verdict') not in ('green','yellow'): rows.append((pkg,'verdict='+str(d.get('verdict')))); continue
    c=d['checks']; per={}
    key=lambda f: f.split('::')[0]+'::'+f.split('::')[-1]
    for k in c.get('deleted',[]): per.setdefault(key(k['fn']),[0,0])[0]+=1
    for k in c.get('kept',[]): per.setdefault(key(k['fn']),[0,0])[1]+=1
    # all fns declared in sources (rough: lines with ƒ name)
    names=set()
    for f in glob.glob(src+'/*.gt'):
        mod=os.path.basename(f)[:-3]
        for m in re.finditer(r'ƒ\s+([A-Za-z_][A-Za-z0-9_]*)', open(f,encoding='utf-8').read()):
            names.add(mod+'::'+m.group(1))
    nf=len(names); nz=sum(1 for n in names if per.get(n,[0,0])[1]==0)
    nochk=sum(1 for n in names if n not in per)
    tot_fn+=nf; zero+=nz
    rows.append((os.path.basename(pkg.rstrip('/')), f'fn={nf} zero_kept={nz} (no_checks_at_all={nochk}) kept_total={sum(v[1] for v in per.values())} deleted_total={sum(v[0] for v in per.values())}'))
for r in rows: print(*r)
print('TOTAL fn',tot_fn,'zero_kept',zero)
