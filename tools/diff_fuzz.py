#!/usr/bin/env python3
"""Săn lỗi độ đúng bằng so sánh: sinh chương trình Grit theo hạt giống rồi chạy chúng theo nhiều cách, kết quả phải như nhau.

Dùng:  python3 tools/diff_fuzz.py BỘ [--from N] [--count N] [--gritc ĐƯỜNG_DẪN] [--llvm-every N] [--baseline ĐƯỜNG_DẪN] [--keep THƯ_MỤC]

Bộ sinh:
  slice      trường struct kiểu lát, mượn lại, chỉ số, `⊲` theo từng đường
  edge       số nguyên sát biên các kiểu và `⊲` có `∨`
  trait      hai tệp: phương thức mặc định, generic, `Vec`, `&str`
  mutref     struct đổi qua `&!self`, `Text`, `HashMap` của std
  recursion  đệ quy theo độ dài lát (`↓ a.len()`): chương trình được nhận thì không được cạn nhiên liệu
  loops      vòng `⟳` với `⊠`, `⊡`, `↓` và thân có thể không dừng: cùng luật với recursion
  drain      vòng rút `Vec`, độ dài đo qua tham chiếu có thể trỏ `Vec` khác (ADR-M8-32, FB-DRAIN-2): cùng luật với recursion

  secret     Secret trong biến, enum, struct, Option, Result: move, trả về, ghi đè, vòng lặp, `?`, generic, Owned

  flow       `⊠`, `⊡`, `↓`, `⏎`, hằng `□`, `■` tĩnh, `Cell`, `Drop`, mẫu hoặc/khoảng/struct/guard, `+^`/`+?`, `i128`, `?`,
             `⟳ x in` mảng và `char`, `[v; n]`: những cấu trúc mà bảng phủ 2026-12-27 thấy chưa từng được so khi xoá check

Phát hiện (thoát 1):
  DIFF     `--checks=proven` cho kết quả khác `--checks=all` (một kiểm tra bị bỏ sai)
  BACKEND  LLVM và thông dịch thoát khác nhau
  ICE      lỗi nội bộ (thoát 2, 3, 101 hoặc chết vì tín hiệu)
  FUEL     (bộ recursion, loops và drain) chương trình được nhận mà cạn nhiên liệu: xem tay, đệ quy luỹ thừa cũng ra mã này
  WIPE     (chỉ bộ secret) exe `dev` và `release-o2` báo số lần/byte xoá Secret khác nhau. Bộ này KHÔNG kiểm được một ô
           bị bỏ xoá ở cả hai hồ sơ (cùng lấy từ MIR).
Cạn nhiên liệu hoặc quá giờ ở lần chạy `--checks=all` được đếm riêng (`fuel`, `timeout`), không coi là phát hiện; chỉ `proven`
(hoặc LLVM) không kết thúc trong khi bên kia kết thúc thì là phát hiện.
`--baseline` (bộ recursion): bỏ qua chương trình bản cũ đã nhận, chỉ soi phần mới được nhận.
LLVM cần `GRIT_LLVM_LIB_DIR` và `GRIT_RT_LIB` như khi chạy `gritc run`; tắt bằng `--llvm-every 0`.
"""
import argparse, collections, glob, os, random, re, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FUEL, ABORT, RED, TIMEOUT = 71, 70, 1, "timeout"
FINDINGS = ("DIFF", "BACKEND", "ICE", "FUEL", "WIPE")


# ---------------------------------------------------------------- bộ slice
def _s_idx(R): return R.choice(['0usize','1usize','i','i + 1usize','s.i','s.i + 1usize','s.d.len()','s.d.len() - 1usize','n','n - 1usize','s.d.len() / 2usize','j','k'])
def _s_cond(R):
    c=lambda: R.choice(['i < s.d.len()','s.i < s.d.len()','i < n','s.i < n','n <= s.d.len()','n == s.d.len()','i + 1usize < s.d.len()','s.d.len() > 0usize','x < 10u64','x > 250u64','i == 0usize','s.i <= s.d.len()','i <= s.i','j < s.d.len()','k < n','b < 200u8','b > 0u8','i > 0usize','s.d.len() > i'])
    return c() if R.random()<0.7 else f'{c()} ∧ {c()}'
def _s_stmt(R,d):
    r=R.random()
    if r<0.07: return R.choice([f's.d ← &s.d[{_s_idx(R)}..];',f's.d ← &s.d[..{_s_idx(R)}];','s.d ← &s.d[..0usize];','s.d ← e;'])
    if r<0.14: return f's.i ← {_s_idx(R)};'
    if r<0.18: return R.choice(['shrink(s);','bump(s);','touch(s);'])
    if r<0.30: return f'r ← r / 2u64 + s.d[{_s_idx(R)}];'
    if r<0.34: return f'r ← r / 2u64 + e[{_s_idx(R)}];'
    if r<0.38: return f'i ← {_s_idx(R)};'
    if r<0.42: return f'n ← {R.choice(["s.d.len()","s.i","i","0usize","n + 1usize","n - 1usize"])};'
    if r<0.47: return R.choice(['b ← b + 1u8;','b ← b - 1u8;','b ← b + 100u8;','b ← x as u8;','b ← b / 2u8;','b ← b * 2u8;','x ← x + 1u64;','x ← x - 1u64;','r ← r + b as u64;','r ← r + x;','i ← i - 1usize;'])
    if r<0.62 and d<2: return f'⎇ {_s_cond(R)} {{ {_s_stmt(R,d+1)} {_s_stmt(R,d+1)} }} ⇝ {{ {_s_stmt(R,d+1)} }}'
    if r<0.67 and d<2: return f'⟳ j{d} in 0usize..{R.choice(["s.d.len()","n","e.len()","s.i"])} {{ j ← j{d}; {_s_stmt(R,d+1)} {_s_stmt(R,d+1)} }}'
    if r<0.71 and d<2: return f'⟳ k < {R.choice(["s.d.len()","n","s.i"])} {{ {_s_stmt(R,d+1)} k ← k + 1usize; }}'
    if r<0.75 and d>0: return f'⏎ {_s_ret(R)};'
    if r<0.80: return f'⎇ {_s_cond(R)} {{ r ← r / 2u64 + s.d[{_s_idx(R)}]; }}'
    if r<0.83: return f'm ← {R.choice(["s.i","x as usize","i","n"])};'
    return f'⎇ {_s_cond(R)} {{ {_s_stmt(R,2)} }}'
def _s_ret(R): return R.choice(['r','x','i as u64','n as u64','b as u64','s.d.len() as u64','s.i as u64','0u64','3u64','r % 4u64','x % 6u64'])
def _s_post(R):
    if R.random()<0.45: return ''
    return '⊲ '+R.choice(['result <= 5u64','result <= x','result == x ∨ result <= 3u64','result < 256u64','result <= i0 as u64','result <= x ∨ result == 0u64','result < 1000u64','result <= s.d.len() as u64','result >= x','result == 0u64 ∨ result <= i0 as u64'])
def _s_prog(seed):
    R=random.Random(seed)
    body=' '.join(_s_stmt(R,0) for _ in range(R.randint(2,6)))
    tail=_s_ret(R) if R.random()<0.7 else f'⎇ {_s_cond(R)} {{ {_s_ret(R)} }} ⇝ {{ {_s_ret(R)} }}'
    return ("▢ S<'a> { d: &'a [u64], i: usize }\n"
      "ƒ shrink<'a>(s: &!S<'a>) ! ∅ { s.d ← &s.d[..0usize]; }\n"
      "ƒ bump<'a>(s: &!S<'a>) ! ∅ { s.i ← 9usize; }\n"
      "ƒ touch<'a>(s: &!S<'a>) ! ∅ { ⎇ s.d.len() > 1usize { s.d ← &s.d[1usize..]; } }\n"
      f"ƒ f<'a>(s: &!S<'a>, e: &'a [u64], i0: usize, x0: u64) → u64 ! ∅ {_s_post(R)} {{\n"
      "μi ≔ i0; μx ≔ x0; μr ≔ 0u64; μn ≔ s.d.len(); μb ≔ x0 as u8; μj ≔ 0usize; μk ≔ 0usize; μm ≔ 0usize;\n"
      f"{body}\n{tail}\n}}\n")
def _s_mains(R,p):
    for _ in range(6):
        a=', '.join(f'{R.choice([0,1,2,3,7,200,255])}u64' for _ in range(R.randint(1,5)))
        e=', '.join(f'{R.randint(0,9)}u64' for _ in range(R.randint(1,5)))
        yield p+f"ƒ main() → u64 ! ∅ {{ a ≔ [{a}]; c ≔ [{e}]; μs ≔ S {{ d: &a[..], i: {R.randint(0,4)}usize }}; f(&!s, &c[..], {R.choice([0,1,2,3,5])}usize, {R.choice([0,1,3,5,9,199,255,256])}u64) }}\n"
def gen_slice(seed):
    return {}, list(_s_mains(random.Random(seed + 1), _s_prog(seed)))

# ---------------------------------------------------------------- bộ edge
def _e_type(R): return R.choice(['u8','i8','u32','i32','u64'])
def _e_lit(R,t):
    v={'u8':[0,1,2,3,100,127,128,254,255],'i8':[0,1,2,100,126,127],'u32':[0,1,2,100,4294967295,4294967294],'i32':[0,1,2,100,2147483647],'u64':[0,1,2,100,18446744073709551615]}[t]
    return f'{R.choice(v)}{t}'
def _e_atom(R,t): return R.choice(['a','b','x','y',_e_lit(R,t),_e_lit(R,t)])
def _e_expr(R,t):
    r=R.random()
    if r<0.45: return _e_atom(R,t)
    if r<0.9: return f'{_e_atom(R,t)} {R.choice(["+","-","*","/","%","+","-"])} {_e_atom(R,t)}'
    return f'({_e_atom(R,t)} - {_e_atom(R,t)}) / 2{t}'
def _e_cond(R,t): 
    c=lambda: f'{_e_atom(R,t)} {R.choice(["<","<=",">",">=","==","≠"])} {_e_expr(R,t) if R.random()<0.3 else _e_atom(R,t)}'
    return c() if R.random()<0.7 else f'{c()} {R.choice(["∧","∨"])} {c()}'
