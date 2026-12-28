#!/usr/bin/env python3
"""So KẾT QUẢ CHẠY của thông dịch, LLVM và rustc trên chương trình ngẫu nhiên viết hai lần (Grit và Rust). Kiểm kiểu qua chưa đủ: bộ này soi mã sinh ra.

Bộ:
  drop   thứ tự và số lần hủy: move một phần, gán đè, `⏎` sớm, `⊠`/`⊡`, nhánh, `⌥` lấy tải ra khỏi enum
  num    số nguyên mọi độ rộng (quấn, bão hoà, `+?`, chia/dư số âm, ép kiểu ở biên, dịch bit), f64 với NaN/vô cực; `--risky` thêm phép có thể abort
  agg    truyền/trả struct, enum, mảng, tuple, `Option` lớn hoặc lồng nhau, qua giá trị và `&!`

Phát hiện (thoát 1): DIFF (ba bên khác nhau) hoặc `grit-rcN` (gritc hỏng). `grit-E06xx` ở `num` là Grit bác tĩnh một phép chắc chắn sai, rustc thì không: đếm riêng.
Ép số nguyên sang f64 làm mất chính xác thì Grit abort (khác `as` của Rust), nên bộ `num` chỉ ép từ ≤ 32 bit.

Dùng:  GRIT_LLVM_LIB_DIR=… GRIT_RT_LIB=… python3 tools/run_vs_rustc.py BỘ --gritc <đường dẫn> [--from 0] [--count 200] [--risky] [--keep <thư mục>]
"""
import argparse
import collections
import os
import random
import re
import subprocess
import sys
import tempfile

class DropGen:
    def __init__(s,r): s.r=r; s.n=0; s.id=0
    def nid(s): s.id+=1; return s.id%29+1
    def name(s): s.n+=1; return f'v{s.n}'
    def mk(s,t):
        if t=='G': return f'G {{ log: log, id: {s.nid()}u64 }}', f'G {{ log, id: {s.nid_last()} }}'
        if t=='P':
            a=s.mk('G'); b=s.mk('G'); return f'P {{ a: {a[0]}, b: {b[0]} }}', f'P {{ a: {a[1]}, b: {b[1]} }}'
        if t=='E':
            k=s.r.randrange(3)
            if k==0: return 'E::N','E::N'
            if k==1: a=s.mk('G'); return f'E::One({a[0]})',f'E::One({a[1]})'
            a=s.mk('G'); b=s.mk('P'); return f'E::Two({a[0]}, {b[0]})',f'E::Two({a[1]}, {b[1]})'
    def nid_last(s): return s.id%29+1
    def block(s,vars,depth,inloop,nstm):
        g=[];rs=[]
        def emit(a,b=None): g.append(a); rs.append(a if b is None else b)
        local=[]
        for _ in range(nstm):
            k=s.r.randrange(13)
            live=[v for v in vars+local if v['st']=='ok']
            own=[v for v in (local if inloop else vars+local) if v['st']=='ok']
            if k<=2:
                t=s.r.choice('GPE'); v=s.name(); mu=s.r.random()<0.5; e=s.mk(t)
                emit(f'{"μ" if mu else ""}{v} ≔ {e[0]};', f'let {"mut " if mu else ""}{v} = {e[1]};')
                local.append(dict(n=v,t=t,mu=mu,st='ok'))
            elif k==3 and own:
                v=s.r.choice(own); emit(f'eat{v["t"]}({v["n"]});'); v['st']='gone'
            elif k==4 and own:
                v=s.r.choice(own); w=s.name(); emit(f'{w} ≔ {v["n"]};', f'let {w} = {v["n"]};'); v['st']='gone'; local.append(dict(n=w,t=v['t'],mu=False,st='ok'))
            elif k==5:
                ms=[v for v in (local if inloop else vars+local) if v['mu']]
                if ms:
                    v=s.r.choice(ms); e=s.mk(v['t']); emit(f'{v["n"]} ← {e[0]};', f'{v["n"]} = {e[1]};'); v['st']='ok'; v.pop('pa',None); v.pop('pb',None)
            elif k==6:
                ps=[v for v in own if v['t']=='P']
                if ps:
                    v=s.r.choice(ps); f=s.r.choice('ab'); w=s.name()
                    emit(f'{w} ≔ {v["n"]}.{f};', f'let {w} = {v["n"]}.{f};'); v['st']='part'; v['p'+f]=1
                    local.append(dict(n=w,t='G',mu=False,st='ok'))
            elif k==7:
                ps=[v for v in (local if inloop else vars+local) if v['t']=='P' and v['mu'] and v['st'] in('ok','part')]
                if ps:
                    v=s.r.choice(ps); f=s.r.choice('ab'); e=s.mk('G')
                    emit(f'{v["n"]}.{f} ← {e[0]};', f'{v["n"]}.{f} = {e[1]};'); v.pop('p'+f,None)
                    if not v.get('pa') and not v.get('pb'): v['st']='ok'
            elif k==8 and depth<3:
                snap=vars+local
                c=s.r.choice(['flag','¬flag','flag'])
                before=[dict(v) for v in snap]
                b1=s.block(snap,depth+1,inloop,s.r.randrange(1,4))
                after1=[dict(v) for v in snap]
                for v,o in zip(snap,before): v.clear(); v.update(o)
                b2=s.block(snap,depth+1,inloop,s.r.randrange(0,3))
                for v,a in zip(snap,after1):
                    if a['st']!='ok' and v['st']=='ok': v.update(a)
                    elif a['st']!='ok' and v['st']!=a['st']: v['st']='gone'
                    elif a['st']=='part' and (a.get('pa'),a.get('pb'))!=(v.get('pa'),v.get('pb')): v['st']='gone'
                emit(f'⎇ {c} {{ {b1[0]} }} ⇝ {{ {b2[0]} }}', f'if {c.replace("¬","!")} {{ {b1[1]} }} else {{ {b2[1]} }}')
            elif k==9 and depth<2:
                i=s.name()
                snap=vars+local
                body=s.block(snap,depth+1,True,s.r.randrange(1,5))
                emit(f'⟳ {i} in 0u32..{s.r.randrange(1,4)}u32 {{ {body[0]} }}', None) if False else None
                n=s.r.randrange(1,4)
                g.append(f'⟳ {i} in 0u32..{n}u32 {{ {body[0]} }}'); rs.append(f'for {i} in 0u32..{n}u32 {{ {body[1]} }}')
            elif k==10 and inloop:
                w=s.r.choice(['⊠','⊡']); emit(f'⎇ flag {{ {w}; }}', f'if flag {{ {"break" if w=="⊠" else "continue"}; }}')
            elif k==11:
                es=[v for v in own if v['t']=='E']
                if es:
                    v=s.r.choice(es); x=s.name(); y=s.name(); z=s.name()
                    mv=s.r.randrange(3)
                    a1=[f'eatG({x});','',f'{z} ≔ {x};'][mv]; r1=[f'eatG({x});','',f'let {z} = {x};'][mv]
                    a2=[f'eatP({y});',f'eatG({x});',f'{z} ≔ {y}.b;'][mv]; r2=[f'eatP({y});',f'eatG({x});',f'let {z} = {y}.b;'][mv]
                    emit(f'⌥ {v["n"]} {{ E::N ↦ {{ }}, E::One({x}) ↦ {{ {a1} mark(log, 3u64); }}, E::Two({x}, {y}) ↦ {{ {a2} mark(log, 5u64); }}, }}',
                         f'match {v["n"]} {{ E::N => {{ }}, E::One({x}) => {{ {r1} mark(log, 3); }}, E::Two({x}, {y}) => {{ {r2} mark(log, 5); }}, }}')
                    v['st']='gone'
            elif k==12:
                if s.r.random()<0.35 and depth>0:
                    emit('⎇ flag { ⏎; }','if flag { return; }')
                else:
                    t=s.r.choice('GPE'); e=s.mk(t)
                    c=s.r.randrange(3)
                    if c==0: emit(f'eat{t}({e[0]});', f'eat{t}({e[1]});')
                    elif c==1:
                        v=s.name(); emit(f'{v} ≔ pass{t}({e[0]});', f'let {v} = pass{t}({e[1]});'); local.append(dict(n=v,t=t,mu=False,st='ok'))
                    else: emit(f'mark(log, {s.nid()}u64);', f'mark(log, {s.nid_last()});')
            s.n+=0
        for v in local:
            pass
        return ' '.join(g),' '.join(rs)
