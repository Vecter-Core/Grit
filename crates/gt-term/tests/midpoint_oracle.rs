//! ADR-M8-06, oracle: vòng và đệ quy chia đôi ngẫu nhiên. Chương trình được NHẬN thì thông dịch MIR phải dừng (giá trị hoặc abort) với mọi tham số.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_kernel::CertifiedProver;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

const N_MAX: i64 = 9;

fn pick<'a>(rng: &mut progen::Rng, xs: &[&'a str]) -> &'a str {
    xs[rng.below(xs.len() as u64) as usize]
}

fn mid(rng: &mut progen::Rng) -> &'static str {
    pick(
        rng,
        &[
            "lo + (hi - lo) / 2i32",
            "lo + (hi - lo) / 2i32",
            "lo + (hi - lo) / 3i32",
            "lo + (hi - lo) / 1i32",
            "lo + (hi - lo + 1i32) / 2i32",
            "hi - (hi - lo) / 2i32",
            "(lo + hi) / 2i32",
            "lo + (lo - hi) / 2i32",
            "lo",
            "hi",
        ],
    )
}

fn update(rng: &mut progen::Rng) -> String {
    let x = pick(rng, &["lo", "hi"]);
    let e = pick(
        rng,
        &["mid", "mid + 1i32", "mid - 1i32", "mid + 0i32", "mid + k"],
    );
    format!("{x} ← {e};")
}

fn generate(rng: &mut progen::Rng) -> String {
    let m = mid(rng);
    let head = "ƒ f(n: i32, k: i32) → i32 ! ∅ ⊳ n >= 0i32 ⊳ n <= 9i32 ⊳ k >= 0i32 ⊳ k <= 1i32";
    if rng.below(4) == 0 {
        // đệ quy trên hai cận
        let base = pick(rng, &["lo == hi", "lo >= hi", "lo != hi", "lo > hi"]);
        let a = pick(
            rng,
            &["mid, hi", "mid + 1i32, hi", "lo, mid", "lo, mid - 1i32"],
        );
        let b = pick(
            rng,
            &["mid, hi", "mid + 1i32, hi", "lo, mid", "lo, mid - 1i32"],
        );
        let variant = pick(rng, &["hi - lo", "hi - lo + 1i32"]);
        return format!(
            "ƒ r(lo: i32, hi: i32, k: i32) → i32 ! ∅ ⊳ lo >= 0i32 ⊳ lo <= 10i32 ⊳ hi >= 0i32 ⊳ hi <= 10i32 ↓ {variant} {{ \
             ⎇ {base} {{ lo }} ⇝ {{ mid ≔ {m}; ⎇ mid < k + 2i32 {{ r({a}, k) }} ⇝ {{ r({b}, k) }} }} }}\n\
             {head} {{ r(0i32, n, k) }}\n"
        );
    }
    let cmp = pick(rng, &["<", "<=", "!="]);
    let variant = pick(rng, &["hi - lo", "hi - lo", "hi - lo + 1i32"]);
    let a = update(rng);
    let body = if rng.below(3) == 0 {
        a
    } else {
        let b = update(rng);
        format!("⎇ mid < k + {}i32 {{ {a} }} ⇝ {{ {b} }}", rng.below(8))
    };
    format!(
        "{head} {{ μlo ≔ 0i32; μhi ≔ n; ⟳ lo {cmp} hi ↓ {variant} {{ mid ≔ {m}; {body} }} lo }}\n"
    )
}

#[test]
fn accepted_halving_programs_terminate_for_every_argument() {
    let n: u64 = std::env::var("GT_MID_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1500);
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
            for b in 0..=1 {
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
    if n >= 1500 {
        assert!(
            accepted >= 100 && rejected >= 600,
            "bộ sinh mất phủ: nhận {accepted}, bác {rejected}"
        );
    }
}