def _e_stmt(R,t,d,ret):
    r=R.random()
    if r<0.35: return f'{R.choice("xy")} ← {_e_expr(R,t)};'
    if r<0.55 and d<2: return f'⎇ {_e_cond(R,t)} {{ {_e_stmt(R,t,d+1,ret)} {_e_stmt(R,t,d+1,ret)} }} ⇝ {{ {_e_stmt(R,t,d+1,ret)} }}'
    if r<0.65 and d<2: return f'⎇ {_e_cond(R,t)} {{ {_e_stmt(R,t,d+1,ret)} }}'
    if r<0.75 and d>0: return f'⏎ {_e_atom(R,t)};'
    if r<0.83 and d<2: return f'⟳ x < {_e_atom(R,t)} {{ x ← x + {R.choice(["1"+t,"2"+t,"b"])}; {_e_stmt(R,t,2,ret)} }}'
    if r<0.89 and d<2: return f'⟳ y > {_e_atom(R,t)} {{ y ← y {R.choice(["- 1"+t,"/ 2"+t,"- b"])}; }}'
    if r<0.93 and d<2: return f'⟳ i{d} in 0usize..3usize {{ {_e_stmt(R,t,d+1,ret)} }}'
    return f'x ← {_e_expr(R,t)};'
def _e_clause(R,t):
    c=lambda: f'result {R.choice(["<","<=",">",">=","==","≠"])} {R.choice(["a","b",_e_lit(R,t),"a + b" if R.random()<0.5 else "a","a - b" if R.random()<0.5 else "b"])}'
    r=R.random()
    if r<0.5: return c()
    if r<0.85: return f'{c()} ∨ {c()}'
    return f'{c()} ∨ {c()} ∨ {c()}'
def _e_prog(seed):
    R=random.Random(seed); t=_e_type(R)
    pre=f'⊳ a <= {_e_lit(R,t)} ' if R.random()<0.25 else ''
    posts=' '.join(f'⊲ {_e_clause(R,t)}' for _ in range(R.choice([1,1,1,2])))
    body=' '.join(_e_stmt(R,t,0,None) for _ in range(R.randint(0,4)))
    tail=_e_atom(R,t) if R.random()<0.4 else f'⎇ {_e_cond(R,t)} {{ {_e_atom(R,t)} }} ⇝ {{ {_e_atom(R,t)} }}'
    return t,(f"ƒ f(a: {t}, b: {t}) → {t} ! {{div}} {pre}{posts} {{\n μx ≔ a; μy ≔ b;\n {body}\n {tail}\n}}\n")
def _e_mains(R,tp):
    t,p=tp
    for _ in range(8):
        yield p+f"ƒ main() → {t} ! {{div}} {{ f({_e_lit(R,t)}, {_e_lit(R,t)}) }}\n"
def gen_edge(seed):
    return {}, list(_e_mains(random.Random(seed + 1), _e_prog(seed)))

# ---------------------------------------------------------------- bộ trait
def _t_idx(R,sl='a'): return R.choice(['0usize','1usize','i','i + 1usize','n','n - 1usize',f'{sl}.len()',f'{sl}.len() - 1usize',f'{sl}.len() / 2usize','j','i - 1usize','k'])
def _t_cmp(R,sl='a'):
    return R.choice([f'i < {sl}.len()',f'i + 1usize < {sl}.len()',f'n <= {sl}.len()',f'n < {sl}.len()',f'j < {sl}.len()',f'{sl}.len() > 0usize','i > 0usize','x < 100u64','i < n','k < n',f'i <= {sl}.len()','n > 0usize'])
def _t_cond(R,sl='a'): return _t_cmp(R,sl) if R.random()<0.7 else f'{_t_cmp(R,sl)} {R.choice(["∧","∨"])} {_t_cmp(R,sl)}'
def _t_bound(R): return R.choice(['result <= 1000u64','result < 300u64','result <= x','result == x ∨ result < 256u64','result >= x','result != 7u64'.replace('!=','≠'),'result <= x + 10u64','result <= i as u64 ∨ result < 300u64'])
def _t_post(R): return f'⊲ {_t_bound(R)}' if R.random()<0.45 else ''
def _t_stmt(R,d,kind):
    sl='v.as_slice()' if kind=='vec' else 'a'
    r=R.random()
    acc=lambda e: R.choice([f'r ← r / 2u64 + {e};',f'r ← {e};',f'r ← r + {e};'])
    if r<0.20:
        return acc(f'v.as_slice()[{_t_idx(R,"v")}]' if kind=='vec' else f'a[{_t_idx(R)}]')
    if r<0.30:
        if kind=='vec': return R.choice(['v.push(x);','v.push(i as u64);',f'v.truncate({_t_idx(R,"v")});','n ← v.len();'])
        return R.choice([acc(f'b[{_t_idx(R,"b")}] as u64'),f'mm ← s.slice({_t_idx(R,"s")}, {_t_idx(R,"s")}).len();',acc('s.len() as u64'),f't ← s.slice(0usize, {_t_idx(R,"s")}).as_bytes().len();'])
    if r<0.36 and kind!='vec': return acc(R.choice([f'q.get({_t_idx(R)})',f'q.two({_t_idx(R)})',f'q.sum({_t_idx(R)})',f'use_two(&q, {_t_idx(R)})',f'pick(a, {_t_idx(R)})']))
    if r<0.46: return R.choice([f'i ← {_t_idx(R,"v" if kind=="vec" else "a")};',f'n ← {_t_idx(R,"v" if kind=="vec" else "a")};',f'k ← {R.choice(["i","n","0usize","k + 1usize"])};','x ← x + 1u64;','i ← i + 1usize;','n ← n - 1usize;'])
    L='v' if kind=='vec' else R.choice(['a','a','b'] if kind!='vec' else ['v'])
    if r<0.62 and d<2: return f'⎇ {_t_cond(R,L)} {{ {_t_stmt(R,d+1,kind)} {_t_stmt(R,d+1,kind)} }} ⇝ {{ {_t_stmt(R,d+1,kind)} }}'
    if r<0.70 and d<2: return f'⟳ j{d} in 0usize..{R.choice([f"{L}.len()","n","3usize"])} {{ j ← j{d}; {_t_stmt(R,d+1,kind)} {_t_stmt(R,d+1,kind)} }}'
    if r<0.76 and d<2: return f'⟳ k < {R.choice([f"{L}.len()","n"])} ∧ k < 20usize {{ {_t_stmt(R,d+1,kind)} k ← k + 1usize; }}'
    if r<0.81 and d>0: return f'⏎ {R.choice(["r","x","i as u64","n as u64"])};'
    return f'⎇ {_t_cond(R,L)} {{ {_t_stmt(R,2,kind)} }}'
def _t_body(R,kind): return ' '.join(_t_stmt(R,0,kind) for _ in range(R.randint(2,5)))
def _t_prog(seed):
    R=random.Random(seed)
    two=R.choice(['self.get(i) / 2u64 + self.get(i + 1usize) / 2u64','⎇ i + 1usize < self.len() { self.at(i + 1usize) } ⇝ { 0u64 }','⎇ i < self.len() { self.at(i) } ⇝ { 0u64 }','self.at(i)'])
    get=R.choice(['⎇ i < self.d.len() { self.d[i] } ⇝ { 0u64 }','self.d[i]','⎇ i <= self.d.len() { self.d[i] } ⇝ { 0u64 }','⎇ i < self.d.len() { self.d[i] } ⇝ { self.d[0usize] }'])
    m=("◈ ▢ R<'a> { ◈ d: &'a [u64] }\n"
       "◈ ⊏ Sh {\n ƒ get(&self, i: usize) → u64 ! ∅;\n ƒ len(&self) → usize ! ∅;\n ƒ at(&self, i: usize) → u64 ! ∅;\n"
       f" ƒ two(&self, i: usize) → u64 ! ∅ {{ {two} }}\n"
       " ƒ sum(&self, i: usize) → u64 ! ∅ { μt ≔ 0u64; ⟳ j in i..self.len() { t ← t / 2u64 + self.at(j); } t }\n}\n"
       f"◈ ⊐<'a> Sh for R<'a> {{ ƒ get(&self, i: usize) → u64 ! ∅ {{ {get} }} ƒ len(&self) → usize ! ∅ {{ self.d.len() }} ƒ at(&self, i: usize) → u64 ! ∅ {{ self.d[i] }} }}\n"
       f"◈ ƒ use_two<X: Sh>(x: &X, i: usize) → u64 ! ∅ {R.choice(['','⊲ result < 300u64','⊲ result <= 100u64'])} {{ ⎇ i < x.len() {{ x.two(i) }} ⇝ {{ x.sum(i) }} }}\n"
       f"◈ ƒ pick<T: Copy>(a: &[T], i: usize) → T ! ∅ {{ ⎇ i < a.len() {{ a[i] }} ⇝ {{ a[{R.choice(['0usize','a.len() - 1usize','i % 3usize'])}] }} }}\n")
    main=("⇲ m::R;\n⇲ m::Sh;\n⇲ m::use_two;\n⇲ m::pick;\n"
      f"ƒ sf(a: &[u64], s: &str, i0: usize, x0: u64) → u64 ! ∅ {_t_post(R).replace(' x',' x0').replace(' i ',' i0 ')} {{\n μi ≔ i0; μx ≔ x0; μr ≔ 0u64; μn ≔ a.len(); μj ≔ 0usize; μk ≔ 0usize; μmm ≔ 0usize; μt ≔ 0usize;\n"
      f" b ≔ s.as_bytes(); q ≔ R {{ d: a }};\n {_t_body(R,'str')}\n {R.choice(['r','x','r % 300u64','mm as u64 + t as u64'])}\n}}\n"
      f"ƒ vf(ar: &Arena, i0: usize, x0: u64, c: usize) → u64 ! {{mem}} {{\n μv ≔ Vec::new(ar);\n ⟳ z in 0usize..c {{ v.push(z as u64); }}\n μi ≔ i0; μx ≔ x0; μr ≔ 0u64; μn ≔ v.len(); μj ≔ 0usize; μk ≔ 0usize;\n {_t_body(R,'vec')}\n ⎇ v.len() > 1usize {{ w ≔ v.as_mut_slice(); w[{R.choice(['0usize','1usize','i0','v_len - 1usize','n - 1usize'])}] ← x0; }}\n r\n}}\n")
    main=main.replace('v_len','c')
    return R,m,main
def _t_mains(R,main):
    for _ in range(5):
        a=', '.join(f'{R.choice([0,1,2,3,7,200,255])}u64' for _ in range(R.randint(1,5)))
        s=R.choice(['abc','é','héllo','a','xyzzy','日本'])
        i=R.choice([0,1,2,3,5,8]); x=R.choice([0,1,5,9,99,255,400])
        yield main+f'ƒ main() → u64 ! {{mem}} {{ a ≔ [{a}]; μar ≔ Arena::new(); p ≔ sf(&a[..], "{s}", {i}usize, {x}u64); p / 2u64 + vf(&ar, {i}usize, {x}u64, {R.randint(0,5)}usize) / 2u64 }}\n'

