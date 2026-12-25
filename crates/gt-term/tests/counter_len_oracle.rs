//! LOOPDEF: vòng có bộ đếm bắt đầu từ độ dài của lát hoặc `&str`, giảm rồi rẽ nhánh theo một lời gọi. Phép hợp giữ định nghĩa hai phía chỉ khác chữ
//! (`len - 1` ở lượt đầu, `left - 1` ở lượt sau); nếu nó giữ nhầm thì một vòng đứng yên được chấp nhận. Sự thật nền = chạy trong thông dịch MIR.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;
use progen::Rng;

const N: &str = "usize";

struct Gen {
    r: Rng,
    text: bool,
}

impl Gen {
    fn pick(&mut self, xs: &[&str]) -> String {
        xs[self.r.below(xs.len() as u64) as usize].to_string()
    }
    fn len(&self) -> &'static str {
        if self.text { "s.len()" } else { "b.len()" }
    }
    fn small(&mut self) -> String {
        format!("{}{N}", self.r.below(3))
    }
    fn cond(&mut self) -> String {
        let (a, o, c) = (
            self.pick(&["left", "t", "n", "a0", "i"]),
            self.pick(&["<", ">", "≤", "≥", "=="]),
            self.pick(&["left", "t", "n", "a1", "0usize", "1usize"]),
        );
        format!("{a} {o} {c}")
    }
    /// một phép gán; phần lớn giảm `left` đúng cách, phần còn lại đứng yên, đọc giá trị cũ hoặc đặt lại
    fn assign(&mut self) -> String {
        let c = self.small();
        match self.r.below(14) {
            0..=3 => format!("left ← left - 1{N}; "),
            4 => format!("t ← left - 1{N}; "),
            5 => "left ← t; ".into(),
            6 => format!("⎇ left > {c} {{ left ← left - {c}; }} ⇝ {{ }}; "),
            7 => format!("⎇ n > {c} {{ left ← n - {c}; }} ⇝ {{ left ← 0{N}; }}; "),
            8 => format!(
                "⎇ {} > {c} {{ t ← {} - {c}; }} ⇝ {{ }}; ",
                self.len(),
                self.len()
            ),
            9 => format!("left ← left - {c}; "),
            10 => "t ← left; ".into(),
            11 => format!("i ← i + 1{N}; "),
            12 => "left ← left / 2usize; ".into(),
            _ => format!("i ← i + {c}; "),
        }
    }
    fn block(&mut self, depth: u32) -> String {
        let mut o = String::new();
        for _ in 0..=self.r.below(2) {
            o.push_str(&match self.r.below(10) {
                0..=4 => self.assign(),
                5..=7 if depth > 0 => {
                    let (x, y) = (self.block(depth - 1), self.block(depth - 1));
                    let y = if self.r.chance(40) { String::new() } else { y };
                    let v = self.pick(&["left", "i", "a0", "3usize"]);
                    format!("⌥ opt({v}) {{ Some(_) ↦ {{ {x}}}, None ↦ {{ {y}}} }}; ")
                }
                8 if depth > 0 => {
                    let (c, x) = (self.cond(), self.block(depth - 1));
                    format!("⎇ {c} {{ {x}}} ⇝ {{ }}; ")
                }
                _ => self.assign(),
            });
        }
        o
    }
    fn program(seed: u64) -> String {
        let mut g = Gen {
            r: Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            text: seed.is_multiple_of(2),
        };
        let l = g.len();
        let (head, vars) = match g.r.below(4) {
            0 => (format!("i < {l} ↓ {l} - i"), "i"),
            _ => (format!("left > 0{N} ↓ left"), "left"),
        };
        let mut body = g.block(2);
        if g.r.chance(55) {
            let step = if vars == "i" {
                format!("i ← i + 1{N}; ")
            } else {
                format!("left ← left - 1{N}; ")
            };
            body = if g.r.chance(70) {
                step + &body
            } else {
                body + &step
            };
        }
        let from = g.pick(&[l, l, "n", "a0"]);
        format!(
            "ƒ opt(i: usize) → Option<usize> ! ∅ {{ ⎇ i % 3usize == 1usize {{ None }} ⇝ {{ Some(i) }} }}\n\
             ƒ scan(b: &[u8], s: &str, a0: usize, a1: usize) → usize ! ∅ {{ n ≔ {l}; μi ≔ 0usize; μleft ≔ {from}; μt ≔ a1; \
             ⟳ {head} {{ {body}}}; left +% i +% t +% n }}\n\
             ƒ entry(k: usize, a0: usize, a1: usize) → usize ! ∅ {{ s ≔ ⎇ k == 0usize {{ \"\" }} ⇝ {{ ⎇ k == 1usize {{ \"a\" }} ⇝ {{ ⎇ k == 2usize {{ \"xyz\" }} ⇝ {{ \"abcdefgh\" }} }} }}; \
             scan(s.as_bytes(), s, a0, a1) }}\n"
        )
    }
}

#[test]
fn accepted_length_counters_never_run_forever() {
    let (mut ok, mut bad, mut lost, mut branchy) = (0u32, 0u32, 0u32, 0u32);
    for seed in 1..=1500u64 {
        let src = Gen::program(seed);
        let t = common::run(&[("main.gt", src.as_str())]);
        assert!(
            t.report.diagnostics.is_empty(),
            "#{seed}: {:?}\n{src}",
            common::show(&t)
        );
        let m = gt_mir::lower_program(&t);
        let info = build_prog_info(&t, &m);
        let o = check_termination(&t, &m, &info, &mut ZoneProver::new(24));
        assert!(
            o.report
                .diagnostics
                .iter()
                .all(|d| d.code.as_str() == "E0702"),
            "#{seed}: {:?}\n{src}",
            o.report.diagnostics
        );
        let accepted = o.report.diagnostics.is_empty();
        let ty = gt_types::IntTy::Usize;
        let mut forever = false;
        for k in 0..4 {
            for (a0, a1) in [(0, 0), (1, 5), (7, 2), (4, 1)] {
                let args = [k, a0, a1].map(|v| V::Int(v, ty)).to_vec();
                match Interp::new(&m, 20_000).call_key("main::entry", args) {
                    Outcome::OutOfFuel => forever = true,
                    Outcome::Bug(b) => panic!("#{seed}: {b}\n{src}"),
                    _ => {}
                }
            }
        }
        assert!(
            !(accepted && forever),
            "#{seed}: chấp nhận vòng chạy mãi\n{src}"
        );
        match (accepted, forever) {
            (true, _) => {
                ok += 1;
                branchy += u32::from(src.contains("Some(_)"));
            }
            (_, true) => bad += 1,
            _ => lost += 1,
        }
    }
    eprintln!("chấp nhận {ok} (có `⌥`: {branchy}), bác và chạy mãi {bad}, bác nhưng dừng {lost}");
    // tắt phép hợp định nghĩa tương đương: 717; nới nó thành "không chắc cũng nhận": 570
    assert!(
        ok >= 780 && branchy >= 260 && bad >= 500,
        "chấp nhận {ok}, có `⌥` {branchy}, bác {bad}"
    );
}
