//! Đổi biến phụ (FB-LOWBIT-1): với mỗi luật M8 viết lại thân, lấy một vòng ĐÚNG, chèn mọi phép ghi (thẳng, qua `&!`, qua lời gọi, có điều kiện)
//! vào mọi biến của nó ở mọi vị trí trong thân. Chương trình được NHẬN thì thông dịch MIR phải dừng. Bộ soát ADR-M8-39 có thể chung giả định với
//! luật nó soát; phép chạy thật ở đây không chung giả định nào.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn certified() -> CertifiedProver<ZoneProver> {
    let mut p = CertifiedProver::new(ZoneProver::new(24));
    p.require_kernel = true;
    p
}

const ITEMS: &str = "▢ Q { i: u32 }\n\
    ƒ set(p: &!u32, v: u32) ! ∅ { *p ← v; }\n\
    ƒ put(p: &!bool, v: bool) ! ∅ { *p ← v; }\n\
    ƒ reset(q: &!Q) ! ∅ { q.i ← 0u32; }\n\
    ƒ same<'a>(q: &!'a Q) → &!'a Q ! ∅ { q }\n";

struct Seed {
    name: &'static str,
    decl: &'static str,
    cond: &'static str,
    body: &'static [&'static str],
    /// biến `u32` (hay trường) được đổi
    nums: &'static [&'static str],
    flags: &'static [&'static str],
    extra: &'static [&'static str],
}

const SEEDS: &[Seed] = &[
    Seed {
        name: "lowbit",
        decl: "μi ≔ 0u32; ⎇ a0 == 0u32 { ⏎; } μa ≔ a0;",
        cond: "i < lim",
        body: &["μm ≔ 0u32 -% a;", "μs ≔ band(a, m);", "i ← i + s;"],
        nums: &["i", "a", "m", "s"],
        flags: &[],
        extra: &[],
    },
    Seed {
        name: "pop",
        decl: "μx ≔ a0;",
        cond: "x ≠ 0u32",
        body: &["μm ≔ x - 1u32;", "x ← band(x, m);"],
        nums: &["x", "m"],
        flags: &[],
        extra: &[],
    },
    Seed {
        name: "shr",
        decl: "μx ≔ a0;",
        cond: "x > 0u32",
        body: &["μh ≔ shr(x, 1u32);", "x ← h;"],
        nums: &["x", "h"],
        flags: &[],
        extra: &["x ← h + 2u32;"],
    },
    // chia thật cho 2: `x ← h + 2` đứng yên ở 4
    Seed {
        name: "shr2",
        decl: "μx ≔ a0;",
        cond: "x > 3u32",
        body: &["μh ≔ shr(x, 1u32);", "x ← h;"],
        nums: &["x", "h"],
        flags: &[],
        extra: &["x ← h + 2u32;"],
    },
    Seed {
        name: "co",
        decl: "μi ≔ 0u32; μdone ≔ false;",
        cond: "i < lim ∧ ¬done",
        body: &["⎇ i == 3u32 { done ← true; } ⇝ { i ← i + 1u32; }"],
        nums: &["i"],
        flags: &["done"],
        extra: &[],
    },
    Seed {
        name: "tach",
        decl: "μi ≔ 0u32; μj ≔ 0u32;",
        cond: "i < lim ∨ j < a0 ↓ (lim - i) + (a0 - j)",
        body: &["⎇ i < lim { i ← i + 1u32; } ⇝ { j ← j + 1u32; }"],
        nums: &["i", "j"],
        flags: &[],
        extra: &[],
    },
    Seed {
        name: "quen",
        decl: "μx ≔ Q { i: 0u32 };",
        cond: "x.i < lim",
        body: &["x.i ← x.i + 1u32;"],
        nums: &["x.i"],
        flags: &[],
        extra: &[
            "reset(&!x);",
            "r ≔ &!x; reset(r);",
            "r ≔ same(&!x); r.i ← 0u32;",
            "r ≔ same(&!x); reset(r);",
        ],
    },
    Seed {
        name: "tich",
        decl: "μi ≔ 1u32;",
        cond: "2u32 * i < lim",
        body: &["i ← i + 1u32;"],
        nums: &["i"],
        flags: &[],
        extra: &["μz ≔ 0u32 * i; i ← i - 1u32 + z;", "i ← 2u32 * i - i;"],
    },
    Seed {
        name: "bao-hoa",
        decl: "μi ≔ 0u32; μst ≔ 1u32;",
        cond: "i < lim",
        body: &["i ← i +^ st;"],
        nums: &["i", "st"],
        flags: &[],
        extra: &["i ← i +^ 0u32;", "i ← i -^ st;", "i ← i -^ 1u32;"],
    },
    Seed {
        name: "loi-thoat",
        decl: "μi ≔ 0u32; μt ≔ 0u32;",
        cond: "i ≠ a0",
        body: &[
            "i ← (i + 3u32) % 97u32;",
            "t ← t + 1u32;",
            "⎇ t >= lim { ⊠; }",
        ],
        nums: &["i", "t"],
        flags: &[],
        extra: &[],
    },
];