def gen_trait(seed):
    R, mod, main = _t_prog(seed)
    return {"m.gt": mod}, list(_t_mains(R, main))

# ---------------------------------------------------------------- bộ mutref
def _o_idx(R,hm): return R.choice(['0usize','1usize','i','i + 1usize','n','n - 1usize','c.d.len()','c.d.len() - 1usize','c.i','c.v.len()','c.v.len() - 1usize','c.t.len()','c.t.len() - 1usize','j']+(['m.len()'] if hm else []))
def _o_cmp(R,hm): return R.choice(['i < c.d.len()','c.i < c.d.len()','i < c.v.len()','c.i < c.v.len()','n <= c.d.len()','n <= c.v.len()','n == c.v.len()','i + 1usize < c.v.len()','c.v.len() > 0usize','i < c.t.len()','c.i < c.t.len()','i < n','c.i <= i','i > 0usize','x < 100u64'])
def _o_cond(R,hm): return _o_cmp(R,hm) if R.random()<0.7 else f'{_o_cmp(R,hm)} ∧ {_o_cmp(R,hm)}'
_O_MUT=['c.cut();','c.drop1();','c.bump();','c.grow(x);','c.say();','c.clear();','c.step();','c.outer();','mut_free(&!c);','c.reset_d();']
def _o_stmt(R,hm,d):
    r=R.random()
    if not hm and 0.51<=r<0.62: r=0.3
    if r<0.16: return R.choice(_O_MUT)
    if r<0.40:
        e=R.choice([f'c.d[{_o_idx(R,hm)}]',f'c.v.as_slice()[{_o_idx(R,hm)}]',f'c.t.as_bytes()[{_o_idx(R,hm)}] as u64',f'c.get({_o_idx(R,hm)})',f'c.at({_o_idx(R,hm)})',f'c.t.as_str().slice(0usize, {_o_idx(R,hm)}).len() as u64'])
        return R.choice([f'r ← r / 2u64 + {e};',f'r ← {e};'])
    if r<0.46: return f'i ← {_o_idx(R,hm)};'
    if r<0.51: return f'n ← {R.choice(["c.d.len()","c.v.len()","c.t.len()","c.i","i","n + 1usize","n - 1usize"])};'
    if r<0.56: return R.choice(['m.insert(x, r);','x ← x + 1u64;','m.insert(i as u64, x);','m.remove(&x);',f'⌥ m.get(&x) {{ Some(g) ↦ {{ r ← r / 2u64 + g / 2u64; }}, None ↦ {{ }} }}',f'⌥ m.entry_at({R.choice(["0usize","i","m.len()","m.entry_count() - 1usize"])}) {{ Some(_) ↦ {{ r ← r + 1u64; }}, None ↦ {{ }} }}'])
    if r<0.66 and d<2: return f'⎇ {_o_cond(R,hm)} {{ {_o_stmt(R,hm,d+1)} {_o_stmt(R,hm,d+1)} }} ⇝ {{ {_o_stmt(R,hm,d+1)} }}'
    if r<0.72 and d<2: return f'⟳ j{d} in 0usize..{R.choice(["c.d.len()","c.v.len()","n","3usize","c.t.len()"])} {{ j ← j{d}; {_o_stmt(R,hm,d+1)} {_o_stmt(R,hm,d+1)} }}'
    if r<0.90: return f'⎇ {_o_cond(R,hm)} {{ {R.choice(_O_MUT)} r ← r / 2u64 + {R.choice(["c.d[i]","c.v.as_slice()[i]","c.d[c.i]","c.v.as_slice()[c.i]","c.t.as_bytes()[i] as u64","c.d[n - 1usize]","c.v.as_slice()[n - 1usize]"])}; }}'
    return f'⎇ {_o_cond(R,hm)} {{ {_o_stmt(R,hm,2)} }}'
def _o_prog(seed):
    R=random.Random(seed); hm=seed%5==0
    methods=(" ƒ cut(&!self) ! ∅ { self.d ← &self.d[..0usize]; }\n"
      " ƒ reset_d(&!self) ! ∅ { ⎇ self.d.len() > 1usize { self.d ← &self.d[1usize..]; } }\n"
      f" ƒ drop1(&!self) ! ∅ {{ ⎇ self.v.len() > 0usize {{ self.v.truncate({R.choice(['0usize','self.v.len() - 1usize','self.v.len() / 2usize'])}); }} }}\n"
      " ƒ clear(&!self) ! ∅ { self.v.truncate(0usize); }\n"
      f" ƒ bump(&!self) ! ∅ {{ self.i ← {R.choice(['9usize','self.i + 1usize','self.v.len()','0usize'])}; }}\n"
      " ƒ grow(&!self, x: u64) ! {mem} { self.v.push(x); }\n"
      " ƒ say(&!self) ! {mem} { self.t.push_str(\"é\"); }\n"
      " ƒ step(&!self) ! ∅ { ⎇ self.i < self.d.len() { self.i ← self.i + 1usize; } }\n"
      " ƒ outer(&!self) ! ∅ { self.drop1(); self.bump(); }\n"
      f" ƒ get(&self, i: usize) → u64 ! ∅ {{ {R.choice(['⎇ i < self.v.len() { self.v.as_slice()[i] } ⇝ { 0u64 }','⎇ i < self.d.len() { self.v.as_slice()[i] } ⇝ { 0u64 }','self.v.as_slice()[i]'])} }}\n"
      f" ƒ at(&self, i: usize) → u64 ! ∅ ⊲ result <= {R.choice(['255u64','5u64','1000u64'])} {{ ⎇ i < self.d.len() {{ self.d[i] }} ⇝ {{ {R.choice(['0u64','self.i as u64','self.d[0usize]'])} }} }}\n")
    body=' '.join(_o_stmt(R,hm,0) for _ in range(R.randint(2,6)))
    main=(("⇲ std::HashMap;\n" if hm else "")+
    
      "▢ C<'a> { d: &'a [u64], v: Vec<'a, u64>, t: Text<'a>, i: usize }\n"
      "⊐<'a> C<'a> {\n"+methods+"}\n"
      "ƒ mut_free<'a>(c: &!C<'a>) ! ∅ { c.cut(); c.clear(); }\n"
      "ƒ f(a: &[u64], ar: &Arena, i0: usize, x0: u64) → u64 ! {mem} {\n"
      " μc ≔ C { d: a, v: Vec::new(ar), t: Text::new(ar), i: 0usize };\n"
      " ⟳ z in 0usize..a.len() { c.v.push(a[z]); }\n c.t.push_str(\"ab\");\n"
      +(" μm ≔ HashMap::new(ar); m.insert(1u64, 2u64);\n" if hm else "")+
      " μi ≔ i0; μx ≔ x0; μr ≔ 0u64; μn ≔ a.len(); μj ≔ 0usize;\n"
      f" {body}\n r\n}}\n")
    return R,main
def _o_mains(R,main):
    for _ in range(4):
        a=', '.join(f'{R.choice([0,1,2,3,7,200,255])}u64' for _ in range(R.randint(1,5)))
        yield main+f'ƒ main() → u64 ! {{mem}} {{ a ≔ [{a}]; μar ≔ Arena::new(); f(&a[..], &ar, {R.choice([0,1,2,3,5])}usize, {R.choice([0,1,5,99,400])}u64) }}\n'

def std_files():
    return {os.path.basename(f): open(f, encoding="utf-8").read() for f in glob.glob(os.path.join(ROOT, "lib", "std", "src", "*.gt"))}

def gen_mutref(seed):
    R, main = _o_prog(seed)
    return (std_files() if seed % 5 == 0 else {}), list(_o_mains(R, main))

# ---------------------------------------------------------------- bộ recursion
def _r_idx(R): return R.choice(['0usize','1usize','s','s + 1usize','a.len()','a.len() - 1usize','k','k + 1usize','a.len() / 2usize'])
def _r_cond(R): return R.choice(['a.len() > 0usize','a.len() > 1usize','s < a.len()','s <= a.len()','k < a.len()','a.len() > s','true','a.len() >= 1usize','s > 0usize'])
def _r_sub(R):
    return R.choice([f'&!a[{_r_idx(R)}..]',f'&!a[..{_r_idx(R)}]',f'&!a[{_r_idx(R)}..{_r_idx(R)}]','&!*a','a','&!a[1usize..]','&!a[s + 1usize..]','&!a[..s]'])
def _r_stmt(R,d,names):
    r=R.random()
    if r<0.18: return f'a[{_r_idx(R)}] ← {R.choice(["1u64","a[0usize]","7u64"])};'
    if r<0.24: return R.choice(['s ← s + 1usize;','s ← 0usize;','s ← a.len();','k ← k + 1usize;','μw ≔ a.len(); w ← 0usize;'])
    if r<0.28: return f'a ← {_r_sub(R)};'
    if r<0.31: return 'g(&!a);'
    if r<0.38 and d<2: return f'⟳ i{d} in 0usize..a.len() {{ {_r_stmt(R,d+1,names)} }}'
    if r<0.52 and d<2: return f'⎇ {_r_cond(R)} {{ {_r_stmt(R,d+1,names)} {_r_stmt(R,d+1,names)} }}'
    return f'{R.choice(names)}({_r_sub(R)}, {R.choice(["s","s + 1usize","0usize","k"])}, {R.choice(["k","0usize","s"])});'
def _r_prog(seed):
    R=random.Random(seed)
    names=['q'] if R.random()<0.6 else ['q','r']
    out="ƒ g(x: &! &![u64]) ! ∅ { }\n"
    for n in names:
        body=' '.join(_r_stmt(R,0,names) for _ in range(R.randint(1,3)))
        out+=f'ƒ {n}(μa: &![u64], μs: usize, μk: usize) ! ∅ ↓ a.len() {{ ⎇ {_r_cond(R)} {{ {body} }} }}\n'
    return out
def _r_mains(p):
    for n,s,k in [(0,0,0),(1,0,0),(3,0,1),(5,2,1),(6,5,3),(4,4,0),(7,1,6)]:
        arr=', '.join(f'{(i*5+3)%11}u64' for i in range(n))
        a=f'μx ≔ [{arr}]; q(&!x, {s}usize, {k}usize);' if n else f'q(&![], {s}usize, {k}usize);'
        yield p+f'ƒ main() ! ∅ {{ {a} }}\n'
