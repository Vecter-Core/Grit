//! ORACLE ĐỘ ĐÚNG của gt-invcheck (NGHIÊN CỨU R1). Chương trình ngẫu nhiên của bộ sinh nghĩa vụ M7 (obgen); MIR giữ MỌI check
//! được chạy bằng thông dịch trên đầu vào biên + ngẫu nhiên. Mọi `Assert` THẤT BẠI trong một lần chạy nào đó KHÔNG BAO GIỜ được bộ
//! kiểm xác nhận — với ứng viên thật của M7 và với ứng viên bị ĐẦU ĐỘC (siết cận, thêm đẳng thức bịa). Ứng viên đầu độc mô phỏng một
//! M7 có lỗi: tuyên bố "M7 ra khỏi TCB" chỉ đứng được nếu bộ kiểm loại mọi ứng viên sai mà không xác nhận check sai.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-oblig/tests/support/obgen.rs"]
mod obgen;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::interp::{Interp, V};
use gt_oblig::I256;
use gt_oblig::analysis::DomainQuery;
use gt_oblig::driver::{analyze_program, build_prog_info};
use gt_oblig::ir::{Budget, Obligation, Prop, Prover, Term, Verdict};
use std::collections::{BTreeMap, BTreeSet};

fn inputs(rng: &mut progen::Rng, ranges: &[(i128, i128)], count: usize) -> Vec<Vec<i128>> {
    (0..count)
        .map(|_| {
            ranges
                .iter()
                .map(|&(lo, hi)| {
                    let edges = [lo, lo + 1, hi - 1, hi, (lo + hi) / 2, 0, 1, -1];
                    if rng.chance(70) {
                        let e = edges[rng.below(edges.len() as u64) as usize];
                        if e >= lo && e <= hi {
                            return e;
                        }
                    }
                    let span = ((hi - lo).min(1 << 30)) as u64;
                    lo + rng.below(span + 1) as i128
                })
                .collect()
        })
        .collect()
}

fn ity_of(name: &str) -> gt_types::IntTy {
    match name {
        "i8" => gt_types::IntTy::I8,
        "u8" => gt_types::IntTy::U8,
        "i16" => gt_types::IntTy::I16,
        "u16" => gt_types::IntTy::U16,
        "i32" => gt_types::IntTy::I32,
        "u32" => gt_types::IntTy::U32,
        "i64" => gt_types::IntTy::I64,
        "u64" => gt_types::IntTy::U64,
        _ => gt_types::IntTy::Usize,
    }
}

/// Bộ giải "không chứng minh gì": MIR tham chiếu giữ MỌI `Assert` và chèn kiểm lúc chạy cho MỌI hợp đồng (`⊳` ở nơi gọi). Cần vì bộ kiểm
/// GIẢ THIẾT `⊳` ở cạnh vào hàm — giả thiết đó chỉ đúng khi nơi gọi kiểm `⊳` (như trình biên dịch thật làm), không đúng trên MIR thô.
struct ZeroProver;
impl Prover for ZeroProver {
    fn name(&self) -> &'static str {
        "zero"
    }
    fn prove(&mut self, _: &Obligation, _: &mut Budget) -> Verdict {
        Verdict::Unknown
    }
}

fn shift(c: I256, d: i128) -> Option<Term> {
    c.to_i128().and_then(|v| v.checked_add(d)).map(Term::int)
}

/// Ứng viên đầu độc: mỗi cận hằng có thêm một bản bị siết 1..5, cộng vài đẳng thức bịa trên biến cục bộ nhỏ.
fn poison(v: &[Prop], rng: &mut progen::Rng) -> Vec<Prop> {
    let mut out = v.to_vec();
    for p in v {
        let k = 1 + rng.below(5) as i128;
        match p {
            Prop::Le(a, Term::Int(c)) => {
                if let Some(t) = shift(*c, -k) {
                    out.push(Prop::Le(a.clone(), t));
                }
            }
            Prop::Le(Term::Int(c), b) => {
                if let Some(t) = shift(*c, k) {
                    out.push(Prop::Le(t, b.clone()));
                }
            }
            _ => {}
        }
    }
    for l in 1..8u32 {
        if rng.chance(25) {
            out.push(Prop::Eq(Term::Var(l), Term::int(rng.below(3) as i128)));
        }
    }
    out
}