fn writes(s: &Seed) -> Vec<String> {
    let mut out: Vec<String> = s.extra.iter().map(|w| (*w).to_string()).collect();
    for v in s.nums {
        for val in ["0u32", "1u32", "a0", "lim"] {
            out.push(format!("{v} ← {val};"));
            out.push(format!("p ≔ &!{v}; *p ← {val};"));
            out.push(format!("set(&!{v}, {val});"));
        }
        out.push(format!("{v} ← {v} -^ 1u32;"));
        out.push(format!("set(&!{v}, {v} -^ 1u32);"));
    }
    for v in s.flags {
        for val in ["true", "false"] {
            out.push(format!("{v} ← {val};"));
            out.push(format!("p ≔ &!{v}; *p ← {val};"));
            out.push(format!("put(&!{v}, {val});"));
        }
    }
    let guarded: Vec<String> = out
        .iter()
        .map(|w| format!("⎇ a0 % 2u32 == 0u32 {{ {w} }}"))
        .collect();
    out.extend(guarded);
    out
}

#[test]
fn a_loop_with_an_auxiliary_changed_behind_the_rule_still_terminates_when_accepted_fb_lowbit_1() {
    let mut hangs = Vec::new();
    // chương trình sai kiểu làm bộ dựng panic: im đi trong lúc lọc
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for s in SEEDS {
        let mut accepted = 0usize;
        let mut variants = vec![s.body.join(" ")];
        for w in writes(s) {
            for at in 0..=s.body.len() {
                let mut body: Vec<&str> = s.body.to_vec();
                body.insert(at, &w);
                variants.push(body.join(" "));
            }
        }
        for body in variants {
            let src = format!(
                "{ITEMS}ƒ f(a0: u32, lim: u32) ! ∅ {{ {} ⟳ {} {{ {body} }} }}\nƒ main() ! ∅ {{ }}\n",
                s.decl, s.cond
            );
            // phép ghi sai kiểu hay bị bộ kiểm mượn bác thì không phải chương trình cần xét
            let Some((ty, m)) = lowered(&src) else {
                continue;
            };
            let info = build_prog_info(&ty, &m);
            let o = check_termination(&ty, &m, &info, &mut certified());
            if !o.report.diagnostics.is_empty() {
                continue;
            }
            accepted += 1;
            for (a0, lim) in [
                (0, 9),
                (1, 9),
                (2, 9),
                (4, 9),
                (5, 40),
                (12, 7),
                (96, 5),
                (7, 0),
            ] {
                let mut it = Interp::new(&m, 100_000);
                let arg = |v: u32| V::Int(i128::from(v), gt_types::IntTy::U32);
                if matches!(
                    it.call_key("main::f", vec![arg(a0), arg(lim)]),
                    Outcome::OutOfFuel
                ) {
                    hangs.push(format!("{}: a0={a0} lim={lim} {body}", s.name));
                    break;
                }
            }
        }
        // mất phủ: không còn chương trình nào được nhận thì luật không được thử
        if accepted == 0 {
            hangs.push(format!("{}: không nhận", s.name));
        }
        eprintln!("{}: nhận {accepted}", s.name);
    }
    std::panic::set_hook(hook);
    assert!(
        hangs.is_empty(),
        "{} chương trình ĐƯỢC NHẬN mà không dừng:\n{}",
        hangs.len(),
        hangs
            .iter()
            .take(12)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn lowered(src: &str) -> Option<(gt_types::TypesOutput, gt_mir::MirOutput)> {
    std::panic::catch_unwind(|| common::mir(src))
        .ok()
        .filter(|(_, m)| m.report.diagnostics.is_empty())
}

/// Vòng chạy mãi dựng riêng cho từng định nghĩa mà luật và bộ soát cùng tin: phải bị bác.
const ENDLESS: &[(&str, u32, u32)] = &[
    // `shr(x, n) = x / 2ⁿ`: với `a0 ≥ 2³¹`, `h = 1` và `i` đứng yên
    (
        "μi ≔ 0u32; ⟳ i < lim { h ≔ shr(a0, 31u32); i ← i + 1u32 - h; }",
        4_294_967_295,
        9,
    ),
    (
        "μx ≔ a0; ⟳ x > 3u32 { h ≔ shr(x, 1u32); x ← h + 2u32; }",
        4,
        0,
    ),
    (
        "μx ≔ a0; ⟳ x > 1u32 { h ≔ shr(x, 1u32); d ≔ x - h; x ← x - d + 1u32; }",
        2,
        0,
    ),
];

#[test]
fn a_loop_that_only_a_wrong_definition_would_end_is_rejected() {
    for &(body, a0, lim) in ENDLESS {
        let src = format!("ƒ f(a0: u32, lim: u32) ! ∅ {{ {body} }}\nƒ main() ! ∅ {{ }}\n");
        let (ty, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "{:?}",
            common::mir_codes(&m)
        );
        let info = build_prog_info(&ty, &m);
        let o = check_termination(&ty, &m, &info, &mut certified());
        let arg = |v: u32| V::Int(i128::from(v), gt_types::IntTy::U32);
        let out = Interp::new(&m, 100_000).call_key("main::f", vec![arg(a0), arg(lim)]);
        assert!(
            matches!(out, Outcome::OutOfFuel),
            "ca này phải chạy mãi: {body}"
        );
        assert!(!o.report.diagnostics.is_empty(), "được nhận: {body}");
    }
}