def _r_stmt2(R,d,names):
    r=R.random()
    if r<0.12: return 'a ← b;'
    if r<0.18: return 'g(&!a, b);'
    if r<0.34: return f'a[{_r_idx(R)}] ← 1u64;'
    if r<0.40: return R.choice(['s ← s + 1usize;','s ← 0usize;','s ← a.len();'])
    if r<0.44: return f'a ← {_r_sub(R)};'
    if r<0.55 and d<2: return f'⎇ {_r_cond(R)} {{ {_r_stmt2(R,d+1,names)} {_r_stmt2(R,d+1,names)} }}'
    return f'{R.choice(names)}({_r_sub(R)}, {R.choice(["b","&![]","&![]"])}, {R.choice(["s","s + 1usize","0usize"])}, {R.choice(["k","0usize"])});'
def _r_prog2(seed):
    R=random.Random(seed); names=['q']
    out="ƒ g<'x>(x: &! &!'x [u64], y: &!'x [u64]) ! ∅ { *x ← y; }\n"
    body=' '.join(_r_stmt2(R,0,names) for _ in range(R.randint(1,3)))
    return out+f"ƒ q<'x>(μa: &!'x [u64], b: &!'x [u64], μs: usize, μk: usize) ! ∅ ↓ a.len() {{ ⎇ {_r_cond(R)} {{ {body} }} }}\n"
def _r_mains2(p):
    for n,m,s in [(1,4,0),(2,6,1),(3,3,0),(1,1,0),(4,7,2)]:
        x=', '.join(f'{(i*5+3)%11}u64' for i in range(n)); y=', '.join(f'{i}u64' for i in range(m))
        yield p+f'ƒ main() ! ∅ {{ μx ≔ [{x}]; μy ≔ [{y}]; q(&!x, &!y, {s}usize, 0usize); }}\n'
def _r_prog3(seed):
    R=random.Random(seed)
    def sub3(v): return R.choice([f'&{v}[1usize..]',f'&{v}[s..]',f'&{v}[..s]',f'&{v}[..{v}.len() - 1usize]',v])
    def st(d):
        r=R.random()
        if r<0.2: return R.choice(['a ← b;',f'a ← {sub3("a")};',f'a ← {sub3("b")};'])
        if r<0.3: return R.choice(['s ← s + 1usize;','s ← 0usize;','s ← a.len();'])
        if r<0.45 and d<2: return f'⎇ {_r_cond(R)} {{ {st(d+1)} {st(d+1)} }}'
        return f'q({sub3(R.choice("aaab"))}, b, {R.choice(["s","s + 1usize","1usize"])});'
    body=' '.join(st(0) for _ in range(R.randint(1,3)))
    return f"ƒ q<'x>(μa: &'x [u64], b: &'x [u64], μs: usize) ! ∅ ↓ a.len() {{ ⎇ {_r_cond(R)} {{ {body} }} }}\n"
def _r_mains3(p):
    for n,m,s in [(1,4,0),(2,6,1),(3,3,1),(5,5,0),(4,7,2)]:
        x=', '.join(f'{i}u64' for i in range(n)); y=', '.join(f'{i}u64' for i in range(m))
        yield p+f'ƒ main() ! ∅ {{ x ≔ [{x}]; y ≔ [{y}]; q(&x, &y, {s}usize); }}\n'

def gen_recursion(seed):
    kind = seed % 3
    prog, mains = [(_r_prog, _r_mains), (_r_prog2, _r_mains2), (_r_prog3, _r_mains3)][kind]
    return {}, list(mains(prog(seed)))

# ---------------------------------------------------------------- bộ loops: thân vòng ngẫu nhiên, có thể không dừng; được nhận thì phải dừng
def _l_cond(R):
    a = R.choice(['i < n', 'i < 8u32', 'j > 0u32', 'i ≠ n', 'i < j', 'n > i', 'i <= n', 'i < n + b', 'j > i'])
    return a if R.random() < 0.7 else f"{a} {R.choice(['∧', '∨'])} {R.choice(['i < 6u32', 'j > 1u32', 'n < 9u32', 'go'])}"

def _l_test(R):
    return R.choice(['i % 2u32 == 0u32', 'i == 3u32', 'j == a', 'i > b', 'n < 12u32', 'j % 3u32 == 1u32', 'go', 'i == n', 'j > i'])

def _l_stmt(R, d):
    r = R.random()
    if r < 0.55:
        return R.choice(['i ← i + 1u32;', 'i ← i + 1u32;', 'i ← i + 1u32;', 'i ← i - 1u32;', 'i ← i +% 1u32;', 'i ← i +^ 1u32;', 'i ← i + b;',
                         'i ← 0u32;', 'i ← i -^ 1u32;', 'i ← i / 2u32;', 'j ← j - 1u32;', 'j ← j -^ 1u32;', 'j ← j / 2u32;', 'j ← j + 1u32;',
                         'n ← n + 1u32;', 'n ← n -^ 1u32;', 'go ← i < n;', 'go ← false;', 'i ← j;', 'j ← n - i;'])
    if r < 0.70 and d < 2:
        return f'⎇ {_l_test(R)} {{ {_l_stmt(R, d + 1)} }} ⇝ {{ {_l_stmt(R, d + 1)} }}'
    if r < 0.84:
        return f'⎇ {_l_test(R)} {{ {_l_stmt(R, 2)} ⊡; }}'
    if r < 0.90:
        return f'⎇ {_l_test(R)} {{ ⊠; }}'
    if r < 0.95 and d == 0:
        return f"{{ μk ≔ 0u32; ⟳ k < {R.choice(['3u32', 'n', 'j'])} {{ {_l_stmt(R, 2)} k ← k + 1u32; }} }}"
    return f'⎇ {_l_test(R)} {{ {_l_stmt(R, 2)} }}'

def gen_loops(seed):
    R = random.Random(seed)
    body = ' '.join(_l_stmt(R, 0) for _ in range(R.randint(1, 4)))
    measure = R.choice(['', '', '', ' ↓ n - i', ' ↓ j', ' ↓ 8u32 - i', ' ↓ n + j - i', ' ↓ j - i'])
    prog = (f'ƒ f(a: u32, b: u32) → u32 ! ∅ ⊳ a <= 8u32 ⊳ b <= 8u32 {{\n'
            f'μi ≔ 0u32; μj ≔ b; μn ≔ a; μgo ≔ true;\n'
            f'⟳ {_l_cond(R)}{measure} {{ {body} }}\ni\n}}\n')
    return {}, [prog + f'ƒ main() → u32 ! ∅ {{ f({R.randint(0, 8)}u32, {R.randint(0, 8)}u32) }}\n' for _ in range(8)]


# ---------------------------------------------------------------- bộ drain: vòng rút Vec, độ dài đo qua tham chiếu có thể trỏ Vec khác
def _d_ref(R):
    t = R.choice(['c', 'k % 2u64 == 0u64', 'k > 0u64'])
    return R.choice(['&*v', '&*v', '&*v', '&*v', '&*w', 'pick(&*v)', f'⎇ {t} {{ &*v }} ⇝ {{ &*w }}', f'⎇ {t} {{ &*v }} ⇝ {{ pick(&*w) }}',
                     f'⎇ {t} {{ pick(&*w) }} ⇝ {{ &*v }}'])

def _d_shrink(R):
    cut = 'n ≔ Vec::len(r); v.truncate(n - 1usize);'
    kind = R.randrange(9)
    if kind == 0: return '{ n ≔ v.len(); v.truncate(n - 1usize); };'
    if kind <= 4: return f'{{ r ≔ {_d_ref(R)}; {cut} }};'
    if kind == 5: return f'{{ μr ≔ {_d_ref(R)}; ⎇ c {{ r ← pick(&*w); }} {cut} }};'
    if kind == 6: return f'{{ μr ≔ &*v; p ≔ &!r; *p ← &*w; {cut} }};'
    if kind == 7: return f'{{ r ≔ {_d_ref(R)}; t ≔ r; n ≔ Vec::len(t); v.truncate(n - 1usize); }};'
    return f'{{ r ≔ {_d_ref(R)}; n ≔ Vec::len(r); ⎇ c {{ v.push(1u64); }} v.truncate(n - 1usize); }};'

def _d_stmt(R):
    r = R.random()
    if r < 0.60: return _d_shrink(R)
    if r < 0.70: return '⎇ c { v.truncate(0usize); }'
    if r < 0.76: return 'w.push(1u64);'
    if r < 0.82: return 'k ← k +% 1u64;'
    if r < 0.86: return '⎇ k == 2u64 { v.push(1u64); }'
    if r < 0.93: return f'⎇ c {{ {_d_shrink(R)} }}'
    return f'⎇ c {{ {_d_shrink(R)} }} ⇝ {{ {_d_shrink(R)} }}'

def gen_drain(seed):
    R = random.Random(seed)
    body = ' '.join(_d_stmt(R) for _ in range(R.choice([1, 1, 1, 2, 2, 3])))
    prog = ('ƒ pick<T>(x: T) → T ! ∅ { x }\n'
            f"ƒ f<'a>(v: &!Vec<'a, u64>, w: &!Vec<'a, u64>, c: bool) ! {{mem, abort}} {{ μk ≔ 0u64; ⟳ v.len() > 0usize {{ {body} k ← k +% 1u64; }} }}\n")
    mains = []
    for nv, nw, c in [(1, 3, 'false'), (3, 1, 'false'), (2, 5, 'true'), (4, 0, 'false'), (3, 3, 'true')]:
        fill = ''.join(' v.push(1u64);' for _ in range(nv)) + ''.join(' w.push(2u64);' for _ in range(nw))
        mains.append(prog + f'ƒ main() ! {{mem, abort}} {{ μar ≔ Arena::new(); μv ≔ Vec::new(&ar); μw ≔ Vec::new(&ar);{fill} f(&!v, &!w, {c}); }}\n')
    return {}, mains


# ---------------------------------------------------------------- bộ secret
_K_MAGIC = 0x5EC0000000000000