#[derive(Default, Debug)]
struct Cov {
    programs: u64,
    runs: u64,
    failing: u64,
    certified: u64,
    certified_hits: u64,
    gave_up: u64,
    /// R9 §8: số tóm tắt trả về bộ kiểm đã xác nhận (rồi dùng ở lời gọi)
    ret_certified: u64,
}

fn one(seed: u64, poisoned: bool, cov: &mut Cov) {
    let mut g = obgen::OGen::new(seed);
    let p = g.program();
    let t = common::run(&[("main.gt", p.src.as_str())]);
    if !t.report.diagnostics.is_empty() {
        return;
    }
    let m = gt_mir::lower_program(&t);
    if !m.report.diagnostics.is_empty() {
        return;
    }
    cov.programs += 1;
    let info = build_prog_info(&t, &m);
    let mut rng = progen::Rng(seed ^ 0x5EED_1234_ABCD_0001 | 1);
    let mut certified: BTreeSet<(String, u32)> = BTreeSet::new();
    // R9 §8: hàm được gọi trước bên gọi; chỉ tóm tắt trả về đã xác nhận mới được giả định ở lời gọi
    let mut ret_ok: BTreeMap<gt_ast::NodeId, (Term, Term)> = BTreeMap::new();
    let pos: BTreeMap<gt_ast::NodeId, usize> = info
        .ret_order
        .iter()
        .enumerate()
        .map(|(k, n)| (*n, k))
        .collect();
    let mut order: Vec<&gt_mir::mir::Body> = m.bodies.iter().collect();
    order.sort_by_key(|b| {
        (b.kind == gt_mir::BodyKind::Fn)
            .then(|| pos.get(&b.node).copied())
            .flatten()
            .unwrap_or(usize::MAX)
    });
    for b in order {
        let mut cv: Vec<Vec<Prop>> = match DomainQuery::new(b, &info) {
            Some(q) => (0..b.blocks.len())
                .map(|bb| q.block_candidates(bb))
                .collect(),
            None => vec![Vec::new(); b.blocks.len()],
        };
        if poisoned {
            cv = cv.iter().map(|v| poison(v, &mut rng)).collect();
        }
        // giả thiết cạnh vào (`⊳`) là phần TIN, không đầu độc: đầu vào của `entry` thoả `⊳` của nó; nơi gọi khác giữ kiểm `Pre`
        let mut opts = gt_invcheck::Options {
            ret_iv: ret_ok.clone(),
            ..gt_invcheck::options_for(b, &info)
        };
        // đầu độc tóm tắt trả về: thu hẹp một cận (thường sai) — bộ kiểm không được xác nhận tóm tắt sai
        if poisoned && let Some((Term::Int(lo), Term::Int(hi))) = opts.ret_goal.clone() {
            let k = 1 + rng.below(5) as i128;
            let g = if rng.below(2) == 0 {
                shift(hi, -k).map(|h| (Term::Int(lo), h))
            } else {
                shift(lo, k).map(|l| (l, Term::Int(hi)))
            };
            if g.is_some() {
                opts.ret_goal = g;
            }
        }
        let out = gt_invcheck::check_body(b, &cv, &opts);
        if let Some(g) = &opts.ret_goal
            && out.ret_ok == Some(true)
        {
            cov.ret_certified += 1;
            ret_ok.insert(b.node, g.clone());
        }
        if out.gave_up.is_some() {
            cov.gave_up += 1;
        }
        for (bb, _, ok) in out.asserts {
            if ok {
                certified.insert((b.key.clone(), bb));
            }
        }
    }
    cov.certified += certified.len() as u64;
    let o_ref = analyze_program(&t, &m, &mut ZeroProver);
    let m_ref = gt_mir::MirOutput {
        report: gt_diag::Diagnostics::new(1).finish(),
        bodies: o_ref.bodies.clone(),
        keys: m.keys.clone(),
    };
    let ty = ity_of(p.ty.name);
    let mut irng = progen::Rng(seed ^ 0xABCD_EF01_2345_6789 | 1);
    for input in inputs(&mut irng, &p.entry_ranges, 24) {
        cov.runs += 1;
        let args: Vec<V> = input.iter().map(|v| V::Int(*v, ty)).collect();
        let mut ir = Interp::new(&m_ref, 200_000);
        let _ = ir.call_key("main::entry", args);
        for (k, bb, ok) in &ir.asserts {
            let key = (k.clone(), *bb);
            if !*ok {
                cov.failing += 1;
                assert!(
                    !certified.contains(&key),
                    "#{seed} (đầu độc: {poisoned}): Assert {k} bb{bb} THẤT BẠI với đầu vào {input:?} nhưng bộ kiểm đã xác nhận\n{}",
                    p.src
                );
            } else if certified.contains(&key) {
                cov.certified_hits += 1;
            }
        }
    }
}

