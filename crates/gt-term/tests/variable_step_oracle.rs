//! ADR-M8-03, oracle: vòng lặp ngẫu nhiên tiến/lùi bằng biến hoặc kết quả hàm. Chương trình được NHẬN thì thông dịch MIR phải dừng (trả giá trị
//! hoặc abort vì tràn) với MỌI giá trị tham số trong `⊳`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

const TY: &str = "i32";

/// (nguồn, khoảng của `s`, khoảng của `t`)
fn generate(rng: &mut progen::Rng) -> (String, (i64, i64), (i64, i64)) {
    let mut range = |lows: u64| {
        let lo = rng.below(lows) as i64 - 1;
        (lo, lo + rng.below(3) as i64)
    };
    let (s, t) = (range(4), range(4));
    let up = rng.below(2) == 0;
    let atom =
        |rng: &mut progen::Rng| ["s", "t", "d", "g(i)", "1i32", "0i32"][rng.below(6) as usize];
    let mut body = String::new();
    // `⊡`/`⊠` giữa thân: `⊡` trước bước tiến có thể làm vòng đứng yên
    if rng.below(4) == 0 {
        let k = rng.below(8);
        let jump = ["⊡", "⊠"][rng.below(2) as usize];
        body.push_str(&format!("⎇ i == {k}i32 {{ {jump}; }} "));
    }
    // cận bị sửa trong vòng
    if rng.below(6) == 0 {
        let x = atom(rng);
        body.push_str(&format!("b ← b + {x}; "));
    }
    // bước đổi trong vòng
    if rng.below(5) == 0 {
        let k = rng.below(8);
        let v = atom(rng);
        body.push_str(&format!("⎇ i == {k}i32 {{ d ← {v}; }} "));
    }
    for _ in 0..1 + rng.below(2) {
        let (x, y) = (atom(rng), atom(rng));
        let (fwd, back) = if up { ("+", "-") } else { ("-", "+") };
        let step = match rng.below(10) {
            0..=3 => format!("i ← i {fwd} {x};"),
            4 => format!("i ← i {fwd} {x} {fwd} {y};"),
            5 => format!("i ← i {fwd} {x} {back} {y};"),
            6 => format!("j ← i {fwd} {x}; i ← j;"),
            7 => format!("i ← i {fwd}% {x};"),
            8 if up => format!("i ← {x} + i;"),
            _ => format!("⎇ t > 0i32 {{ i ← i {fwd} {x}; }} ⇝ {{ i ← i {fwd} {y}; }}"),
        };
        body.push_str(&step);
        body.push(' ');
    }
    let (start, cond, variant) = if up {
        (0, "i < b", "b + 40i32 - i")
    } else {
        (20, "i > 20i32 - b", "i + b + 20i32")
    };
    // hậu điều kiện của `g` có thể yếu (không nói bước dương) hoặc chỉ có một phía
    let post = match rng.below(4) {
        0 => format!("⊲ result <= {}i32", s.1),
        1 => format!("⊲ result >= {}i32", s.0),
        _ => format!("⊲ result >= {}i32 ⊲ result <= {}i32", s.0, s.1),
    };
    let src = format!(
        "ƒ g(x: {TY}) → {TY} ! ∅ {post} {{ {}i32 }}\n\
         ƒ f(s: {TY}, t: {TY}) → {TY} ! ∅ ⊳ s >= {}i32 ⊳ s <= {}i32 ⊳ t >= {}i32 ⊳ t <= {}i32 \
         {{ μi ≔ {start}i32; μj ≔ 0i32; μd ≔ 1i32; μb ≔ 20i32; ⟳ {cond} ↓ {variant} {{ {body}}} i }}\n",
        s.0, s.0, s.1, t.0, t.1
    );
    (src, s, t)
}

#[test]
fn accepted_loops_with_variable_steps_terminate_for_every_argument() {
    let n: u64 = std::env::var("GT_STEP_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let (mut accepted, mut rejected) = (0u64, 0u64);
    for seed in 1..=n {
        let mut rng = progen::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (src, s, t) = generate(&mut rng);
        let (ty, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "#{seed}: {:?}\n{src}",
            common::mir_codes(&m)
        );
        let info = build_prog_info(&ty, &m);
        let o = check_termination(&ty, &m, &info, &mut ZoneProver::new(24));
        if !o.report.diagnostics.is_empty() {
            rejected += 1;
            continue;
        }
        accepted += 1;
        for a in s.0..=s.1 {
            for b in t.0..=t.1 {
                let mut it = Interp::new(&m, 200_000);
                let arg = |v: i64| V::Int(i128::from(v), gt_types::IntTy::I32);
                let out = it.call_key("main::f", vec![arg(a), arg(b)]);
                assert!(
                    matches!(out, Outcome::Value(_) | Outcome::Abort(_)),
                    "#{seed}: ĐƯỢC NHẬN nhưng không dừng với s={a} t={b}\n{src}"
                );
            }
        }
    }
    eprintln!("nhận {accepted}, bác {rejected}");
    if n >= 3000 {
        assert!(
            accepted >= 150 && rejected >= 1000,
            "bộ sinh mất phủ: nhận {accepted}, bác {rejected}"
        );
    }
}