_K_HEAD = '''▢ K { s: Secret<u64>, d: u64 }
⊔ E { A(Secret<u64>), B(K), N }
ƒ mk(x: u64) → Secret<u64> ! ∅ { Secret::new(x) }
ƒ eat(z: Secret<u64>) → u64 ! ∅ { z.declassify() % 1000u64 }
ƒ sink(z: Secret<u64>) → u64 ! ∅ { 1u64 }
ƒ sinke(z: E) → u64 ! ∅ { 2u64 }
ƒ sinko(z: Option<Secret<u64>>) → u64 ! ∅ { 3u64 }
ƒ pass(z: Secret<u64>) → Secret<u64> ! ∅ { z }
ƒ pick(c: bool, a: Secret<u64>, b: Secret<u64>) → Secret<u64> ! ∅ { ⎇ c { a } ⇝ { b } }
ƒ early(c: bool, a: Secret<u64>) → u64 ! ∅ { ⎇ c { ⏎ 4u64; } eat(a) }
ƒ usee(z: E) → u64 ! ∅ { ⌥ z { E::A(q) ↦ eat(q), E::B(k) ↦ k.d, E::N ↦ 0u64 } }
ƒ wrap(c: bool, n: u64) → E ! ∅ { ⎇ c { ⏎ E::A(mk(n)); } E::B(K { s: mk(n + 1u64), d: 5u64 }) }
ƒ maybe(c: bool, n: u64) → Option<Secret<u64>> ! ∅ { ⎇ c { Some(mk(n)) } ⇝ { None } }
ƒ pair(n: u64) → (Secret<u64>, u64) ! ∅ { (mk(n), n % 7u64) }
ƒ mkk(n: u64) → K ! ∅ { K { s: mk(n), d: n % 5u64 } }
ƒ boxed(n: u64) → Secret<K> ! ∅ { Secret::new(mkk(n)) }
ƒ gk(c: bool, n: u64) → u64 ! ∅ { k ≔ mkk(n); e ≔ E::A(mk(n + 1u64)); ⎇ c { ⏎ eat(k.s); } usee(e) }
ƒ byref(k: &!K, n: u64) → u64 ! ∅ { k.s ← mk(n); k.d }
▢ H<T> { v: T, u: Option<Secret<u64>> }
ƒ gid<T>(a: T) → T ! ∅ { a }
ƒ gdrop<T>(a: T, b: T) → u64 ! ∅ { 1u64 }
ƒ step(c: bool, n: u64) → Result<Secret<u64>, Secret<u64>> ! ∅ { ⎇ c { Ok(mk(n)) } ⇝ { Err(mk(n + 1u64)) } }
ƒ chain(c: bool, d: bool, n: u64) → Result<Secret<u64>, Secret<u64>> ! ∅ { live ≔ mk(n + 2u64); a ≔ step(c, n + 4u64)?; b ≔ step(d, n + 6u64)?; Ok(pick(c, a, b)) }
ƒ res(c: bool, n: u64) → u64 ! ∅ { r ≔ step(c, n); ⌥ r { Ok(q) ↦ eat(q), Err(_) ↦ 8u64 } }
'''


class _SecretGen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0
        self.magic = 0

    def m(self):
        self.magic += 16
        return f'{_K_MAGIC + self.magic}u64'

    def name(self):
        self.n += 1
        return f'v{self.n}'

    def cond(self):
        return self.r.choice(['true', 'false', 'acc % 2u64 == 0u64', 'acc % 3u64 == 1u64'])

    def sec(self):
        return self.r.choice([f'mk({self.m()})', f'pass(mk({self.m()}))', f'pick({self.cond()}, mk({self.m()}), mk({self.m()}))'])

    def new_e(self):
        return self.r.choice([f'E::A({self.sec()})', f'E::B(K {{ s: {self.sec()}, d: 9u64 }})', 'E::N', f'wrap({self.cond()}, {self.m()})'])

    def new_o(self):
        return self.r.choice([f'Some({self.sec()})', 'None', f'maybe({self.cond()}, {self.m()})'])

    # env: name -> kind ('s' Secret, 'e' E, 'o' Option, 'k' K, 'a' [Secret; 2]); owned = biến khai báo ở khối này (được move)
    def block(self, env, depth, loop):
        out = []
        local = dict()
        for _ in range(self.r.randrange(1, 6 if depth == 0 else 4)):
            st = self.stmt(env, local, depth, loop)
            if st:
                out.append(st)
        return ' '.join(out)

    def stmt(self, env, local, depth, loop):
        r = self.r
        c = r.randrange(24)
        if c >= 20:
            w = self.name(); m = self.m()
            return r.choice([f'acc ← acc +% res({self.cond()}, {m});', f'{{ {w} ≔ ⌥ chain({self.cond()}, {self.cond()}, {m}) {{ Ok(q) ↦ eat(q), Err(q) ↦ sink(q) }}; acc ← acc +% {w}; }};',
                             f'chain({self.cond()}, {self.cond()}, {m});', f'⌥ chain({self.cond()}, {self.cond()}, {m}) {{ Ok(_) ↦ {{ }}, Err(_) ↦ {{ }} }}',
                             f'acc ← acc +% gdrop({self.sec()}, {self.sec()});', f'{{ {w} ≔ gid(gid({self.new_e()})); acc ← acc +% usee({w}); }};',
                             f'{{ {w} ≔ H {{ v: {self.sec()}, u: {self.new_o()} }}; acc ← acc +% eat({w}.v); }};',
                             f'{{ {w} ≔ H {{ v: {self.new_e()}, u: None }}; acc ← acc +% 1u64; }};',
                             f'{{ {w} ≔ Secret::new([{m}, {self.m()}]); acc ← acc +% {w}.declassify()[1] % 5u64; }};',
                             f'{{ μ{w} ≔ Secret::new(({m}, {self.m()})); {w} ← Secret::new(({self.m()}, 1u64)); }};',
                             f'{{ {w} ≔ Owned::new(al, {self.sec()}); acc ← acc +% eat({w}.into_inner()); }};',
                             f'{{ μ{w} ≔ Owned::new(al, {self.new_e()}); {w} ← Owned::new(al, {self.new_e()}); }};'])
        if c >= 18:
            c = 0
        kind = r.choice('seoka')
        if c == 12:
            return f'⎇ {self.cond()} {{ ⏎ acc +% 11u64; }}'
        if c == 13:  # tạm không tên
            return r.choice([f'sink({self.sec()});', f'{self.sec()};', f'acc ← acc +% mkk({self.m()}).d;', f'acc ← acc +% eat(mkk({self.m()}).s);',
                             f'wrap({self.cond()}, {self.m()});', f'⌥ {self.new_e()} {{ E::N ↦ {{ }}, _ ↦ {{ acc ← acc +% 1u64; }} }}',
                             f'⌥ {self.new_o()} {{ Some(_) ↦ {{ ⏎ acc +% 5u64; }}, None ↦ {{ }} }}', f'_ ≔ {self.sec()};',
                             f'acc ← acc +% gk({self.cond()}, {self.m()});', f'acc ← acc +% eat(mkk({self.m()}).s) +% eat({self.sec()});',
                             f'acc ← acc +% sink(boxed({self.m()}).declassify().s);'])
        if c >= 14 and env:
            v = r.choice(sorted(env)); k = env[v]; w = self.name()
            if k == 's':
                return f'{{ {w} ≔ &!{v}; *{w} ← {self.sec()}; }};'
            if k == 'k':
                return r.choice([f'{{ {w} ≔ &!{v}; {w}.s ← {self.sec()}; }};', f'{{ {w} ≔ &!{v}; *{w} ← K {{ s: {self.sec()}, d: 2u64 }}; }};', f'acc ← acc +% byref(&!{v}, {self.m()});'])
            if k == 'a':
                return f'⟳ {w} in 0usize..2usize {{ {v}[{w}] ← {self.sec()}; }}'
            if k == 'e':
                return r.choice([f'⌥ &{v} {{ E::A(_) ↦ {{ }}, E::B(q) ↦ {{ acc ← acc +% q.d; }}, E::N ↦ {{ }} }}', f'{{ {w} ≔ &!{v}; *{w} ← {self.new_e()}; }};'])
            return f'{{ {w} ≔ &!{v}; *{w} ← {self.new_o()}; }};'
        if c <= 2:
            v = self.name()
            if kind == 's':
                text = f'μ{v} ≔ {self.sec()};'
            elif kind == 'e':
                text = f'μ{v} ≔ {self.new_e()};'
            elif kind == 'o':
                text = f'μ{v}: Option<Secret<u64>> ≔ {self.new_o()};'
            elif kind == 'k':
                text = f'μ{v} ≔ K {{ s: {self.sec()}, d: {r.randrange(9)}u64 }};'
            else:
                text = f'μ{v} ≔ [{self.sec()}, {self.sec()}];'
            env[v] = kind
            local[v] = kind
            return text
        if not env:
            return None
        v = r.choice(sorted(env))
        k = env[v]
        if c == 3:  # gán đè
            new = {'s': self.sec, 'e': self.new_e, 'o': self.new_o, 'k': lambda: f'K {{ s: {self.sec()}, d: 1u64 }}', 'a': lambda: f'[{self.sec()}, {self.sec()}]'}[k]()
            return f'{v} ← {new};'
        if c == 4 and k == 'k':
            return f'{v}.s ← {self.sec()};'
        if c == 4 and k == 'a':
            return f'{v}[{r.randrange(2)}usize] ← {self.sec()};'
        if c in (5, 6) and v in local:  # move đi
            del env[v]
            del local[v]
            if k == 's':
                return r.choice([f'acc ← acc +% eat({v});', f'acc ← acc +% sink({v});', f'acc ← acc +% early({self.cond()}, {v});',
                                 f'acc ← acc +% eat(pass({v}));', f'{{ μw{self.name()} ≔ {v}; }};'])
            if k == 'e':
                return r.choice([f'acc ← acc +% sinke({v});', f'acc ← acc +% usee({v});',
                                 f'{{ t{self.name()} ≔ ⌥ {v} {{ E::A(q) ↦ sink(q), E::B(k) ↦ eat(k.s) *% 0u64, E::N ↦ 1u64 }}; }};',
                                 f'⌥ {v} {{ E::A(_) ↦ {{ acc ← acc +% 1u64; }}, E::B(k) ↦ {{ acc ← acc +% k.d; }}, E::N ↦ {{ }} }}'])
            if k == 'o':
                return r.choice([f'acc ← acc +% sinko({v});', f'⌥ {v} {{ Some(q) ↦ {{ acc ← acc +% eat(q); }}, None ↦ {{ }} }}',
                                 f'⎇ let Some(q) = {v} {{ acc ← acc +% sink(q); }}'.replace('⎇ let Some(q) = ' + v, '⌥ ' + v + ' { Some(q) ↦ { acc ← acc +% sink(q); }, _ ↦ { acc ← acc +% 2u64; } } //').split(' //')[0]])
            if k == 'k':
                w = self.name()
                return r.choice([f'acc ← acc +% eat({v}.s);', f'{{ μ{w} ≔ {v}.s; acc ← acc +% {v}.d; }};', f'{{ μ{w} ≔ {v}; acc ← acc +% {w}.d; }};'])
            w = self.name()
            return f'{{ μ{w} ≔ {v}; }};'
        if c == 7 and depth < 2:
            return f'⎇ {self.cond()} {{ {self.block(dict(env), depth + 1, loop)} }} ⇝ {{ {self.block(dict(env), depth + 1, loop)} }}'
        if c == 8 and depth < 2:
            i = self.name()
            return f'⟳ {i} in 0usize..{r.randrange(1, 4)}usize {{ {self.block(dict(env), depth + 1, True)} }}'
        if c == 9 and loop and depth > 0:
            return f'⎇ {self.cond()} {{ {r.choice(["⊠;", "⊡;"])} }}'
        if c == 10:
            w = self.name()
            text = f'(μ{w}, n{w}) ≔ pair({self.m()}); acc ← acc +% n{w};'
            env[w] = 's'
            local[w] = 's'
            return f'{{ ({w}x, n{w}) ≔ pair({self.m()}); acc ← acc +% n{w} +% eat({w}x); }};' if r.random() < .5 else f'{{ t{w} ≔ pair({self.m()}); acc ← acc +% t{w}.1; }};' + _k_drop(env, local, w)
        if c == 11 and depth > 0 and not loop:
            return None
        return f'acc ← acc *% 31u64 +% {r.randrange(9)}u64;'

    def program(self):
        body = []
        for f in range(self.r.randrange(1, 3)):
            self.n += 100
            body.append(f'ƒ f{f}(al: &Cap<Alloc>, seed: u64) → u64 ! {{mem}} {{ μacc ≔ seed; {self.block({}, 0, False)} acc }}')
        calls = ' '.join(f'out ← out *% 1000003u64 +% f{i}(&al, {self.r.randrange(9)}u64);' for i in range(len(body)))
        return _K_HEAD + '\n'.join(body) + f'\nƒ main() → u64 ! {{mem}} {{ al ≔ root_alloc(); μout ≔ 0u64; {calls} out % 1000000007u64 }}\n'


