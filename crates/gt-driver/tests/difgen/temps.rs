use super::Rng;
const HEAD: &str = r"// expect: pass
▢ D { v: u32 }
▢ Q { a: D, b: [D; 2], n: u32 }
⊔ O { Y(D), N }
■ LOG: Atomic<u64> ≔ Atomic::new(1u64);
ƒ log(x: u32) → () ! ∅ { LOG.store(LOG.load(AtomicOrdering::SeqCst) *% 31u64 +% (x as u64), AtomicOrdering::SeqCst); }
⊐ Drop for D { ƒ drop(&!self) ! ∅ { log(self.v); } }
ƒ d(a: u32) → D ! ∅ { D { v: a } }
ƒ arr(a: u32) → [D; 2] ! ∅ { [d(a), d(a + 1u32)] }
ƒ tup(a: u32) → (D, D) ! ∅ { (d(a), d(a + 1u32)) }
ƒ q(a: u32) → Q ! ∅ { Q { a: d(a), b: [d(a + 1u32), d(a + 2u32)], n: a } }
ƒ o(a: u32, c: bool) → O ! ∅ { ⎇ c { O::Y(d(a)) } ⇝ { O::N } }
ƒ see(r: &D) → u32 ! ∅ { log(1000u32 + r.v); r.v }
ƒ see2(r: &D, x: u32, s: &D) → u32 ! ∅ { log(2000u32 + r.v + x + s.v); x }
ƒ set(r: &!D, x: u32) → () ! ∅ { r.v ← x; }
ƒ yes(c: bool) → bool ! ∅ { c }
";

