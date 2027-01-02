//! ADR-M8-43 (FB-LOWBIT-1..3), oracle: bước `i ← i + band(a, b)` mà một toán hạng CÓ THỂ là `−a`, với biến bị ghi giữa các bước tính —
//! bằng câu lệnh, qua tham chiếu, trong nhánh, và NGAY TRONG LÚC TÍNH ĐỐI SỐ. Chương trình được NHẬN thì thông dịch MIR phải dừng.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_kernel::CertifiedProver;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

struct Gen {
    rng: progen::Rng,
    fresh: u32,
    /// biến mang vai `a` trong `band(a, −a)`
    a: &'static str,
}

impl Gen {
    fn pick(&mut self, from: &[&str]) -> String {
        from[self.rng.below(from.len() as u64) as usize].to_string()
    }

    fn name(&mut self, prefix: &str) -> String {
        self.fresh += 1;
        format!("{prefix}{}", self.fresh)
    }

    fn negation(&mut self) -> String {
        let a = self.a;
        match self.rng.below(4) {
            0 => format!("0u32 -% {a}"),
            1 | 2 => format!("bnot({a}) +% 1u32"),
            _ => "c +% 1u32".to_string(),
        }
    }

    fn value(&mut self) -> String {
        let a = self.a;
        match self.rng.below(8) {
            0 => format!("bnot({a})"),
            1 => format!("0u32 -% {a}"),
            2 => format!("bnot({a}) +% 1u32"),
            3 => format!("{a} +% 1u32"),
            4 => "c +% 1u32".to_string(),
            _ => self.pick(&["0u32", "1u32", "2u32", "z", "x", "i", "y", "m", "c"]),
        }
    }

    /// Một câu lệnh đổi `m`, `c`, `y` (hay `x` khi `x` là `a`).
    fn write(&mut self) -> String {
        let mut targets = vec!["m", "c", "y"];
        if self.a == "x" {
            targets.push("x");
        }
        let v = self.pick(&targets);
        let val = self.value();
        match self.rng.below(9) {
            0 => {
                let p = self.name("p");
                let to = self.pick(&["0u32", "1u32", "z"]);
                format!("{p} ≔ &!{v}; *{p} ← {to};")
            }
            1 => format!("z0(&!{v});"),
            2 => {
                let cond = self.pick(&["x > 1u32", "i % 2u32 == 0u32", "z == 0u32"]);
                format!("⎇ {cond} {{ {v} ← {val}; }}")
            }
            3 => {
                let t = self.name("t");
                format!("μ{t} ≔ {val}; {v} ← {t};")
            }
            _ => format!("{v} ← {val};"),
        }
    }

    /// `μk ≔ bnot(a); μn ≔ k +% 1u32;`, giữa hai câu `k` (hay `a` khi là `x`) có thể bị ghi; trả `(các câu, n)` (FB-LOWBIT-2).
    fn fresh_not(&mut self) -> (String, String) {
        let (k, n) = (self.name("k"), self.name("n"));
        let a = self.a;
        let between = match self.rng.below(8) {
            0 => format!("{k} ← {};", self.value()),
            1 => {
                let p = self.name("p");
                format!("{p} ≔ &!{k}; *{p} ← {};", self.pick(&["0u32", "1u32", "z"]))
            }
            2 => format!("z0(&!{k});"),
            3 => {
                let cond = self.pick(&["x > 1u32", "i % 2u32 == 0u32", "z == 0u32"]);
                format!("⎇ {cond} {{ {k} ← {}; }}", self.value())
            }
            4 => self.write(),
            _ => String::new(),
        };
        (
            format!("μ{k} ≔ bnot({a}); {between} μ{n} ≔ {k} +% 1u32;"),
            n,
        )
    }