def _k_drop(env, local, w):
    env.pop(w, None)
    local.pop(w, None)
    return ''


def gen_secret(seed):
    return {}, [_SecretGen(seed).program()]

# ---------------------------------------------------------------- bộ flow
_W_HEAD = '''□ LIM: u32 ≔ 8u32;
□ HALF: u32 ≔ LIM / 2u32;
□ TAB: [u32; 8] ≔ [3u32, 1u32, 4u32, 1u32, 5u32, 9u32, 2u32, 6u32];
■ BASE: u32 ≔ 2u32;
■ PT: [u32; 3] ≔ [7u32, 0u32, 1u32];
▢ P { x: u32, y: u32 }
▢ D<'a> { log: &!'a u32, v: u32 }
⊐<'a> Drop for D<'a> { ƒ drop(&!self) ! ∅ { *self.log ← *self.log *% 7u32 +% self.v; } }
ƒ half(n: u32) → u32 ! ∅ ⊲ result <= n { n / 2u32 }
ƒ clip(n: u32) → u32 ! ∅ ⊲ result < 8u32 { ⎇ n < 8u32 { n } ⇝ { 7u32 } }
ƒ kind(p: P) → u32 ! ∅ { ⌥ p { P { x: 0u32, y } ↦ y % 8u32, P { x: 1u32 | 2u32, .. } ↦ 1u32, P { x: 3u32..=6u32, y: 0u32..=3u32 } ↦ 2u32, P { x, y } ⎇ x > y ↦ 3u32, _ ↦ 4u32 } }
ƒ small(n: u32) → Option<u32> ! ∅ { ⎇ n < 8u32 { Some(n) } ⇝ { None } }
ƒ both(a: u32, b: u32) → Option<u32> ! ∅ { x ≔ small(a)?; y ≔ small(b)?; Some(TAB[x as usize] + TAB[y as usize]) }
'''


class _FlowGen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.n = 0

    def name(self, p='t'):
        self.n += 1
        return f'{p}{self.n}'

    def k(self):
        return self.r.choice(['0u32', '1u32', '2u32', '3u32', '5u32', '7u32', '8u32', '9u32', 'LIM', 'HALF', 'BASE'])

    def var(self):
        return self.r.choice(['x', 'y', 'a', 'b'])

    def expr(self):
        r = self.r
        return r.choice([self.var(), self.k(), f'{self.var()} +% {self.k()}', f'{self.var()} % 8u32', f'half({self.var()})', f'clip({self.var()})',
                         f'{self.var()} +^ {self.k()}', f'{self.var()} -^ {self.k()}', f'{self.var()} *^ {self.k()}', f'TAB[({self.var()} % 8u32) as usize]',
                         f'PT[({self.var()} % 3u32) as usize]', f'{self.var()} -% {self.k()}'])

    def cond(self):
        r = self.r
        return r.choice([f'{self.var()} < {self.k()}', f'{self.var()} > {self.k()}', f'{self.var()} == {self.k()}', f'{self.var()} % 2u32 == 0u32',
                         f'{self.var()} <= {self.var()}', f'{self.var()} < 8u32 ∧ {self.var()} > 1u32', f'{self.var()} < 3u32 ∨ {self.var()} > 6u32'])

    def use(self):
        """phép toán CẦN một kiểm tra mà bộ chứng minh có thể xoá (đúng hay sai tuỳ luồng)"""
        r = self.r
        v, w, k = self.var(), self.var(), self.k()
        return r.choice([f'acc ← acc +% TAB[{v} as usize] as u64;', f'⎇ {v} < 8u32 {{ acc ← acc +% TAB[{v} as usize] as u64; }}',
                         f'acc ← acc +% ({v} - {k}) as u64;', f'⎇ {v} >= {w} {{ acc ← acc +% ({v} - {w}) as u64; }}',
                         f'acc ← acc +% ({v} / {w}) as u64;', f'acc ← acc +% ({v} + {w}) as u64;', f'acc ← acc +% ({v} * {w}) as u64;',
                         f'acc ← acc +% ({v} as u8) as u64;', f'acc ← acc +% TAB[(7u32 - {v}) as usize] as u64;',
                         f'acc ← acc +% TAB[({v} + {k}) as usize] as u64;'])

    def loop(self, depth):
        r = self.r
        i = self.name('i')
        body = self.block(depth + 1, True)
        b = r.choice(['8u32', 'LIM', 'x % 9u32', 'HALF', 'y % 5u32'])
        kind = r.randrange(6)
        jump = r.choice(['⊠;', '⊡;'])
        if kind == 0:  # ↓ tường minh, continue đứng sau bước tiến
            return f'{{ μ{i} ≔ 0u32; {i}n ≔ {b}; ⟳ {i} < {i}n ↓ {i}n - {i} {{ {i} ← {i} + 1u32; ⎇ {self.cond()} {{ {jump} }} {body} }} acc ← acc +% ({i} - {i}n) as u64; }};'
        if kind == 1:  # break trước bước tiến, dùng i sau vòng
            return f'{{ μ{i} ≔ 0u32; ⟳ {i} < {b} {{ ⎇ {self.cond()} {{ ⊠; }} {body} {i} ← {i} + 1u32; }} ⎇ {i} < 8u32 {{ acc ← acc +% TAB[{i} as usize] as u64; }} acc ← acc +% TAB[{i} as usize] as u64; }};'
        if kind == 2:  # đi xuống
            return f'{{ μ{i} ≔ {b}; ⟳ {i} > 0u32 ↓ {i} {{ {i} ← {i} - 1u32; ⎇ {self.cond()} {{ {jump} }} acc ← acc +% TAB[{i} as usize % 8usize] as u64; {body} }} acc ← acc +% {i} as u64; }};'
        if kind == 3:
            return f'⟳ {i} in 0u32..{b} {{ ⎇ {self.cond()} {{ {jump} }} {body} ⎇ {i} < 8u32 {{ acc ← acc +% TAB[{i} as usize] as u64; }} }}'
        if kind == 4:
            return f"⟳ {i} in 'a'..='e' {{ ⎇ {self.cond()} {{ {jump} }} acc ← acc +% ({i} as u32) as u64; {body} }}"
        return f'⟳ {i} in [{self.expr()}, {self.expr()}, {self.expr()}] {{ ⎇ {i} == {self.k()} {{ {jump} }} acc ← acc +% {i} as u64; {body} }}'

    def jump_state(self, depth):
        """giá trị chỉ đi theo cạnh `⊡`/`⊠`: nhảy ở MỘT vòng (không phải mọi vòng) rồi đọc nó ở vòng sau / sau vòng. Mất cạnh ngược hay cạnh ra là
        bộ chứng minh tưởng nó luôn bằng 1 và xoá kiểm tra chỉ số."""
        r = self.r
        j, g = self.name('j'), self.name('g')
        n = r.randrange(2, 5)
        bad = r.choice(['7u32', '7u32', '8u32', '100u32'])
        read = f'acc ← acc +% TAB[{g} as usize] as u64;'
        k = r.randrange(1, n)
        jump = r.choice(['⊡;', '⊡;', '⊠;'])
        body = f'{read} {self.block(depth + 1, True)} ⎇ {j} == {k}u32 {{ {g} ← {bad}; {jump} }} {g} ← 1u32;'
        if r.random() < 0.5:  # `⊡` của `⟳ in` đi tới khối tăng chỉ số; của `⟳ điều_kiện` đi thẳng về đầu vòng: hai cạnh khác nhau
            return f'{{ μ{g} ≔ 1u32; ⟳ {j} in 0u32..{n + 1}u32 {{ {body} }} {read} }};'
        return f'{{ μ{g} ≔ 1u32; μ{j} ≔ 0u32; ⟳ {j} < {n}u32 ↓ {n}u32 - {j} {{ {j} ← {j} + 1u32; {body} }} {read} }};'

    def stmt(self, depth, inloop):
        r = self.r
        c = r.randrange(16)
        v = self.var()
        if depth < 2 and r.random() < 0.05:
            return self.jump_state(depth)
        if inloop and r.random() < 0.08:
            return f'⎇ {self.cond()} {{ p ← 100u32; {r.choice(["⊠;", "⊡;"])} }} acc ← acc +% TAB[p as usize] as u64;'
        if r.random() < 0.02:
            return 'acc ← acc +% TAB[p as usize] as u64;'
        if c == 0:
            return f'{v} ← {self.expr()};'
        if c in (1, 2, 3):
            return self.use()
        if c == 4 and depth < 2:
            return self.loop(depth)
        if c == 5 and depth < 3:
            return f'⎇ {self.cond()} {{ {self.block(depth + 1, inloop)} }} ⇝ {{ {self.block(depth + 1, inloop)} }}'
        if c == 6 and inloop:
            return f'⎇ {self.cond()} {{ {v} ← {self.expr()}; {r.choice(["⊠;", "⊡;"])} }}'
        if c == 7:
            return f'⎇ {self.cond()} {{ ⏎ acc +% {v} as u64; }}'
        if c == 8:
            m = self.name('m')
            return f'{{ {m} ≔ ⌥ {v} {{ 0u32 ↦ 1u32, 1u32 | 2u32 | 3u32 ↦ {v} - 1u32, 4u32..=7u32 ↦ TAB[{v} as usize], {m}k ⎇ {m}k > {self.k()} ↦ {m}k - {self.k()}, _ ↦ 0u32 }}; acc ← acc +% {m} as u64; }};'
        if c == 9:
            return f'acc ← acc +% kind(P {{ x: {self.expr()}, y: {self.expr()} }}) as u64;'
        if c == 10:
            m = self.name('c')
            return f'{{ {m} ≔ Cell::new({self.expr()}); ⎇ {self.cond()} {{ {m}.set({self.expr()}); }} ⎇ {m}.get() < 8u32 {{ {m}.set({self.expr()}); acc ← acc +% TAB[{m}.get() as usize] as u64; }} }};'
        if c == 11:
            m = self.name('d')
            return f'{{ μ{m}l ≔ 1u32; {{ μ{m} ≔ D {{ log: &!{m}l, v: {self.expr()} }}; ⎇ {self.cond()} {{ {m}.v ← {self.expr()}; }} }}; acc ← acc +% {m}l as u64; }};'
        if c == 12:
            m = self.name('o')
            return f'{{ {m} ≔ ⌥ both({self.expr()}, {self.expr()}) {{ Some({m}v) ↦ {m}v, None ↦ 0u32 }}; acc ← acc +% {m} as u64; }};'
        if c == 13:
            m = self.name('q')
            op = r.choice(['+?', '-?', '*?'])
            return f'{{ {m} ≔ ⌥ {v} {op} {self.k()} {{ Some({m}v) ↦ {m}v % 8u32, None ↦ 0u32 }}; acc ← acc +% TAB[{m} as usize] as u64; }};'
        if c == 14:
            m = self.name('w')
            return f'{{ {m} ≔ ({v} as i128) - ({self.var()} as i128) * ({self.k()} as i128); ⎇ {m} >= 0i128 ∧ {m} < 8i128 {{ acc ← acc +% TAB[{m} as usize] as u64; }} acc ← acc +% (({m} % 251i128 + 251i128) % 251i128) as u64; }};'
        if c == 15:
            m = self.name('r')
            return f'{{ {m} ≔ [{self.expr()}; 4]; acc ← acc +% {m}[({v} % 5u32) as usize] as u64; }};'
        return f'acc ← acc *% 31u64 +% {v} as u64;'

    def block(self, depth, inloop):
        return ' '.join(self.stmt(depth, inloop) for _ in range(self.r.randrange(1, 4 if depth else 6)))

    def program(self):
        body = f'ƒ f(a0: u32, b0: u32) → u64 ! ∅ {{ μa ≔ a0 % 16u32; μb ≔ b0 % 16u32; μx ≔ a0; μy ≔ b0; μacc ≔ 0u64; μp ≔ 1u32; {self.block(0, False)} acc +% x as u64 +% y as u64 }}\n'
        calls = ' '.join(f'out ← out *% 1000003u64 +% f({self.r.randrange(12)}u32, {self.r.randrange(12)}u32);' for _ in range(2))
        return _W_HEAD + body + f'ƒ main() → u64 ! ∅ {{ μout ≔ 0u64; {calls} out % 1000000007u64 }}\n'


