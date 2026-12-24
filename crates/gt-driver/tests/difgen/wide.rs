//! Mô hình giữ cây giá trị riêng, sinh hàm kiểm từng lá sau mỗi phép ghi.
use super::Rng;
const INTS: [&str; 7] = ["u8", "i16", "u32", "i64", "u64", "i128", "u128"];
#[derive(Clone)]
enum Shape {
    Int(usize),
    Bool,
    Tuple,
    Array,
    Record,
    Enum,
}
#[derive(Clone)]
struct Ty {
    name: String,
    shape: Shape,
    variants: Vec<Vec<Ty>>,
}
#[derive(Clone)]
struct Value {
    tag: usize,
    scalar: String,
    fields: Vec<Value>,
}
fn join(xs: impl Iterator<Item = String>) -> String {
    xs.collect::<Vec<_>>().join(", ")
}
fn args(s: String) -> String {
    if s.is_empty() { s } else { format!("({s})") }
}
impl Ty {
    fn fields(&self, tag: usize) -> impl Iterator<Item = &Ty> {
        self.variants[tag].iter()
    }
    fn place(&self, i: usize) -> String {
        match self.shape {
            Shape::Tuple => format!("r.{i}"),
            Shape::Array => format!("r[{i}usize]"),
            Shape::Record => format!("r.f{i}"),
            _ => unreachable!(),
        }
    }
    fn literal(&self, v: &Value) -> String {
        let xs = join(
            self.fields(v.tag)
                .zip(&v.fields)
                .enumerate()
                .map(|(i, (t, x))| {
                    let s = t.literal(x);
                    if matches!(self.shape, Shape::Record) {
                        format!("f{i}: {s}")
                    } else {
                        s
                    }
                }),
        );
        match self.shape {
            Shape::Int(_) | Shape::Bool => v.scalar.clone(),
            Shape::Tuple => args(xs),
            Shape::Array => format!("[{xs}]"),
            Shape::Record => format!("{} {{ {xs} }}", self.name),
            Shape::Enum => format!("{0}::{0}V{1}{2}", self.name, v.tag, args(xs)),
        }
    }
}
struct Gen<'a> {
    r: &'a mut Rng,
    src: String,
    id: usize,
    counts: &'a mut [usize; 12],
}
impl Gen<'_> {
    fn fresh(&mut self, p: &str) -> String {
        self.id += 1;
        format!("{p}{}", self.id)
    }
    fn leaf(&mut self, i: usize) -> Ty {
        self.counts[i] += 1;
        let (shape, name) = if i == 7 {
            (Shape::Bool, "bool")
        } else {
            (Shape::Int(i), INTS[i])
        };
        Ty {
            name: name.into(),
            shape,
            variants: vec![vec![]],
        }
    }
    fn ty(&mut self, d: usize) -> Ty {
        let k = if d == 3 { 99 } else { self.r.pick(100) };
        if d == 0 || k < 30 {
            let i = [0, 1, 2, 3, 4, 5, 6, 5, 6, 7][self.r.pick(10)];
            return self.leaf(i);
        }
        let mut children = |n: usize| (0..n).map(|_| self.ty(d - 1)).collect::<Vec<_>>();
        if k < 40 {
            let mut fs = children(2);
            if self.r.pick(2) == 1 {
                fs.push(self.ty(d - 1));
            }
            self.counts[8] += 1;
            return Ty {
                name: args(join(fs.iter().map(|f| f.name.clone()))),
                shape: Shape::Tuple,
                variants: vec![fs],
            };
        }
        if k < 50 {
            let t = self.ty(d - 1);
            let n = 1 + self.r.pick(3);
            self.counts[9] += 1;
            return Ty {
                name: format!("[{}; {n}]", t.name),
                shape: Shape::Array,
                variants: vec![vec![t; n]],
            };
        }
        if k < 65 {
            let fs = (0..1 + self.r.pick(3))
                .map(|_| self.ty(d - 1))
                .collect::<Vec<_>>();
            let name = self.fresh("S");
            let fields = join(
                fs.iter()
                    .enumerate()
                    .map(|(i, f)| format!("f{i}: {}", f.name)),
            );
            self.src += &format!("▢ {name} {{ {fields} }}\n");
            self.counts[10] += 1;
            return Ty {
                name,
                shape: Shape::Record,
                variants: vec![fs],
            };
        }
        let mut variants = (0..1 + self.r.pick(4))
            .map(|_| {
                let n = [0, 1, 1, 2, 3][self.r.pick(5)];
                (0..n).map(|_| self.ty(d - 1)).collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();
        if variants.iter().all(Vec::is_empty) {
            variants[0].push(self.leaf(5));
        }
        let name = self.fresh("E");
        let vs = join(variants.iter().enumerate().map(|(i, fs)| {
            format!(
                "{name}V{i}{}",
                args(join(fs.iter().map(|f| f.name.clone())))
            )
        }));
        self.src += &format!("⊔ {name} {{ {vs} }}\n");
        self.counts[11] += 1;
        Ty {
            name,
            shape: Shape::Enum,
            variants,
        }
    }
    fn number(&mut self, i: usize) -> String {
        let t = INTS[i];
        let bits = [8, 16, 32, 64, 64, 128, 128][i];
        let signed = t.starts_with('i');
        let mask = u128::MAX >> (128 - bits);
        let max = mask >> u32::from(signed);
        let min = if signed { max + 1 } else { 0 };
        let raw = match self.r.pick(7) {
            0 => min,
            1 => max,
            2 => 0,
            3 => 1,
            4 => max / 3,
            _ => ((u128::from(self.r.next()) << 64) | u128::from(self.r.next())) & mask,
        };
        if signed && raw == min {
            format!("(-{max}{t} - 1{t})")
        } else if raw > max {
            format!("(-{}{t})", mask - raw + 1)
        } else {
            format!("{raw}{t}")
        }
    }
    fn value(&mut self, t: &Ty) -> Value {
        let tag = self.r.pick(t.variants.len());
        let scalar = match t.shape {
            Shape::Int(i) => self.number(i),
            Shape::Bool => (self.r.pick(2) == 0).to_string(),
            _ => String::new(),
        };
        Value {
            tag,
            scalar,
            fields: t.fields(tag).map(|f| self.value(f)).collect(),
        }
    }
    fn check(&mut self, t: &Ty, v: &Value) -> String {
        let n = self.fresh("check");
        let ty = &t.name;
        let tag = v.tag;
        let tests = t
            .fields(tag)
            .zip(&v.fields)
            .enumerate()
            .map(|(i, (f, x))| {
                let call = self.check(f, x);
                if matches!(t.shape, Shape::Enum) {
                    format!("{call}(x{i})")
                } else {
                    format!("{call}(&{})", t.place(i))
                }
            })
            .collect::<Vec<_>>()
            .join(" ∧ ");
        let body = match t.shape {
            Shape::Int(_) | Shape::Bool => format!("*r == {}", v.scalar),
            Shape::Enum => {
                let bindings = args(join((0..v.fields.len()).map(|i| format!("x{i}"))));
                let otherwise = if t.variants.len() > 1 {
                    ", _ ↦ false"
                } else {
                    ""
                };
                let test = if tests.is_empty() { "true" } else { &tests };
                format!("⌥ r {{ {ty}::{ty}V{tag}{bindings} ↦ {test}{otherwise} }}")
            }
            _ => tests,
        };
        self.src += &format!("ƒ {n}(r: &{ty}) → bool ! ∅ {{ {body} }}\n");
        n
    }
    fn change(&mut self, t: &Ty, v: &mut Value) -> String {
        let n = self.fresh("set");
        let ty = &t.name;
        let tag = v.tag;
        let len = v.fields.len();
        let body = if len == 0 || (matches!(t.shape, Shape::Enum) && self.r.pick(10) < 3) {
            *v = self.value(t);
            format!("*r ← {};", t.literal(v))
        } else {
            let i = self.r.pick(len);
            let call = self.change(&t.variants[tag][i], &mut v.fields[i]);
            if matches!(t.shape, Shape::Enum) {
                let bindings = join((0..len).map(|j| if i == j { "x".into() } else { "_".into() }));
                let otherwise = if t.variants.len() > 1 {
                    ", _ ↦ ()"
                } else {
                    ""
                };
                format!("⌥ r {{ {ty}::{ty}V{tag}({bindings}) ↦ {{ {call}(x); }}{otherwise} }}")
            } else {
                format!("{call}(&!{});", t.place(i))
            }
        };
        self.src += &format!("ƒ {n}(r: &!{ty}) → () ! ∅ {{ {body} }}\n");
        n
    }
}
pub(super) fn generate(r: &mut Rng, _: u64, counts: &mut [usize; 12]) -> (String, u32) {
    let mut g = Gen {
        r,
        src: "// expect: pass\n".into(),
        id: 0,
        counts,
    };
    let t = g.ty(3);
    let ty = &t.name;
    let mut v = g.value(&t);
    let mut w = g.value(&t);
    let cv = g.check(&t, &v);
    let cw = g.check(&t, &w);
    let kv = t.literal(&v);
    let kw = t.literal(&w);
    let m = g.change(&t, &mut v);
    let m2 = g.change(&t, &mut w);
    let cv2 = g.check(&t, &v);
    let cw2 = g.check(&t, &w);
    let m3 = g.change(&t, &mut v);
    let cv3 = g.check(&t, &v);
    let max = u128::MAX;
    g.src+=&format!("ƒ carry(a: u8, x: {ty}, b: u128) → (u8, {ty}, u128) ! ∅ {{ (a, x, b) }}
ƒ makev() → {ty} ! ∅ {{ {kv} }}
ƒ makew() → {ty} ! ∅ {{ {kw} }}
ƒ main() → u32 ! {{mem, div}} {{
 μbad ≔ 0u32;
 μx ≔ makev();
 ⎇ ¬{cv}(&x) {{ bad ← bad + 1u32; }}
 {m}(&!x);
 ⎇ ¬{cv2}(&x) {{ bad ← bad + 2u32; }}
 μy ≔ carry(7u8, x, {max}u128);
 ⎇ ¬(y.0 == 7u8 ∧ y.2 == {max}u128 ∧ {cv2}(&y.1)) {{ bad ← bad + 4u32; }}
 {m3}(&!y.1);
 ⎇ ¬(y.0 == 7u8 ∧ {cv3}(&y.1)) {{ bad ← bad + 8u32; }}
 μz ≔ [makev(), makew(), makev()];
 {m2}(&!z[1usize]);
 ⎇ ¬({cv}(&z[0usize]) ∧ {cw2}(&z[1usize]) ∧ {cv}(&z[2usize])) {{ bad ← bad + 16u32; }}
 ar ≔ Arena::new();
 μq: Vec<{ty}> ≔ Vec::new(&ar);
 q.push(makew()); q.push(y.1); q.push(makev());
 ⎇ ¬({cw}(&q.as_slice()[0usize]) ∧ {cv3}(&q.as_slice()[1usize]) ∧ {cv}(&q.as_slice()[2usize])) {{ bad ← bad + 32u32; }}
 a ≔ root_alloc(); o ≔ Owned::new(&a, makev());
 ⎇ ¬{cv}(o.get()) {{ bad ← bad + 64u32; }}
 u ≔ o.into_inner();
 ⎇ ¬{cv}(&u) {{ bad ← bad + 128u32; }}
 bad
}}\n");
    (g.src, 0)
}