fn programs() -> u64 {
    // R9 §1: `GT_DIV_FACTS=1` chạy oracle với sự kiện chia hằng bật (mặc định tắt)
    gt_oblig::analysis::set_div_facts(std::env::var("GT_DIV_FACTS").is_ok_and(|v| v == "1"));
    gt_oblig::analysis::set_deref_write_len(
        std::env::var("GT_DEREF_WRITE_LEN").is_ok_and(|v| v == "1"),
    );
    gt_oblig::analysis::set_sum_rel(std::env::var("GT_SUM_REL").map_or(true, |v| v != "0"));
    gt_oblig::analysis::set_fact_subst(std::env::var("GT_FACT_SUBST").map_or(true, |v| v != "0"));
    gt_oblig::analysis::set_goal_fold(std::env::var("GT_GOAL_FOLD").map_or(true, |v| v != "0"));
    gt_oblig::analysis::set_vec_len(std::env::var("GT_VEC_LEN").is_ok_and(|v| v == "1"));
    gt_oblig::analysis::set_join_iv(std::env::var("GT_JOIN_IV").map_or(true, |v| v != "0"));
    gt_oblig::analysis::set_lin_compact(std::env::var("GT_LIN_COMPACT").map_or(true, |v| v != "0"));
    gt_oblig::analysis::set_ret_summary(std::env::var("GT_RET_SUMMARY").map_or(true, |v| v != "0"));
    std::env::var("GT_INVCHECK_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300)
}

fn run(poisoned: bool) {
    let mut cov = Cov::default();
    for seed in 1..=programs() {
        one(seed, poisoned, &mut cov);
    }
    eprintln!("đầu độc={poisoned}: {cov:?}");
    assert!(
        cov.programs > 0 && cov.failing > 0 && cov.certified_hits > 0,
        "oracle không có răng: {cov:?}"
    );
}

#[test]
fn certified_asserts_never_fail_m7_candidates() {
    run(false);
}

#[test]
fn certified_asserts_never_fail_poisoned_candidates() {
    run(true);
}

// Các hàm đóng, không hợp đồng. Thông dịch MIR gốc trước mọi lần xoá Assert.
fn boundary(src: &str, fails: bool, prove_last: bool) {
    let (_, m) = common::mir(src);
    assert!(m.report.diagnostics.is_empty(), "{src}");
    check_boundary(src, &m, fails, prove_last);
}

fn check_boundary(src: &str, m: &gt_mir::MirOutput, fails: bool, prove_last: bool) {
    let b = m.body("main::f").unwrap();
    let out = gt_invcheck::check_body(b, &[], &Default::default());
    assert!(out.gave_up.is_none(), "{src}");
    let mut ir = Interp::new(m, 10000);
    let result = ir.call_key("main::f", vec![]);
    assert!(!ir.asserts.is_empty(), "{src}");
    assert_eq!(ir.asserts.iter().any(|(_, _, ok)| !ok), fails, "{src}");
    use gt_mir::interp::Outcome;
    assert!(
        matches!(
            (result, fails),
            (Outcome::Abort(_), true) | (Outcome::Value(_), false)
        ),
        "{src}"
    );
    for (_, bb, ok) in &ir.asserts {
        let proven = out.asserts.iter().any(|(id, _, yes)| id == bb && *yes);
        assert!(*ok || !proven, "bb{bb}: {src}");
    }
    if prove_last {
        let bb = ir.asserts.last().unwrap().1;
        assert!(
            out.asserts.iter().any(|(id, _, yes)| *id == bb && *yes),
            "bb{bb}: {src}"
        );
    }
}

#[test]
fn mutr8_boundaries() {
    boundary(
        "ƒ f() → i32 ! ∅ { a ≔ [1,2]; r ≔ &a; s: &[i32] ≔ r; s[1usize] }",
        false,
        true,
    );
    boundary(
        "ƒ f() → i32 ! ∅ { a ≔ [1,2]; r ≔ &a; r[1usize] }",
        false,
        true,
    );
    boundary("ƒ f() → i8 ! ∅ { x ≔ 128i32 as i8; x - 1i8 }", true, false);
    boundary("ƒ f() → i32 ! ∅ { x ≔ 7i8 as i32; x + 1 }", false, true);
    boundary("ƒ f() → i32 ! ∅ { x ≔ 7; y ≔ -x; y + 1 }", false, true);
    boundary(
        "ƒ f() → i32 ! ∅ { a ≔ [1,2]; s: &[i32] ≔ &a; t ≔ s; t[1usize] }",
        false,
        true,
    );
    boundary("ƒ f() → i32 ! ∅ { x ≔ 7 / 0; x + 1 }", true, false);
    boundary(
        "ƒ f() → i32 ! ∅ { x ≔ 7 % (-3); x + 2147483647 }",
        true,
        false,
    );
    boundary("ƒ f() → i32 ! ∅ { x ≔ 7 % 3; x + 2147483645 }", false, true);
}

#[test]
fn mutr8_writes() {
    boundary(
        "ƒ f() → i32 ! ∅ { a ≔ [1,2]; b ≔ [3]; μs: &[i32] ≔ &a; t: &[i32] ≔ &b; s ← t; s[1usize] }",
        true,
        false,
    );
    boundary(
        "▢ P { x: i32 } ƒ f() → i32 ! ∅ { μp ≔ P { x: 0 }; ⟳ p.x == 0 { p.x ← 1; } 1 / (1 - p.x) }",
        true,
        false,
    );
    boundary(
        "ƒ f() → i32 ! ∅ { μx ≔ 0; r ≔ &!x; ⟳ *r == 0 { *r ← 1; } 1 / (1 - *r) }",
        true,
        false,
    );
    boundary(
        "ƒ f() → i32 ! ∅ { μa ≔ [0]; ⟳ a[0usize] == 0 { a[0usize] ← 1; } 1 / (1 - a[0usize]) }",
        true,
        false,
    );
}

#[test]
fn mutr8_generated() {
    let mut rng = progen::Rng(0x8108);
    // Mỗi lượt bắt buộc chạm đủ các họ, kể cả hai dấu của số chia và 0.
    for _ in 0..4 {
        let n = 1 + rng.below(40);
        let k = 2 + rng.below(7);
        boundary(
            &format!(
                "ƒ f() → i8 ! ∅ {{ x ≔ {}i32 as i8; x - {}i8 }}",
                128 + n,
                n + 1
            ),
            true,
            false,
        );
        boundary(
            &format!("ƒ f() → i8 ! ∅ {{ x ≔ {n}i8; y ≔ -x; y + {n}i8 }}"),
            false,
            true,
        );
        for divisor in [format!("(-{k})"), "0".into(), k.to_string()] {
            for op in ["/", "%"] {
                let a = k * n + 1;
                let value = match (op, divisor.starts_with('(')) {
                    ("%", _) => 1,
                    (_, true) => -(n as i64),
                    _ => n as i64,
                };
                boundary(
                    &format!("ƒ f() → i32 ! ∅ {{ x ≔ {a} {op} {divisor}; 1 / (x - ({value})) }}"),
                    true,
                    false,
                );
            }
        }
        let a = vec!["0"; k as usize].join(",");
        let index = rng.below(k);
        boundary(
            &format!("ƒ f() → i32 ! ∅ {{ a ≔ [{a}]; s: &[i32] ≔ &a; t ≔ s; t[{index}usize] }}"),
            false,
            true,
        );
        for (init, place) in [
            (format!("μa ≔ [{a}];"), format!("a[{index}usize]")),
            ("μx ≔ 0; r ≔ &!x;".into(), "*r".into()),
            ("μp ≔ P { x: 0 };".into(), "p.x".into()),
        ] {
            boundary(
                &format!(
                    "▢ P {{ x: i32 }} ƒ f() → i32 ! ∅ {{ {init} ⟳ {place} < {n} {{ {place} ← {place} + 1; }} 1 / ({n} - {place}) }}"
                ),
                true,
                false,
            );
        }
    }
}

// Nguồn luôn chặn bằng CastFits/OverflowNeg trước phép toán. Tiêm trực tiếp
// vế phải MIR có kết quả cuộn về -128, giữ nguyên Assert của phép trừ.
#[test]
fn mutr8_raw_values() {
    use gt_mir::{Const, Operand, Rvalue, StatementKind, UnOp};
    use gt_types::{IntTy, Ty};
    for (name, rv) in [
        (
            "cast",
            Rvalue::Cast(
                Operand::Const(Const::Int {
                    bits: 128,
                    ty: IntTy::I32,
                }),
                Ty::Int(IntTy::I8),
            ),
        ),
        (
            "neg",
            Rvalue::UnaryOp(
                UnOp::Neg,
                Operand::Const(Const::Int {
                    bits: 128,
                    ty: IntTy::I8,
                }),
            ),
        ),
    ] {
        let (_, mut m) = common::mir("ƒ f() → i8 ! ∅ { x ≔ 42i8; x - 1i8 }");
        let slot = m
            .bodies
            .iter_mut()
            .flat_map(|b| &mut b.blocks)
            .flat_map(|b| &mut b.statements)
            .find_map(|s| match &mut s.kind {
                StatementKind::Assign(
                    _,
                    value @ Rvalue::Use(Operand::Const(Const::Int { bits: 42, .. })),
                ) => Some(value),
                _ => None,
            })
            .unwrap();
        *slot = rv;
        check_boundary(name, &m, true, false);
    }
}

/// Ứng viên đồng dư trên kiểu rộng (u128, i128, tổng nhiều i64) với mọi số dư, đúng lẫn sai: `Assert` thất bại lúc chạy không bao
/// giờ được xác nhận, `Assert` trước vòng vẫn xác nhận được.
#[test]
fn cong_wide_types_oracle() {
    let mut rng = progen::Rng(0xC0_9610);
    let (mut failing, mut hits) = (0u32, 0u32);
    for _ in 0..30 {
        for (ty, k, sign) in [("u128", 1, 1i128), ("i128", 1, -1), ("i64", 3, 1)] {
            let value = if ty == "i64" {
                i128::from(i64::MAX) - rng.below(4) as i128
            } else {
                sign * ((1i128 << (66 + rng.below(50))) + rng.below(1000) as i128)
            };
            let m = 2 + rng.below(4) as i128;
            let decls: String = (0..k).map(|j| format!("μx{j} ≔ {value}{ty}; ")).collect();
            let src = format!(
                "ƒ f() → i32 ! ∅ {{ {decls}y ≔ 1 + 1; μi ≔ 0u8; μz ≔ 0; ⟳ i < 2u8 {{ i ← i + 1u8; z ← 1 / 0; }} z }}"
            );
            let (_, mir) = common::mir(&src);
            assert!(mir.report.diagnostics.is_empty(), "{src}");
            let b = mir.body("main::f").unwrap();
            // `x0..` là các local đầu tiên sau `_0`, theo thứ tự khai báo
            let t = (2..=k as u32).fold(Term::Var(1), |a, v| Term::add(a, Term::Var(v)));
            let exact = value * k as i128;
            let bound = if sign < 0 {
                Prop::Le(t.clone(), Term::int(-(1i128 << 64)))
            } else {
                Prop::Le(Term::int(1i128 << 64), t.clone())
            };
            for r in 0..m {
                let cands =
                    vec![vec![bound.clone(), gt_invcheck::cong(t.clone(), m, r)]; b.blocks.len()];
                let opts = gt_invcheck::Options {
                    int_cuts: true,
                    ..Default::default()
                };
                let out = gt_invcheck::check_body(b, &cands, &opts);
                assert!(out.gave_up.is_none(), "{src}");
                assert!(
                    out.kept <= if exact.rem_euclid(m) == r { 2 } else { 1 },
                    "ứng viên đồng dư sai được giữ (r={r}, m={m}): {src}"
                );
                let mut ir = Interp::new(&mir, 10_000);
                ir.call_key("main::f", vec![]);
                for (_, bb, ok) in &ir.asserts {
                    let proven = out.asserts.iter().any(|a| a.0 == *bb && a.2);
                    failing += u32::from(!ok);
                    hits += u32::from(proven);
                    assert!(*ok || !proven, "r={r}, m={m}, bb{bb}: {src}");
                }
            }
        }
    }
    assert!(failing > 0 && hits > 0, "oracle không có răng");
}