def gen_flow(seed):
    return {}, [_FlowGen(seed).program()]

class _ConcGen:
    """spawn + Mutex + Atomic + hai tệp module. Không có `join`: main quay vòng chờ bộ đếm DONE, và mọi phép ghi vào ô
    chung đều giao hoán (cộng, xor, max), nên kết quả không phụ thuộc thứ tự luồng."""

    def __init__(self, seed):
        self.R = random.Random(seed)

    def helpers(self):
        R = self.R
        fs = []
        for i in range(2):
            k = R.randint(1, 97)
            body = R.choice([f"x *% {k}u64 +% y", f"(x % 1000u64) + (y % {k}u64)", f"⎇ x < y {{ y -% x }} ⇝ {{ x -% y +% {k}u64 }}",
                             f"μr ≔ y; μj ≔ 0u64; ⟳ j < x % 9u64 ↓ 9u64 - j {{ r ← r +% {k}u64; j ← j + 1u64; }} r", f"x + {k}u64"])
            fs.append(f"◈ ƒ h{i}(x: u64, y: u64) → u64 ! ∅ {{ {body} }}")
        fs.append("◈ ▢ Job { ◈ a: u64, ◈ b: u64, ◈ xs: [u64; 3] }")
        return "\n".join(fs) + "\n"

    def value(self):
        R = self.R
        base = R.choice(["j.a", "j.b", "j.xs[0usize]", "j.xs[(j.a % 3u64) as usize]", f"{R.randint(0, 50)}u64"])
        if R.random() < 0.6:
            return f"h::h{R.randint(0, 1)}({base}, {R.choice(['j.a', 'j.b', 'j.xs[2usize]', '7u64'])})"
        return base

    def publish(self):
        R = self.R
        v = self.value()
        order = R.choice(["Relaxed", "AcqRel", "SeqCst"])
        return R.choice([f"SUM.fetch_add({v}, AtomicOrdering::{order});", f"SUB.fetch_sub({v}, AtomicOrdering::{order});",
                         f"M.with(add, {v});", f"M2.with(mix, {v});", f"raise_max({v});", f"MB.with(both, ({v}, {self.value()}));"])

    def program(self):
        R = self.R
        nw = R.randint(1, 3)
        workers, spawns, total = [], [], 0
        child = R.random() < 0.4
        for w in range(nw):
            body = [self.publish() for _ in range(R.randint(1, 3))]
            if R.random() < 0.4:
                body.append(f"⎇ {self.value()} % 2u64 == 0u64 {{ {self.publish()} }} ⇝ {{ {self.publish()} }}")
            if R.random() < 0.3:
                body.append(f"μk ≔ 0u64; ⟳ k < {R.randint(1, 50)}u64 ↓ 50u64 - k {{ {self.publish()} k ← k + 1u64; }}")
            if child and w == 0:
                body.append("spawn(leaf, h::Job { a: j.b, b: j.a, xs: j.xs });")
            workers.append(f"ƒ w{w}(j: h::Job) ! {{lock(Lo)}} {{ {' '.join(body)} DONE.fetch_add(1u32, AtomicOrdering::Release); }}")
            copies = R.randint(1, 4)
            for c in range(copies):
                job = f"h::Job {{ a: {R.randint(0, 300)}u64, b: {R.randint(0, 300)}u64, xs: [{R.randint(0, 9)}u64, {R.randint(0, 99)}u64, s +% {c}u64] }}"
                spawns.append(f"spawn(w{w}, {job});")
            total += copies * (2 if child and w == 0 else 1)
        leaf = f"ƒ leaf(j: h::Job) ! {{lock(Lo)}} {{ {self.publish()} DONE.fetch_add(1u32, AtomicOrdering::Release); }}\n" if child else ""
        loop = R.random() < 0.3
        launch = " ".join(spawns)
        if loop:
            n = R.randint(2, 12)
            launch += f" μi ≔ 0u64; ⟳ i < {n}u64 ↓ {n}u64 - i {{ spawn(w0, h::Job {{ a: i, b: s, xs: [i, i +% 1u64, i *% i] }}); i ← i + 1u64; }}"
            total += n * (2 if child else 1)
        return f"""#level("1")
▢ Lo {{ }}
▢ Two {{ a: u64, b: u64 }}
■ DONE: Atomic<u32> ≔ Atomic::new(0u32);
■ SUM: Atomic<u64> ≔ Atomic::new(0u64);
■ SUB: Atomic<u64> ≔ Atomic::new(18446744073709551615u64);
■ MAX: Atomic<u64> ≔ Atomic::new(0u64);
■ M: Mutex<u64, Lo> ≔ Mutex::new(0u64);
■ M2: Mutex<u64, Lo> ≔ Mutex::new(5u64);
■ MB: Mutex<Two, Lo> ≔ Mutex::new(Two {{ a: 0u64, b: 1u64 }});
ƒ add(v: &!u64, n: u64) → u64 ! ∅ {{ *v ← *v +% n; *v }}
ƒ mix(v: &!u64, n: u64) → u64 ! ∅ {{ *v ← *v *% (n *% 2u64 +% 1u64); *v }}
ƒ both(v: &!Two, n: (u64, u64)) → u64 ! ∅ {{ v.a ← v.a +% n.0; v.b ← v.b *% (n.1 *% 2u64 +% 1u64); v.a }}
ƒ raise_max(x: u64) ! ∅ {{
  μtries ≔ 100000u64;
  μseen ≔ MAX.load(AtomicOrdering::Relaxed);
  ⟳ seen < x ∧ tries > 0u64 ↓ tries {{
    tries ← tries - 1u64;
    ⌥ MAX.compare_exchange(seen, x, AtomicOrdering::SeqCst, AtomicOrdering::Relaxed) {{ Ok(_) ↦ {{ seen ← x; }}, Err(now) ↦ {{ seen ← now; }} }}
  }}
}}
{leaf}{chr(10).join(workers)}
ƒ get(v: &!u64, n: u64) → u64 ! ∅ {{ *v }}
ƒ get_a(v: &!Two, n: u64) → u64 ! ∅ {{ v.a }}
ƒ get_b(v: &!Two, n: u64) → u64 ! ∅ {{ v.b }}
ƒ start(s: u64) ! {{lock(Lo)}} {{ {launch} }}
ƒ main() ! {{io, div, mem, lock(Lo)}} {{
  out ≔ root_out();
  start({R.randint(0, 20)}u64);
  μfuel ≔ 4000000000u64;
  ⟳ DONE.load(AtomicOrdering::Acquire) < {total}u32 ∧ fuel > 0u64 ↓ fuel {{ fuel ← fuel - 1u64; }}
  ⎇ fuel == 0u64 {{ core::exit(3u32) }} ⇝ {{ }}
  v0 ≔ SUM.load(AtomicOrdering::SeqCst); out.write_u64(v0); out.write_str(" ");
  v1 ≔ SUB.load(AtomicOrdering::SeqCst); out.write_u64(v1); out.write_str(" ");
  v2 ≔ MAX.load(AtomicOrdering::SeqCst); out.write_u64(v2); out.write_str(" ");
  v3 ≔ M.with(get, 0u64); out.write_u64(v3); out.write_str(" ");
  v4 ≔ M2.with(get, 0u64); out.write_u64(v4); out.write_str(" ");
  v5 ≔ MB.with(get_a, 0u64); out.write_u64(v5); out.write_str(" ");
  v6 ≔ MB.with(get_b, 0u64); out.write_u64(v6); out.write_str(" ");
}}
"""