#[derive(Clone, Copy, PartialEq)]
enum Flow {
    Next,
    Break,
    Continue,
    Return,
}
struct Trace {
    code: String,
    log: Vec<u64>,
    flow: Flow,
}
struct Model<'a> {
    r: &'a mut Rng,
    id: u64,
    counts: &'a mut [usize; 18],
}
impl Model<'_> {
    fn fresh(&mut self) -> u64 {
        self.id += 10;
        self.id
    }
    fn part(&mut self) -> (String, Vec<u64>, usize) {
        let a = self.fresh();
        let j = self.r.pick(2);
        let k = self.r.pick(4);
        self.counts[14 + k] += 1;
        match k {
            0 => (format!("arr({a}u32)[{j}usize]"), vec![a, a + 1], j),
            1 => (format!("tup({a}u32).{j}"), vec![a, a + 1], j),
            2 => (
                format!("q({a}u32).b[{j}usize]"),
                vec![a, a + 1, a + 2],
                j + 1,
            ),
            _ => (format!("q({a}u32).a"), vec![a, a + 1, a + 2], 0),
        }
    }
    fn block(&mut self, d: usize, in_loop: bool) -> Trace {
        let mut b = Trace {
            code: String::new(),
            log: vec![],
            flow: Flow::Next,
        };
        for _ in 0..if d == 3 { 5 } else { 1 + self.r.pick(3) } {
            let s = self.statement(d, in_loop);
            b.code.push_str(&s.code);
            b.code.push('\n');
            if b.flow == Flow::Next {
                b.log.extend(s.log);
                b.flow = s.flow;
            }
        }
        b
    }
    fn statement(&mut self, d: usize, in_loop: bool) -> Trace {
        let k = self.r.pick(if d == 0 { 8 } else { 13 }).min(11);
        let mut flow = Flow::Next;
        let mut log = vec![];
        let c = self.r.pick(2) == 0;
        let (p, mut drops, j, v) = if matches!(k, 4 | 9 | 10) {
            (String::new(), vec![], 0, self.fresh())
        } else {
            let (p, drops, j) = self.part();
            let v = drops[j];
            (p, drops, j, v)
        };
        let mut kind = k;
        let code = match k {
            0 => {
                log.extend([1000 + v, v]);
                format!("log(see(&{p}));")
            }
            1 | 11 => {
                let (q, other, i) = self.part();
                let (arg, x) = if k == 1 {
                    let x = self.r.next() % 5;
                    (format!("{x}u32"), x)
                } else {
                    kind += if in_loop { self.r.pick(3) } else { 0 };
                    let (exit, f) = match kind {
                        12 => ("⊠;", Flow::Break),
                        13 => ("⊡;", Flow::Continue),
                        _ => ("⏎ 7u32;", Flow::Return),
                    };
                    if c {
                        flow = f;
                    }
                    (format!("⎇ yes({c}) {{ {exit} }} ⇝ {{ 8u32 }}"), 8)
                };
                if flow == Flow::Next {
                    log.extend([2000 + v + x + other[i], x]);
                    log.extend(other);
                }
                format!("log(see2(&{p}, {arg}, &{q}));")
            }
            2 => {
                log.push(v);
                format!("log({p}.v);")
            }
            3 => {
                let x = self.fresh() + 5;
                drops[j] = x;
                log.push(x);
                format!("{{ w{x} ≔ &!{p}; set(w{x}, {x}u32); log(w{x}.v); }};")
            }
            4 => {
                if c {
                    log.extend([1000 + v, v, v]);
                } else {
                    log.push(3);
                }
                format!("log(⌥ &o({v}u32, {c}) {{ O::Y(x) ↦ see(x), O::N ↦ 3u32 }});")
            }
            5 => {
                log.append(&mut drops);
                log.push(4);
                format!("⎇ {p}.v > 0u32 {{ log(4u32); }}")
            }
            6 => {
                log.append(&mut drops);
                log.push(v);
                format!("z{v} ≔ {p}.v; log(z{v});")
            }
            7 => {
                log.push(6);
                format!("⌥ {p}.v {{ 0u32 ↦ log(5u32), _ ↦ log(6u32) }};")
            }
            8 => {
                let b = self.block(d - 1, in_loop);
                flow = b.flow;
                log = b.log;
                if flow == Flow::Next {
                    log.push(v);
                }
                format!("{{ e{v} ≔ &{p};\n{}log(e{v}.v); }};", b.code)
            }
            9 => {
                let a = self.block(d - 1, in_loop);
                let b = self.block(d - 1, in_loop);
                let code = format!("⎇ yes({c}) {{ {} }} ⇝ {{ {} }}", a.code, b.code);
                let chosen = if c { a } else { b };
                flow = chosen.flow;
                log = chosen.log;
                code
            }
            _ => {
                let b = self.block(d - 1, true);
                let t = 1 + self.r.pick(3);
                for _ in 0..t {
                    log.extend(&b.log);
                    match b.flow {
                        Flow::Return => {
                            flow = Flow::Return;
                            break;
                        }
                        Flow::Break => break,
                        _ => {}
                    }
                }
                format!(
                    "μi{v} ≔ 0u32; ⟳ i{v} < {t}u32 {{ i{v} ← i{v} + 1u32;\n{} }}",
                    b.code
                )
            }
        };
        self.counts[kind] += 1;
        log.extend(drops);
        Trace { code, log, flow }
    }
}
pub(super) fn generate(r: &mut Rng, _: u64, counts: &mut [usize; 18]) -> (String, u32) {
    let b = Model { r, id: 10, counts }.block(3, false);
    let hash = b
        .log
        .into_iter()
        .fold(1u64, |h, x| h.wrapping_mul(31).wrapping_add(x));
    (
        format!(
            "{HEAD}ƒ body() → u32 ! {{div}} {{\n{}0u32\n}}\nƒ main() → u32 ! {{div}} {{ zz ≔ body(); ⎇ LOG.load(AtomicOrdering::SeqCst) == {hash}u64 {{ 0u32 }} ⇝ {{ 1u32 }} }}\n",
            b.code
        ),
        0,
    )
}
