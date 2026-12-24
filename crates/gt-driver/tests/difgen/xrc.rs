//! XRC-DIF (dif.py và extra.py). Chọn nhóm theo hạt để chạy lại từng ca riêng.
use super::Rng;
const D: &str = "▢ D { v: u32 }
⊐ Drop for D { ƒ drop(&!self) ! ∅ { } }
";
const CELL: &str = "▢ D<'a> { l: &'a Cell<u32>, v: u32 }
⊐ <'a> Drop for D<'a> { ƒ drop(&!self) ! ∅ { self.l.set(self.l.get() *% 31u32 +% self.v); } }
ƒ mk<'a>(l: &'a Cell<u32>, v: u32) → D<'a> ! ∅ { D { l: l, v: v } }
";
fn sample<const N: usize>(r: &mut Rng, lo: usize, hi: usize) -> [usize; N] {
    let mut xs = [0; N];
    for i in 0..N {
        loop {
            let x = lo + r.pick(hi - lo);
            if !xs[..i].contains(&x) {
                xs[i] = x;
                break;
            }
        }
    }
    xs
}
pub(super) fn generate(r: &mut Rng, seed: u64, counts: &mut [usize; 10]) -> (String, u32) {
    let k = (seed % 10) as usize;
    counts[k] += 1;
    let n = 1 + r.pick(if k < 6 { 49999 } else { 19999 }) as u32;
    let mut want = n;
    let mut h = String::new();
    if (3..6).contains(&k) {
        h += D;
    }
    if k >= 6 {
        h += CELL;
    }
    let mut ids = vec![];
    let mut body = match k {
        0 => {
            h+="▢ W { a: i128, b: u128, tag: u32 }
ƒ test(w: W) → u32 ! ∅ { ⎇ w.a < 0i128 { ⎇ w.b > 18446744073709551615u128 { w.tag } ⇝ { 1u32 } } ⇝ { 2u32 } }
";
            let mut wide = || (u128::from(r.next()) << 64) | u128::from(r.next()) | (1 << 64);
            let a = wide() & i128::MAX as u128;
            let b = wide();
            format!("test(W {{ a: -{a}i128, b: {b}u128, tag: {n}u32 }})")
        }
        1 => {
            let a = sample::<10>(r, 0, 60000);
            let mut cuts = sample(r, 1, 10);
            cuts.sort();
            let [x, y, z] = cuts;
            want = a[y..z].iter().sum::<usize>() as u32;
            let values = a.map(|v| format!("{v}u32")).join(", ");
            format!(
                "a ≔ [{values}]; b ≔ &a[{x}usize..]; c ≔ &b[{}usize..{}usize]; μs ≔ 0u32; ⟳ t in c {{ s ← s +% *t; }} s",
                y - x,
                z - x
            )
        }
        2 => {
            let s: String = (0..12)
                .map(|_| ['漢', 'é', 'ề', '🐢', 'a', 'Ω'][r.pick(6)])
                .collect();
            let mut cuts = sample(r, 1, 13);
            cuts.sort();
            let [p, q, t] = cuts.map(|i| s.chars().take(i).map(char::len_utf8).sum::<usize>());
            format!(
                r#"a ≔ "{s}"; b ≔ a.slice({p}usize, {t}usize); c ≔ b.slice({}usize, {}usize); ⎇ c == "{}" {{ {n}u32 }} ⇝ {{ 0u32 }}"#,
                q - p,
                t - p,
                &s[q..t]
            )
        }
        3 => {
            h += "ƒ make(x: u32) → D ! ∅ { D { v: x } }
ƒ call(f: ƒ(u32) → D ! ∅, x: u32) → D ! ∅ { f(x) }
";
            format!("f ≔ make; a ≔ call(f, {n}u32); a.v")
        }
        4 => {
            let [x, y] = sample(r, 0, 6);
            want = 0;
            for i in 0..4 {
                for j in 0..y {
                    if j != x {
                        want += n + i + j as u32;
                    }
                }
            }
            format!(
                "μs ≔ 0u32; ⟳ i in 0u32..4u32 {{ a ≔ D {{ v: {n}u32 +% i }}; ⟳ j in 0u32..6u32 {{ b ≔ D {{ v: a.v +% j }}; ⎇ j == {x}u32 {{ ⊡; }} ⎇ j == {y}u32 {{ ⊠; }} s ← s +% b.v; }} }} s"
            )
        }
        5 => {
            h += "▢ Pair { a: D, b: D }\n";
            format!(
                "o ≔ Some(Some(Pair {{ a: D {{ v: {n}u32 }}, b: D {{ v: {}u32 }} }})); ⌥ o {{ Some(Some(p)) ↦ {{ d ≔ p.a; d.v }}, _ ↦ 0u32 }}",
                n + 1
            )
        }
        6 => {
            let [x, y] = sample(r, 1, 6);
            for i in 0..3 {
                for j in 0..=y {
                    if j != x && j != y {
                        ids.push(n + j as u32 + 10);
                    }
                    ids.push(n + j as u32);
                }
                ids.push(n + i + 20);
            }
            format!(
                "⟳ i in 0u32..3u32 {{
 a ≔ mk(&l, {}u32 +% i);
 ⟳ j in 0u32..6u32 {{
 b ≔ mk(&l, {n}u32 +% j);
 ⎇ j == {x}u32 {{ ⊡; }}
 ⎇ j == {y}u32 {{ ⊠; }}
 c ≔ mk(&l, {}u32 +% j);
 }}
 }}",
                n + 20,
                n + 10
            )
        }
        7 => {
            h += "▢ P<'a> { a: D<'a>, b: D<'a> }\n";
            let j = r.pick(2) as u32;
            ids.extend([n + 2, n + j, n + 1 - j]);
            format!(
                "o ≔ Some(Some(P {{ a: mk(&l, {n}u32), b: mk(&l, {}u32) }}));
 ⌥ o {{ Some(Some(p)) ↦ {{ d ≔ p.{}; z ≔ mk(&l, {}u32); }}, _ ↦ {{ }} }};",
                n + 1,
                if j == 0 { "a" } else { "b" },
                n + 2
            )
        }
        8 => {
            h += "⊏ Pass { ƒ take<T>(&self, d: T) → T ! ∅; }
▢ X { a: u32 }
⊐ Pass for X { ƒ take<T>(&self, d: T) → T ! ∅ { d } }
ƒ go<S: Pass, T>(s: &S, d: T) → T ! ∅ { s.take(d) }
";
            ids.extend([n + 1, n]);
            format!(
                "x ≔ X {{ a: {n}u32 }}; t ≔ go(&x, mk(&l, x.a)); z ≔ mk(&l, {}u32);",
                n + 1
            )
        }
        _ => {
            h += "ƒ keep<T>(x: T) → T ! ∅ { x }\n";
            ids.extend([n + 1, n]);
            format!(
                "f ≔ keep; a ≔ f(Some(mk(&l, {n}u32))); z ≔ mk(&l, {}u32);",
                n + 1
            )
        }
    };
    if k >= 6 {
        want = ids
            .into_iter()
            .fold(0u32, |h, x| h.wrapping_mul(31).wrapping_add(x));
        body = format!("l ≔ Cell::new(0u32); {{ {body} }}; l.get()");
    }
    (format!("{h}ƒ main() → u32 ! ∅ {{ {body} }}\n"), want)
}