    /// Biểu thức đối số có giá trị `base`, có thể ghi biến trong lúc tính.
    fn argument(&mut self, base: &str, depth: u32) -> String {
        match self.rng.below(20) {
            0..=3 => {
                let neg = self.negation();
                let a = self.a;
                let w = match self.rng.below(4) {
                    0 => format!("c ← bnot({a});"),
                    1 => "m ← c +% 1u32;".to_string(),
                    _ => format!("m ← {neg};"),
                };
                format!("{{ {w} {base} }}")
            }
            4..=10 => base.to_string(),
            11..=15 => format!("{{ {} {base} }}", self.write()),
            16 | 17 if depth < 2 => format!("id({})", self.argument(base, depth + 1)),
            _ => {
                let (p, q) = (self.write(), self.write());
                format!("{{ {p} {q} {base} }}")
            }
        }
    }

    fn program(seed: u64) -> String {
        let mut g = Gen {
            rng: progen::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            fresh: 0,
            a: "i",
        };
        if g.rng.below(3) == 0 {
            g.a = "x";
        }
        let a = g.a;
        let mut body = Vec::new();
        body.push(if g.rng.below(3) == 0 {
            "c ← z;".to_string()
        } else {
            format!("c ← bnot({a});")
        });
        if g.rng.below(3) == 0 {
            body.push(g.write());
        }
        let first = if g.rng.below(4) == 0 {
            g.pick(&["z", "0u32", "y"])
        } else {
            g.negation()
        };
        body.push(format!("m ← {first};"));
        if g.rng.below(3) == 0 {
            body.push(g.write());
        }
        let other = match g.rng.below(9) {
            6..=8 => {
                let (statements, n) = g.fresh_not();
                body.push(statements);
                n
            }
            0 => g.negation(),
            1 => {
                let neg = g.negation();
                format!("{{ m ← {neg}; m }}")
            }
            _ => "m".to_string(),
        };
        let (l, r) = (g.argument(a, 0), g.argument(&other, 0));
        let (l, r) = if g.rng.below(2) == 0 { (r, l) } else { (l, r) };
        body.push(format!("i ← i + band({l}, {r});"));
        format!(
            "ƒ z0(p: &!u32) ! ∅ {{ *p ← 0u32; }}\nƒ id(v: u32) → u32 ! ∅ {{ v }}\n\
             ƒ f(at: u32, z: u32) → u32 ! ∅ ⊳ at < 100u32 {{ μi ≔ at + 1u32; μx ≔ 4u32; μy ≔ z; μc ≔ z; μm ≔ z; \
             ⟳ i <= 200u32 {{ {} }} i }}\nƒ main() ! ∅ {{ }}\n",
            body.join(" ")
        )
    }
}

#[test]
fn accepted_low_bit_steps_terminate_fb_lowbit_1_2_3() {
    let n: u64 = std::env::var("GT_LOWBIT_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1500);
    let (mut accepted, mut rejected, mut unusable) = (0u64, 0u64, 0u64);
    for seed in 1..=n {
        let src = Gen::program(seed);
        let (ty, m) = common::mir(&src);
        // vài tổ hợp ghi biến bị luật mượn bác: không dùng được cho oracle này
        if !m.report.diagnostics.is_empty() {
            unusable += 1;
            continue;
        }
        let info = build_prog_info(&ty, &m);
        let mut prover = CertifiedProver::new(ZoneProver::new(24));
        prover.require_kernel = true;
        let o = check_termination(&ty, &m, &info, &mut prover);
        if !o.report.diagnostics.is_empty() {
            rejected += 1;
            continue;
        }
        accepted += 1;
        for (at, z) in [(1u32, 0u32), (2, 1), (63, 0), (5, u32::MAX)] {
            let mut it = Interp::new(&m, 100_000);
            let arg = |v: u32| V::Int(i128::from(v), gt_types::IntTy::U32);
            let out = it.call_key("main::f", vec![arg(at), arg(z)]);
            assert!(
                matches!(out, Outcome::Value(_) | Outcome::Abort(_)),
                "#{seed}: ĐƯỢC NHẬN nhưng không dừng với at={at} z={z}: {out:?}\n{src}"
            );
        }
    }
    eprintln!("nhận {accepted}, bác {rejected}, không dùng được {unusable}");
    if n >= 1500 {
        assert!(
            accepted >= 150 && rejected >= 500 && unusable * 5 <= n,
            "bộ sinh mất phủ: nhận {accepted}, bác {rejected}, không dùng được {unusable}"
        );
    }
}