def gen_conc(seed):
    g = _ConcGen(seed)
    helpers = g.helpers()
    program = g.program()
    # bản tuần tự (gọi thẳng thay cho spawn) là tham chiếu
    return {"h.gt": helpers}, [program, re.sub(r"\bspawn\((\w+), ", r"\1(", program)]

GENERATORS = {"slice": gen_slice, "edge": gen_edge, "trait": gen_trait, "mutref": gen_mutref, "secret": gen_secret, "flow": gen_flow, "recursion": gen_recursion, "loops": gen_loops, "drain": gen_drain, "conc": gen_conc}

# ---------------------------------------------------------------- chạy và phân loại
def run_gritc(gritc, args, cwd, timeout=60):
    try:
        r = subprocess.run([gritc, *args, "--edition=2", "."], capture_output=True, text=True, timeout=timeout, cwd=cwd)
    except subprocess.TimeoutExpired:
        return TIMEOUT, ""
    return r.returncode, r.stdout

def is_ice(code):
    return code != TIMEOUT and (code in (2, 3, 101) or code < 0)

def same(a, b):
    """Hai lần chạy giống nhau: cùng mã thoát, và cùng stdout khi thoát 0."""
    return a[0] == b[0] and (a[0] != 0 or a[1] == b[1])

def shown(out):
    """stdout của `gritc run` bỏ phần khác nhau giữa hai backend: tên backend, và `Int(7, U64)` của thông dịch so với `7` của LLVM."""
    return re.sub(r"Int\((-?\d+), \w+\)", r"\1", re.sub(r"\(backend: \w+\)", "", out))

def classify(check, run, mains, llvm):
    """`check(main)` trả mã thoát; `run(main, backend, checks)` trả (mã, stdout). Trả (nhãn, chi tiết)."""
    code = check(mains[0])
    if is_ice(code):
        return "ICE", f"check {code}"
    if code != 0:
        return "red" if code == 1 else "timeout" if code == TIMEOUT else f"check{code}", ""
    seen = set()
    for i, main in enumerate(mains):
        every = run(main, "interpreter", "all")
        proven = run(main, "interpreter", "proven")
        if is_ice(every[0]) or is_ice(proven[0]):
            return "ICE", f"main {i} interp {every[0]} {proven[0]}"
        if every[0] == proven[0] == RED:
            continue  # main này bị bác: không chạy gì, không tính là đã so
        stuck = (FUEL, TIMEOUT)
        if every[0] not in stuck and proven[0] in stuck:
            return "DIFF", f"main {i} interp all {every[0]} proven {proven[0]}"
        seen |= {every[0], proven[0]}
        if every[0] in stuck:
            continue
        if not same(every, proven):
            return "DIFF", f"main {i} interp all {every[0]} proven {proven[0]}"
        if llvm and i < 2:
            for checks in ("all", "proven"):
                native = run(main, "llvm", checks)
                if is_ice(native[0]):
                    return "ICE", f"main {i} llvm {checks} {native[0]}"
                # thông dịch đã chạy xong, nên bản máy quá giờ cũng là lệch; `main` trả số thì mã thoát luôn 0, giá trị chỉ nằm ở stdout
                if not same((native[0], shown(native[1])), (every[0], shown(every[1]))):
                    return "BACKEND", f"main {i} llvm {checks} {native[0]} interp {every[0]}"
    if TIMEOUT in seen:
        return "timeout", ""
    if FUEL in seen:
        return "fuel", ""
    if not seen:
        return "red", ""
    return "ok-abort" if ABORT in seen else "ok", ""

def classify_wipes(tag, report, main):
    """Bộ secret: sau khi các mã thoát đã khớp, số lần và số byte xoá Secret của exe `dev` và `release-o2` phải bằng nhau.
    `report(main, profile)` trả chuỗi báo cáo (`GRITRT_SECRET_REPORT`) hoặc None."""
    if tag not in ("ok", "ok-abort"):
        return tag, ""
    dev, opt = report(main, "dev"), report(main, "release-o2")
    if dev is None or opt is None:
        return "WIPE", f"thiếu báo cáo: dev {dev} release-o2 {opt}"
    return (tag, "") if dev == opt else ("WIPE", f"dev {dev} release-o2 {opt}")

def classify_conc(check, run, mains):
    """Bộ conc: mains = [bản spawn, bản tuần tự]. Thông dịch không chạy được (`■` + spawn, I/O), nên tham chiếu là exe của
    bản tuần tự ở `--checks=all`; bản spawn (all và proven) phải trùng nó."""
    codes = [check(m) for m in mains]
    if any(is_ice(c) for c in codes):
        return "ICE", f"check {codes}"
    if codes != [0, 0]:
        return ("red", "") if codes == [1, 1] else ("DIFF", f"check spawn/tuần tự {codes}")
    want = run(mains[1], "llvm", "all")
    if is_ice(want[0]):
        return "ICE", f"tuần tự {want[0]}"
    if want[0] == TIMEOUT:
        return "timeout", ""
    for checks in ("all", "proven"):
        got = run(mains[0], "llvm", checks)
        if is_ice(got[0]):
            return "ICE", f"llvm {checks} {got[0]}"
        if not same(want, got):
            return "BACKEND", f"llvm {checks} {got[0]} {got[1][:200]!r} tuần tự {want[0]} {want[1][:200]!r}"
    return "ok-abort" if want[0] == ABORT else "ok", ""

def classify_recursion(check, run, mains, baseline):
    code = check(mains[-1])
    if is_ice(code):
        return "ICE", f"check {code}"
    if code != 0:
        return "red" if code == 1 else "timeout" if code == TIMEOUT else f"check{code}", ""
    if baseline is not None and baseline(mains[-1]) == 0:
        return "old", ""
    for i, main in enumerate(mains):
        got = run(main, "interpreter", "all")[0]
        if is_ice(got):
            return "ICE", f"main {i} interp {got}"
        if got in (FUEL, TIMEOUT):
            return "FUEL", f"main {i} {got}"
    return "ok", ""

def one(opts, seed):
    extra, mains = GENERATORS[opts.generator](seed)
    d = tempfile.mkdtemp(prefix=f"diff-fuzz-{seed}-")
    for name, text in extra.items():
        with open(os.path.join(d, name), "w", encoding="utf-8") as f:
            f.write(text)

    def call(gritc, args, main):
        with open(os.path.join(d, "main.gt"), "w", encoding="utf-8") as f:
            f.write(main)
        return run_gritc(gritc, args, d)

    check = lambda main: call(opts.gritc, ["check"], main)[0]
    run = lambda main, backend, checks: call(opts.gritc, ["run", f"--backend={backend}", f"--checks={checks}"], main)
    if opts.generator in ("recursion", "loops", "drain"):
        base = (lambda main: call(opts.baseline, ["check"], main)[0]) if opts.baseline else None
        tag, info = classify_recursion(check, run, mains, base)
    elif opts.generator == "conc":
        tag, info = classify_conc(check, run, mains)
    else:
        llvm = opts.llvm_every > 0 and seed % opts.llvm_every == 0
        tag, info = classify(check, run, mains, llvm)
        if llvm and opts.generator == "secret":

            def report(main, profile):
                with open(os.path.join(d, "main.gt"), "w", encoding="utf-8") as f:
                    f.write(main)
                try:
                    r = subprocess.run([opts.gritc, "run", "--backend=llvm", f"--profile={profile}", "--edition=2", "."],
                                       capture_output=True, text=True, timeout=60, cwd=d,
                                       env=dict(os.environ, GRITRT_SECRET_REPORT="1"))
                except subprocess.TimeoutExpired:
                    return None
                m = re.search(r"gritrt_secret_wipes=\d+ bytes=\d+", r.stderr)
                return m and m.group()

            tag, info = classify_wipes(tag, report, mains[0]) if tag in ("ok", "ok-abort") else (tag, info)
    if tag in FINDINGS and opts.keep:
        shutil.copytree(d, os.path.join(opts.keep, f"{opts.generator}-{seed}"), dirs_exist_ok=True)
    shutil.rmtree(d)
    return tag, seed, info

def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("generator", choices=sorted(GENERATORS))
    ap.add_argument("--from", dest="start", type=int, default=0)
    ap.add_argument("--count", type=int, default=200)
    ap.add_argument("--gritc", default=os.path.join(ROOT, "target", "release", "gritc"))
    ap.add_argument("--llvm-every", type=int, default=10, help="so với LLVM ở mỗi hạt thứ N (0 = tắt)")
    ap.add_argument("--baseline")
    ap.add_argument("--keep", help="thư mục giữ lại chương trình có phát hiện")
    ap.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    opts = ap.parse_args(argv)
    opts.gritc = os.path.abspath(opts.gritc)
    opts.baseline = opts.baseline and os.path.abspath(opts.baseline)
    if not os.path.isfile(opts.gritc):
        print(f"không thấy gritc: {opts.gritc}", file=sys.stderr)
        return 2
    counts = collections.Counter()
    with ThreadPoolExecutor(opts.jobs) as pool:
        for tag, seed, info in pool.map(lambda s: one(opts, s), range(opts.start, opts.start + opts.count)):
            counts[tag] += 1
            if tag in FINDINGS:
                print(f"{tag} seed={seed} {info}", flush=True)
    print(f"DIFF_FUZZ {opts.generator} {opts.start}..{opts.start + opts.count}: {dict(sorted(counts.items()))}")
    ran = counts["ok"] + counts["ok-abort"]
    ran += counts["old"]
    # bộ thấp nhất (loops) bình thường chạy được chừng 12%; dưới 1/12 nghĩa là kết quả "không lệch" gần như không nói gì
    if ran * 12 < opts.count and not any(counts[t] for t in FINDINGS):
        print(f"chỉ {ran}/{opts.count} chương trình chạy được tới cuối: bộ sinh hoặc gritc hỏng", file=sys.stderr)
        return 2
    return 1 if any(counts[t] for t in FINDINGS) else 0

if __name__ == "__main__":
    sys.exit(main())