def drop_program(seed, risky):
    r=random.Random(seed); s=DropGen(r)
    fg=[];fr=[];calls_g=[];calls_r=[]
    for i in range(3):
        b=s.block([],0,False,r.randrange(5,14))
        fg.append(f"ƒ f{i}<'a>(log: &'a Cell<u64>, flag: bool) ! ∅ {{ {b[0]} mark(log, 7u64); }}")
        fr.append(f"fn f{i}<'a>(log: &'a Cell<u64>, flag: bool) {{ {b[1]} mark(log, 7); }}")
        for fl in ('true','false'):
            calls_g.append(f'f{i}(&log, {fl}); h ← h *% 1000003u64 +% log.get(); log.set(0u64);')
            calls_r.append(f'f{i}(&log, {fl}); h = h.wrapping_mul(1000003).wrapping_add(log.get()); log.set(0);')
    gp="""▢ G<'a> { log: &'a Cell<u64>, id: u64 }
⊐<'a> Drop for G<'a> { ƒ drop(&!self) ! ∅ { mark(self.log, self.id); } }
▢ P<'a> { a: G<'a>, b: G<'a> }
⊔ E<'a> { N, One(G<'a>), Two(G<'a>, P<'a>) }
ƒ mark(log: &Cell<u64>, x: u64) ! ∅ { o ≔ log.get(); log.set(o *% 31u64 +% x); }
ƒ eatG<'a>(x: G<'a>) ! ∅ { mark(x.log, 11u64); }
ƒ eatP<'a>(x: P<'a>) ! ∅ { mark(x.a.log, 13u64); }
ƒ eatE<'a>(x: E<'a>) ! ∅ { }
ƒ passG<'a>(x: G<'a>) → G<'a> ! ∅ { x }
ƒ passP<'a>(x: P<'a>) → P<'a> ! ∅ { x }
ƒ passE<'a>(x: E<'a>) → E<'a> ! ∅ { x }
"""+'\n'.join(fg)+"\nƒ main() → u64 ! ∅ { log ≔ Cell::new(0u64); μh ≔ 0u64; "+' '.join(calls_g)+" h }\n"
    rp="""#![allow(warnings)]
use std::cell::Cell;
struct G<'a> { log: &'a Cell<u64>, id: u64 }
impl<'a> Drop for G<'a> { fn drop(&mut self) { mark(self.log, self.id); } }
struct P<'a> { a: G<'a>, b: G<'a> }
enum E<'a> { N, One(G<'a>), Two(G<'a>, P<'a>) }
fn mark(log: &Cell<u64>, x: u64) { let o = log.get(); log.set(o.wrapping_mul(31).wrapping_add(x)); }
fn eatG<'a>(x: G<'a>) { mark(x.log, 11); }
fn eatP<'a>(x: P<'a>) { mark(x.a.log, 13); }
fn eatE<'a>(x: E<'a>) { }
fn passG<'a>(x: G<'a>) -> G<'a> { x }
fn passP<'a>(x: P<'a>) -> P<'a> { x }
fn passE<'a>(x: E<'a>) -> E<'a> { x }
"""+'\n'.join(fr)+'\nfn main() { let log = Cell::new(0u64); let mut h = 0u64; '+' '.join(calls_r)+' println!("{}", h); }\n'
    return gp,rp
