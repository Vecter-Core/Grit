//! ADR-M8-04, oracle: vòng lặp ngẫu nhiên hai biến có rẽ nhánh lồng nhau. Chương trình được NHẬN thì thông dịch MIR phải dừng (trả giá trị
//! hoặc abort) với MỌI tham số trong `⊳`.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_kernel::CertifiedProver;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

const N_MAX: i64 = 7;
const K_MAX: i64 = 3;

fn action(rng: &mut progen::Rng) -> &'static str {
    [
        "i ← i + 1i32;",
        "i ← i + 1i32;",
        "i ← i + 2i32;",
        "j ← j - 1i32;",
        "j ← j - 1i32;",
        "j ← j - 2i32;",
        "",
        "i ← i - 1i32;",
        "j ← j + 1i32;",
        "i ← i + 1i32; j ← j + 1i32;",
        "i ← i + k;",
        "j ← j - k;",
        "i ← j;",
        "j ← i;",
    ][rng.below(14) as usize]
}

fn block(rng: &mut progen::Rng, depth: u32) -> String {
    if depth >= 3 || rng.below(3) == 0 {
        return action(rng).to_string();
    }
    let at = rng.below(8);
    let cond = match rng.below(5) {
        0 => format!("k < {at}i32 - 2i32"),
        1 => format!("i < {at}i32"),
        2 => format!("j > {at}i32"),
        3 => "(j - i) % 2i32 == 0i32".to_string(),
        _ => format!("j - i > {at}i32"),
    };
    let a = block(rng, depth + 1);
    // thỉnh thoảng `⊡`/`⊠` trong một nhánh: đường đó đứng yên hoặc thoát
    let a = match rng.below(10) {
        0 => format!("{a} ⊡;"),
        1 => format!("{a} ⊠;"),
        _ => a,
    };
    let tail = if rng.below(3) == 0 { action(rng) } else { "" };
    if rng.below(5) == 0 {
        format!("⎇ {cond} {{ {a} }} {tail}")
    } else {
        let b = block(rng, depth + 1);
        format!("⎇ {cond} {{ {a} }} ⇝ {{ {b} }} {tail}")
    }
}

fn generate(rng: &mut progen::Rng) -> String {
    let body = block(rng, 0);
    let variant = ["j - i", "j - i", "j + 20i32 - i", "20i32 - i + j"][rng.below(4) as usize];
    format!(
        "ƒ f(n: i32, k: i32) → i32 ! ∅ ⊳ n >= 0i32 ⊳ n <= {N_MAX}i32 ⊳ k >= 0i32 ⊳ k <= {K_MAX}i32 \
         {{ μi ≔ 0i32; μj ≔ n; ⟳ i < j ↓ {variant} {{ {body} }} i }}\n"
    )
}

#[test]
fn accepted_branching_loops_terminate_for_every_argument() {
    let n: u64 = std::env::var("GT_BRANCH_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(600);
    let (mut accepted, mut rejected) = (0u64, 0u64);
    for seed in 1..=n {
        let mut rng = progen::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let src = generate(&mut rng);
        let (ty, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "#{seed}: {:?}\n{src}",
            common::mir_codes(&m)
        );
        let info = build_prog_info(&ty, &m);
        let mut prover = CertifiedProver::new(ZoneProver::new(24));
        prover.require_kernel = true;
        let o = check_termination(&ty, &m, &info, &mut prover);
        if !o.report.diagnostics.is_empty() {
            rejected += 1;
            continue;
        }
        accepted += 1;
        for a in 0..=N_MAX {
            for b in 0..=K_MAX {
                let mut it = Interp::new(&m, 50_000);
                let arg = |v: i64| V::Int(i128::from(v), gt_types::IntTy::I32);
                let out = it.call_key("main::f", vec![arg(a), arg(b)]);
                assert!(
                    matches!(out, Outcome::Value(_) | Outcome::Abort(_)),
                    "#{seed}: ĐƯỢC NHẬN nhưng không dừng với n={a} k={b}\n{src}"
                );
            }
        }
    }
    eprintln!("nhận {accepted}, bác {rejected}");
    if n >= 600 {
        assert!(
            accepted >= 150 && rejected >= 200,
            "bộ sinh mất phủ: nhận {accepted}, bác {rejected}"
        );
    }
}