W_={'u8':(0,255),'i8':(-128,127),'u16':(0,65535),'i16':(-32768,32767),'u32':(0,2**32-1),'i32':(-2**31,2**31-1),'u64':(0,2**64-1),'i64':(-2**63,2**63-1),'usize':(0,2**64-1),'isize':(-2**63,2**63-1),'u128':(0,2**128-1),'i128':(-2**127,2**127-1)}
def lit(r,t):
    lo,hi=W_[t]
    v=r.choice([lo,hi,lo+1,hi-1,0,1,2,3,7,max(lo,-1),max(lo,-2),r.randint(lo,hi),r.randint(lo,hi),hi//2,hi//2+1])
    return v
def L(v,t): return f'{v}{t}'
class NumGen:
    def __init__(s,r,ty): s.r=r; s.T=ty
    def atom(s,t,env):
        c=[n for n,tt in env if tt==t]
        if c and s.r.random()<0.75: n=s.r.choice(c); return n,n
        v=lit(s.r,t); return L(v,t), (f'({v}{t})')
    def expr(s,t,env,d,risky):
        r=s.r
        if d<=0 or r.random()<0.25: return s.atom(t,env)
        k=r.randrange(9)
        a=s.expr(t,env,d-1,risky); b=s.expr(t,env,d-1,risky)
        lo,hi=W_[t]; signed=lo<0
        if k<=1:
            op=r.choice(['+%','-%','*%']); m={'+%':'wrapping_add','-%':'wrapping_sub','*%':'wrapping_mul'}[op]
            return f'({a[0]} {op} {b[0]})', f'{a[1]}.{m}({b[1]})'
        if k==2:
            op=r.choice(['+^','-^','*^']); m={'+^':'saturating_add','-^':'saturating_sub','*^':'saturating_mul'}[op]
            return f'({a[0]} {op} {b[0]})', f'{a[1]}.{m}({b[1]})'
        if k==3:
            op=r.choice(['+?','-?','*?']); m={'+?':'checked_add','-?':'checked_sub','*?':'checked_mul'}[op]
            c=s.expr(t,env,d-1,risky)
            return f'(⌥ {a[0]} {op} {b[0]} {{ Some(x) ↦ x, None ↦ {c[0]} }})', f'{a[1]}.{m}({b[1]}).unwrap_or_else(|| {c[1]})'
        if k==4:
            op=r.choice(['/','%']); m='checked_div' if op=='/' else 'checked_rem'
            if risky: return f'({a[0]} {op} {b[0]})', f'ab({a[1]}.{m}({b[1]}))'
            c=s.expr(t,env,d-1,risky)
            g=f'{b[0]} != 0{t}' + (f' ∧ ¬({a[0]} == {lo}{t} ∧ {b[0]} == -1{t})' if signed else '')
            return f'(⎇ {g} {{ {a[0]} {op} {b[0]} }} ⇝ {{ {c[0]} }})', f'{a[1]}.{m}({b[1]}).unwrap_or_else(|| {c[1]})'
        if k==5:
            f=r.choice(list(W_)); e=s.expr(f,env,d-1,risky); flo,fhi=W_[f]
            if flo>=lo and fhi<=hi: return f'({e[0]} as {t})', f'({e[1]} as {t})'
            if risky: return f'({e[0]} as {t})', f'ab({t}::try_from({e[1]}).ok())'
            c=s.expr(t,env,d-1,risky)
            g=[]
            if flo<lo: g.append(f'{e[0]} >= {lo}{f}')
            if fhi>hi: g.append(f'{e[0]} <= {hi}{f}')
            return f'(⎇ {" ∧ ".join(g)} {{ {e[0]} as {t} }} ⇝ {{ {c[0]} }})', f'{t}::try_from({e[1]}).unwrap_or_else(|_| {c[1]})'
        if k==6 and t=='u32':
            f=r.choice(['band','bor','bxor','bnot','shl','shr','rotl','rotr'])
            if f=='bnot': return f'bnot({a[0]})',f'(!{a[1]})'
            if f in('band','bor','bxor'): return f'{f}({a[0]}, {b[0]})', f'({a[1]} {dict(band="&",bor="|",bxor="^")[f]} {b[1]})'
            n=r.choice([0,1,31,16,r.randrange(32)])
            if r.random()<0.5: nn=(f'{n}u32',f'{n}u32')
            else: nn=(f'({b[0]} % 32u32)',f'({b[1]} % 32)')
            m=dict(shl='wrapping_shl',shr='wrapping_shr',rotl='rotate_left',rotr='rotate_right')[f]
            return f'{f}({a[0]}, {nn[0]})', f'{a[1]}.{m}({nn[1]})'
        if k==7:
            c=s.cond(env,d-1,risky); return f'(⎇ {c[0]} {{ {a[0]} }} ⇝ {{ {b[0]} }})', f'(if {c[1]} {{ {a[1]} }} else {{ {b[1]} }})'
        if risky and k==8:
            op=r.choice('+-*'); m={'+':'checked_add','-':'checked_sub','*':'checked_mul'}[op]
            return f'({a[0]} {op} {b[0]})', f'ab({a[1]}.{m}({b[1]}))'
        return a
    def cond(s,env,d,risky):
        r=s.r; t=r.choice(s.T+['f64'])
        if t=='f64': a=s.fexpr(env,d,risky); b=s.fexpr(env,d,risky); op=r.choice(['<','>','<=','>='])
        else: a=s.expr(t,env,d,risky); b=s.expr(t,env,d,risky); op=r.choice(['<','>','<=','>=','==','!='])
        return f'{a[0]} {op} {b[0]}', f'({a[1]}) {op} ({b[1]})'
    def fexpr(s,env,d,risky):
        r=s.r
        c=[n for n,t in env if t=='f64']
        if d<=0 or r.random()<0.3:
            if c and r.random()<0.7: n=r.choice(c); return n,n
            v=r.choice(['0.0','1.0','0.5','2.0','1e308','1e-308','9.223372036854775807e18','9.223372036854776e18','4294967295.0','3.7','1e19','5e-324','0.1'])
            return f'{v}f64',f'({v}f64)'
        k=r.randrange(6)
        a=s.fexpr(env,d-1,risky); b=s.fexpr(env,d-1,risky)
        if k<=2: op=r.choice('+-*/'); return f'({a[0]} {op} {b[0]})',f'({a[1]} {op} {b[1]})'
        if k==3: return f'(-{a[0]})',f'(-{a[1]})'
        if k==4: return f'{a[0]}.sqrt()' if a[0].startswith('(') or a[0].isidentifier() else f'({a[0]}).sqrt()', f'({a[1]}).sqrt()'
        t=r.choice([x for x in s.T if x in('i8','i16','i32','u8','u16','u32')] or ['i32'])
        e=s.expr(t,env,d-1,risky); return f'({e[0]} as f64)',f'({e[1]} as f64)'
def num_program(seed, risky):
    r=random.Random(seed)
    ty=r.sample(list(W_),3)+['u32']
    s=NumGen(r,ty)
    params=[(f'p{i}',t) for i,t in enumerate(ty)]+[('q','f64')]
    envv=list(params); g=[]; rs=[]; mix=[]
    for i in range(r.randrange(4,10)):
        n=f'v{i}'
        if r.random()<0.25:
            e=s.fexpr(envv,3,risky); g.append(f'{n}: f64 ≔ {e[0]};'); rs.append(f'let {n}: f64 = {e[1]};'); envv.append((n,'f64'))
            mix.append((f'fbits({n})',f'fbits({n})'))
            mix.append((f'(⌥ {n}.to_i64() {{ Some(x) ↦ (x as i128) as i128, None ↦ 77i128 }})',f'toi({n})'))
        else:
            t=r.choice(ty); e=s.expr(t,envv,3,risky); g.append(f'{n}: {t} ≔ {e[0]};'); rs.append(f'let {n}: {t} = {e[1]};'); envv.append((n,t))
            mix.append((n,n))
    body_g=' '.join(g); body_r=' '.join(rs)
    hg=['μh ≔ 0u64;']; hr=['let mut h = 0u64;']
    for a,b in mix:
        t=next((t for n,t in envv if n==a),None)
        if t and W_[t][0]<0: a2=f'sbits({a} as i128)'; b2=f'sbits({a} as i128)'
        elif t: a2=f'ubits({a} as u128)'; b2=f'ubits({a} as u128)'
        elif a.startswith('(⌥'): a2=f'sbits({a})'; b2=f'sbits({b})'
        else: a2=a;b2=b
        hg.append(f'h ← h *% 1000003u64 +% {a2};'); hr.append(f'h = h.wrapping_mul(1000003).wrapping_add({b2});')
    sig=', '.join(f'{n}: {t}' for n,t in params)
    calls=[];callr=[]
    for c in range(3):
        args=[L(lit(r,t),t) for n,t in params[:-1]]+[r.choice(['0.0f64','1.5f64','1e300f64','3.0f64','9.223372036854775807e18f64'])]
        if r.random()<0.3: args[-1]='(0.0f64 / 0.0f64)'
        if r.random()<0.2: args[-1]='(-1.0f64 / 0.0f64)'
        calls.append(f'h ← h *% 31u64 +% f({", ".join(args)});'); callr.append(f'h = h.wrapping_mul(31).wrapping_add(f({", ".join(args)}));')
    helpers_g='''ƒ sbits(x: i128) → u64 ! ∅ { m ≔ 9223372036854775807i128; lo ≔ x % m; hi ≔ (x / m) % m; ((lo +^ 0i128) % 4611686018427387903i128 +% 4611686018427387903i128) as u64 +% (((hi % 4611686018427387903i128) +% 4611686018427387903i128) as u64) *% 7u64 }
ƒ ubits(x: u128) → u64 ! ∅ { m ≔ 18446744073709551557u128; (x % m) as u64 +% ((x / m) % m) as u64 *% 7u64 }
ƒ fbits(x: f64) → u64 ! ∅ { ⎇ x.is_nan() { 12345u64 } ⇝ { x.to_bits() } }
'''
    helpers_r='''fn sbits(x: i128) -> u64 { let m = 9223372036854775807i128; let lo = x % m; let hi = (x / m) % m; (((lo % 4611686018427387903).wrapping_add(4611686018427387903)) as u64).wrapping_add((((hi % 4611686018427387903).wrapping_add(4611686018427387903)) as u64).wrapping_mul(7)) }
fn ubits(x: u128) -> u64 { let m = 18446744073709551557u128; ((x % m) as u64).wrapping_add((((x / m) % m) as u64).wrapping_mul(7)) }
fn fbits(x: f64) -> u64 { if x.is_nan() { 12345 } else { x.to_bits() } }
fn toi(x: f64) -> i128 { let t = x.trunc(); if t >= -9223372036854775808.0 && t < 9223372036854775808.0 { t as i64 as i128 } else { 77 } }
fn ab<T>(x: Option<T>) -> T { match x { Some(v) => v, None => std::process::exit(70) } }
'''
    gp=helpers_g+f'ƒ f({sig}) → u64 ! ∅ {{ {body_g} {" ".join(hg)} h }}\nƒ main() → u64 ! ∅ {{ μh ≔ 0u64; {" ".join(calls)} h }}\n'
    rp='#![allow(warnings)]\n'+helpers_r+f'fn f({sig}) -> u64 {{ {body_r} {" ".join(hr)} h }}\nfn main() {{ let mut h = 0u64; {" ".join(callr)} println!("{{}}", h); }}\n'
    return gp,rp
PR=['u8','i16','u32','i64','u128','bool','i8','u64']
class AggGen:
    def __init__(s,r):
        s.r=r; s.defs=[]; s.n=0
        s.types=[]
        for i in range(r.randrange(2,6)):
            if r.random()<0.65:
                fs=[s.rt() for _ in range(r.randrange(1,6))]
                s.defs.append(('S',f'S{i}',fs))
            else:
                vs=[[s.rt() for _ in range(r.randrange(0,4))] for _ in range(r.randrange(2,5))]
                s.defs.append(('E',f'E{i}',vs))
            s.types.append(f'{s.defs[-1][1]}')
    def rt(s):
        r=s.r
        base=lambda: r.choice(PR+s.types*2) if s.types else r.choice(PR)
        k=r.random()
        if k<0.12: return ('A',base(),r.choice([1,2,3,5,9]))
        if k<0.2: return ('T',[base() for _ in range(r.randrange(2,4))])
        if k<0.26: return ('O',base())
        return base()
    def d(s,n): return next(x for x in s.defs if x[1]==n)
    def ty(s,t,g):
        if isinstance(t,str): return t
        if t[0]=='A': return f'[{s.ty(t[1],g)}; {t[2]}]'
        if t[0]=='T': return '('+', '.join(s.ty(x,g) for x in t[1])+')'
        return f'Option<{s.ty(t[1],g)}>'
    def val(s,t):
        r=s.r
        if isinstance(t,str):
            if t=='bool': v=r.choice(['true','false']); return v,v
            if t in PR:
                w=int(t[1:]); lo,hi=(0,2**w-1) if t[0]=='u' else (-2**(w-1),2**(w-1)-1)
                v=r.choice([lo,hi,0,1,r.randint(lo,hi),r.randint(lo,hi)]); return f'{v}{t}',f'{v}{t}'
            k,n,b=s.d(t)
            if k=='S':
                vs=[s.val(x) for x in b]
                return (f'{n} {{ '+', '.join(f'f{i}: {v[0]}' for i,v in enumerate(vs))+' }',)*1+(f'{n} {{ '+', '.join(f'f{i}: {v[1]}' for i,v in enumerate(vs))+' }',)
            i=r.randrange(len(b)); vs=[s.val(x) for x in b[i]]
            if not vs: return f'{n}::{n}v{i}',f'{n}::{n}v{i}'
            return f'{n}::{n}v{i}('+', '.join(v[0] for v in vs)+')', f'{n}::{n}v{i}('+', '.join(v[1] for v in vs)+')'
        if t[0]=='A':
            vs=[s.val(t[1]) for _ in range(t[2])]; return '['+', '.join(v[0] for v in vs)+']','['+', '.join(v[1] for v in vs)+']'
        if t[0]=='T':
            vs=[s.val(x) for x in t[1]]; return '('+', '.join(v[0] for v in vs)+')','('+', '.join(v[1] for v in vs)+')'
        if r.random()<0.3: return 'None','None'
        v=s.val(t[1]); return f'Some({v[0]})',f'Some({v[1]})'
    def fresh(s): s.n+=1; return f'x{s.n}'
    # hash function body: mix every leaf of expression e (a place) of type t
    def hfn(s,t,e,g):
        if isinstance(t,str):
            if t=='bool': return f'h ← h *% 31u64 +% (⎇ {e} {{ 3u64 }} ⇝ {{ 5u64 }});' if g else f'h = h.wrapping_mul(31).wrapping_add(if {e} {{ 3 }} else {{ 5 }});'
            if t in PR:
                if not g: return f'h = h.wrapping_mul(31).wrapping_add((({e}) as i128 as u128 % 1000000007) as u64);'
                if t[0]=='u': return f'h ← h *% 31u64 +% ((({e}) as u128 % 1000000007u128) as u64);'
                return f'h ← h *% 31u64 +% sh(({e}) as i128);'
            return f'h ← h *% 31u64 +% h_{t}(&{e});' if g else f'h = h.wrapping_mul(31).wrapping_add(h_{t}(&{e}));'
        if t[0]=='A':
            return ' '.join(s.hfn(t[1],f'{e}[{i}usize]' if g else f'{e}[{i}]',g) for i in range(t[2]))
        if t[0]=='T': return ' '.join(s.hfn(x,f'{e}.{i}',g) for i,x in enumerate(t[1]))
        x=s.fresh()
        inner=s.hfn(t[1],f'(*{x})',g)
        if g: return f'⌥ &{e} {{ Some({x}) ↦ {{ {inner} }}, None ↦ {{ h ← h *% 31u64 +% 9u64; }}, }}'
        return f'match &{e} {{ Some({x}) => {{ {inner} }}, None => {{ h = h.wrapping_mul(31).wrapping_add(9); }}, }}'
    def is_copy(s,t): return True
def agg_program(seed, risky):
    r=random.Random(seed); s=AggGen(r)
    gd=[];rd=['#[derive(Clone,Copy)]']
    rd=[]
    hg=[];hr=[]
    for k,n,b in s.defs:
        if k=='S':
            gd.append(f'▢ {n} {{ '+', '.join(f'f{i}: {s.ty(t,True)}' for i,t in enumerate(b))+f' }}\n⊐ Copy for {n} {{ }}')
            rd.append(f'#[derive(Clone,Copy)] struct {n} {{ '+', '.join(f'f{i}: {s.ty(t,False)}' for i,t in enumerate(b))+' }')
            hg.append(f'ƒ h_{n}(v: &{n}) → u64 ! ∅ {{ μh ≔ 1u64; '+' '.join(s.hfn(t,f'v.f{i}',True) for i,t in enumerate(b))+' h }')
            hr.append(f'fn h_{n}(v: &{n}) -> u64 {{ let mut h = 1u64; '+' '.join(s.hfn(t,f'v.f{i}',False) for i,t in enumerate(b))+' h }')
        else:
            gd.append(f'⊔ {n} {{ '+', '.join(f'{n}v{i}'+('('+', '.join(s.ty(t,True) for t in v)+')' if v else '') for i,v in enumerate(b))+f' }}\n⊐ Copy for {n} {{ }}')
            rd.append(f'#[derive(Clone,Copy)] enum {n} {{ '+', '.join(f'{n}v{i}'+('('+', '.join(s.ty(t,False) for t in v)+')' if v else '') for i,v in enumerate(b))+' }')
            ag=[];ar=[]
            for i,v in enumerate(b):
                xs=[s.fresh() for _ in v]
                pat=f'{n}::{n}v{i}'+('('+', '.join(xs)+')' if v else '')
                bg=' '.join(s.hfn(t,f'(*{x})',True) for t,x in zip(v,xs)); br=' '.join(s.hfn(t,f'(*{x})',False) for t,x in zip(v,xs))
                ag.append(f'{pat} ↦ {{ h ← h *% 31u64 +% {i+2}u64; {bg} }}'); ar.append(f'{pat} => {{ h = h.wrapping_mul(31).wrapping_add({i+2}); {br} }}')
            hg.append(f'ƒ h_{n}(v: &{n}) → u64 ! ∅ {{ μh ≔ 1u64; ⌥ v {{ {", ".join(ag)}, }} h }}')
            hr.append(f'fn h_{n}(v: &{n}) -> u64 {{ let mut h = 1u64; match v {{ {", ".join(ar)}, }} h }}')
    # functions
    fg=[];fr=[];mg=['μh ≔ 0u64;'];mr=['let mut h = 0u64;']
    nvars=[]
    for i in range(r.randrange(2,6)):
        t=r.choice(s.types+[('A',r.choice(s.types),3),('T',[r.choice(s.types),r.choice(PR)]),('O',r.choice(s.types))])
        v=s.val(t); name=f'b{i}'
        mg.append(f'μ{name}: {s.ty(t,True)} ≔ {v[0]};'); mr.append(f'let mut {name}: {s.ty(t,False)} = {v[1]};')
        nvars.append((name,t))
    for j in range(r.randrange(3,9)):
        name,t=r.choice(nvars); T=s.ty(t,True); Tr=s.ty(t,False)
        k=r.randrange(6); f=f'f{j}'
        other=s.val(t)
        if k==0:
            fg.append(f'ƒ {f}(x: {T}, n: u32) → {T} ! ∅ ↓ n {{ ⎇ n == 0u32 {{ x }} ⇝ {{ {f}(x, n - 1u32) }} }}'); fr.append(f'fn {f}(x: {Tr}, n: u32) -> {Tr} {{ if n == 0 {{ x }} else {{ {f}(x, n-1) }} }}')
            mg.append(f'{name} ← {f}({name}, 3u32);'); mr.append(f'{name} = {f}({name}, 3);')
        elif k==1:
            fg.append(f'ƒ {f}(x: {T}, y: {T}, c: bool) → ({T}, {T}) ! ∅ {{ ⎇ c {{ (y, x) }} ⇝ {{ (x, y) }} }}'); fr.append(f'fn {f}(x: {Tr}, y: {Tr}, c: bool) -> ({Tr}, {Tr}) {{ if c {{ (y, x) }} else {{ (x, y) }} }}')
            c=r.choice(['true','false']); p=f'p{j}'
            mg.append(f'{p} ≔ {f}({name}, {other[0]}, {c}); {name} ← {p}.{r.randrange(2) if False else 0};'); mr.append(f'let {p} = {f}({name}, {other[1]}, {c}); {name} = {p}.0;')
        elif k==2:
            fg.append(f'ƒ {f}(x: &!{T}, y: {T}) → {T} ! ∅ {{ o ≔ *x; *x ← y; o }}'); fr.append(f'fn {f}(x: &mut {Tr}, y: {Tr}) -> {Tr} {{ let o = *x; *x = y; o }}')
            o=f'o{j}'
            mg.append(f'{o} ≔ {f}(&!{name}, {other[0]}); h ← h *% 37u64 +% 1u64; '+s.hfn(t,o,True)); mr.append(f'let {o} = {f}(&mut {name}, {other[1]}); h = h.wrapping_mul(37).wrapping_add(1); '+s.hfn(t,o,False))
        elif k==3:
            arr=f'r{j}'
            mg.append(f'μ{arr} ≔ [{name}, {other[0]}, {name}]; k{j} ≔ {r.randrange(3)}usize; {arr}[k{j}] ← {other[0]}; {name} ← {arr}[(k{j} + 1usize) % 3usize];'); mr.append(f'let mut {arr} = [{name}, {other[1]}, {name}]; let k{j} = {r.randrange(3)}usize; {arr}[k{j}] = {other[1]}; {name} = {arr}[(k{j} + 1) % 3];')
            # keep identical index
            x=re.search(r'= (\d)usize',mr[-1]).group(1); mg[-1]=re.sub(r'≔ \d+usize',f'≔ {x}usize',mg[-1])
        elif k==4 and isinstance(t,str) and s.d(t)[0]=='S':
            b=s.d(t)[2]; i=r.randrange(len(b)); nv=s.val(b[i])
            fg.append(f'ƒ {f}(x: &!{T}, v: {s.ty(b[i],True)}) ! ∅ {{ x.f{i} ← v; }}'); fr.append(f'fn {f}(x: &mut {Tr}, v: {s.ty(b[i],False)}) {{ x.f{i} = v; }}')
            mg.append(f'{f}(&!{name}, {nv[0]});'); mr.append(f'{f}(&mut {name}, {nv[1]});')
        else:
            fg.append(f'ƒ {f}(a: u8, x: {T}, b: i64, y: {T}, c: u128, z: {T}, d: bool) → {T} ! ∅ {{ ⎇ d ∧ a > 1u8 {{ x }} ⇝ ⎇ b > 0i64 {{ y }} ⇝ {{ z }} }}'); fr.append(f'fn {f}(a: u8, x: {Tr}, b: i64, y: {Tr}, c: u128, z: {Tr}, d: bool) -> {Tr} {{ if d && a > 1 {{ x }} else if b > 0 {{ y }} else {{ z }} }}')
            o2=s.val(t); a=r.randrange(4); b=r.choice([-1,1]); d=r.choice(['true','false'])
            mg.append(f'{name} ← {f}({a}u8, {other[0]}, {b}i64, {name}, 5u128, {o2[0]}, {d});'); mr.append(f'{name} = {f}({a}, {other[1]}, {b}, {name}, 5, {o2[1]}, {d});')
        mg.append(s.hfn(t,name,True)); mr.append(s.hfn(t,name,False))
    sh='ƒ sh(x: i128) → u64 ! ∅ { (x % 1000000007i128 +% 1000000007i128) as u64 }\n'
    gp=sh+'\n'.join(gd+hg+fg)+'\nƒ main() → u64 ! ∅ { '+' '.join(mg)+' h }\n'
    # rust i128 cast of u128 keeps value mod 2^128
    rp='#![allow(warnings)]\n'+'\n'.join(rd+hr+fr)+'\nfn main() { '+' '.join(mr)+' println!("{}", h); }\n'
    return gp,fix_rust(rp)
RM='''trait H { fn h(self)->u64; }
macro_rules! imp_u { ($($t:ty)*) => {$(impl H for $t { fn h(self)->u64 { ((self as u128) % 1000000007) as u64 } })*} }
macro_rules! imp_i { ($($t:ty)*) => {$(impl H for $t { fn h(self)->u64 { (((self as i128) % 1000000007 + 1000000007)) as u64 } })*} }
imp_u!(u8 u32 u64 u128); imp_i!(i8 i16 i64);
'''
def fix_rust(rp):
    rp=rp.replace('h.wrapping_mul(31).wrapping_add(((','h.wrapping_mul(31).wrapping_add(H::h(((')
    rp=rp.replace(') as i128 as u128 % 1000000007) as u64);','))));')
    return rp.replace('#![allow(warnings)]\n','#![allow(warnings)]\n'+RM)


SUITES = {"drop": drop_program, "num": num_program, "agg": agg_program}


WAYS = [(b, c) for b in ("interpreter", "llvm") for c in ("all", "proven")]


def run(gritc, out, suite, seed, risky):
    grit, rust = SUITES[suite](seed, risky)
    # tên tệp là tên module của Grit: không được trùng tên biến trong chương trình
    gt, rs, exe = (os.path.join(out, n) for n in ("prog.gt", "prog.rs", "prog_rs"))
    for path, src in ((gt, grit), (rs, rust)):
        with open(path, "w", encoding="utf-8") as f:
            f.write(src)
    q = subprocess.run(["rustc", "--edition", "2021", "-A", "warnings", "-o", exe, rs], capture_output=True, text=True)
    if q.returncode:
        return "rustc-reject", q.stderr[:900]
    try:
        q = subprocess.run([exe], capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        return "timeout-rustc", ""
    # chỉ mã 70 (hàm `ab`) là abort chủ đích; panic hay tín hiệu của bản Rust là lỗi bộ sinh, không được tính là khớp
    if q.returncode not in (0, 70):
        return "rust-crash", q.stderr[:900]
    want = "abort" if q.returncode else q.stdout.strip()
    got = []
    for backend, checks in WAYS:
        try:
            q = subprocess.run([gritc, "run", gt, "--edition=2", f"--backend={backend}", f"--checks={checks}"], capture_output=True, text=True, timeout=60)
        except subprocess.TimeoutExpired:
            return f"timeout-{backend}-{checks}", ""
        o = q.stdout + q.stderr
        m = re.search(r"main trả về (?:Int\()?(\d+)", o)
        if m:
            got.append(m.group(1))
        elif q.returncode == 70:
            got.append("abort")
        else:
            e = re.search(r"error\[(E\d+)\]: .*\n(.*\n){0,5}", o)
            return "grit-" + (e.group(1) if e else f"rc{q.returncode}"), o[:1200]
    if got != [want] * len(WAYS):
        return "DIFF", f"rustc {want}, " + ", ".join(f"{b}/{c} {g}" for (b, c), g in zip(WAYS, got))
    return ("ok-abort" if want == "abort" else "ok"), ""


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("suite", choices=sorted(SUITES))
    ap.add_argument("--gritc", required=True)
    ap.add_argument("--from", dest="start", type=int, default=0)
    ap.add_argument("--count", type=int, default=200)
    ap.add_argument("--risky", action="store_true")
    ap.add_argument("--keep")
    a = ap.parse_args()
    if a.count < 1:
        ap.error("--count phải ≥ 1: không chạy ca nào thì không được tính là đạt")
    out = a.keep or tempfile.mkdtemp(prefix="run_vs_rustc_")
    os.makedirs(out, exist_ok=True)
    count, seen, found = collections.Counter(), collections.Counter(), 0
    for seed in range(a.start, a.start + a.count):
        kind, detail = run(a.gritc, out, a.suite, seed, a.risky)
        count[kind] += 1
        static = kind in ("grit-E0601", "grit-E0602", "grit-E0604") and a.suite == "num"
        if not kind.startswith("ok") and not static:
            found += 1
            if seen[kind] < 2:
                seen[kind] += 1
                print("== seed", seed, kind, detail, flush=True)
    print(dict(count))
    print("thư mục:", out)
    # gritc bác tĩnh mọi ca thì chẳng so được gì
    if not count["ok"] and not count["ok-abort"]:
        found += 1
    sys.exit(1 if found else 0)


if __name__ == "__main__":
    main()
