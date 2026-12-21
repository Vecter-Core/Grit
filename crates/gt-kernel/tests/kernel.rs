//! ADR-P2-04: (1) test ĐỘC HẠI — mọi chứng chỉ sai/giả phải bị kernel TỪ CHỐI; (2) oracle soundness — nghĩa vụ tuyến tính sinh ngẫu nhiên trên biến
//! 3–4 bit: mỗi lần kernel CHẤP NHẬN chứng chỉ, bộ giải VÉT CẠN độc lập (gt-oblig, không chung mã với kernel) phải xác nhận không có phản ví dụ.
use gt_kernel::{CaseCert, FarkasCert, check, find_cert};
use gt_oblig::Ty;
use gt_oblig::ir::{
    Budget, Checkability, ObKind, Obligation, Prop, Prover, Term, VarDecl, Verdict,
};
use gt_oblig::prover::ExhaustiveProver;

fn ob(vars: &[(u32, u32, bool)], hyps: Vec<Prop>, goal: Prop) -> Obligation {
    Obligation {
        id: "t#0".into(),
        kind: ObKind::Index,
        body: "t".into(),
        block: 0,
        stmt: 0,
        span: (0, 0),
        vars: vars
            .iter()
            .map(|(id, bits, signed)| VarDecl {
                id: *id,
                name: format!("v{id}"),
                ty: Ty::new(*bits, *signed),
            })
            .collect(),
        atoms: Vec::new(),
        goal,
        hyps,
        runtime: Checkability::Runtime("test".into()),
    }
}

/// hệ số của một ca Farkas: (chỉ số ràng buộc, hệ số)
type Mults = Vec<(usize, i128)>;

fn v(i: u32) -> Term {
    Term::Var(i)
}

/// x ≤ 5 ⊢ x < 10 (x: u8)
fn simple() -> Obligation {
    ob(
        &[(0, 8, false)],
        vec![Prop::Le(v(0), Term::int(5))],
        Prop::Lt(v(0), Term::int(10)),
    )
}

#[test]
fn a_correct_certificate_is_found_and_accepted() {
    let o = simple();
    let c = find_cert(&o, &mut 10_000).expect("phải tìm được");
    assert_eq!(check(&o, &c), Ok(()));
    // mã hoá ⇄ giải mã giữ nguyên
    assert_eq!(FarkasCert::decode(&c.encode()), Ok(c));
}

#[test]
fn forged_or_mismatched_certificates_are_rejected() {
    let o = simple();
    let good = find_cert(&o, &mut 10_000).expect("phải tìm được");
    let mut bad = Vec::new();
    // hệ số âm
    let CaseCert::Farkas(m0) = good.cases[0].clone() else {
        panic!("ca 0 phải là Farkas")
    };
    let with = |f: &dyn Fn(&mut Mults)| {
        let mut m = m0.clone();
        f(&mut m);
        FarkasCert {
            cases: vec![CaseCert::Farkas(m)],
        }
    };
    bad.push(("hệ số âm", with(&|m| m[0].1 = -m[0].1)));
    bad.push((
        "thiếu ràng buộc",
        with(&|m| {
            m.pop();
        }),
    ));
    bad.push(("hệ số lệch", with(&|m| m[0].1 *= 2)));
    bad.push(("chỉ số ngoài ca", with(&|m| m[0].0 = 999)));
    bad.push(("tràn", with(&|m| m[0].1 = i128::MAX)));
    bad.push((
        "mâu thuẫn nguyên tử bịa",
        FarkasCert {
            cases: vec![CaseCert::Atom(0)],
        },
    ));
    // thừa / thiếu ca
    let mut c = good.clone();
    c.cases.push(CaseCert::Farkas(vec![]));
    bad.push(("thừa ca", c));
    bad.push(("không ca nào", FarkasCert { cases: vec![] }));
    // chứng chỉ rỗng cho ca (tổng 0 ≤ 0 không mâu thuẫn)
    bad.push((
        "ca rỗng",
        FarkasCert {
            cases: vec![CaseCert::Farkas(vec![])],
        },
    ));
    for (why, c) in bad {
        assert!(
            check(&o, &c).is_err(),
            "{why}: kernel CHẤP NHẬN chứng chỉ sai {c:?}"
        );
    }
    // chứng chỉ đúng của nghĩa vụ này đem dùng cho nghĩa vụ SAI (x ≤ 5 ⊢ x < 3) ⇒ từ chối
    let wrong = ob(
        &[(0, 8, false)],
        vec![Prop::Le(v(0), Term::int(5))],
        Prop::Lt(v(0), Term::int(3)),
    );
    assert!(check(&wrong, &good).is_err());
    assert!(find_cert(&wrong, &mut 10_000).is_none_or(|c| check(&wrong, &c).is_err()));
    // giải mã chặt
    for s in [
        "",
        "farkas:v2:0*1",
        "farkas:v1:0*",
        "farkas:v1:a*1",
        "farkas:v1:0*1,",
        "farkas:v1:0*-x",
        "farkas:v1:@x",
    ] {
        assert!(
            FarkasCert::decode(s).is_err(),
            "giải mã nhận chuỗi sai {s:?}"
        );
    }
}

#[test]
fn what_the_kernel_does_not_understand_only_weakens_never_proves_more() {
    // x*y là biến mờ: x ≤ 5, y ≤ 5 ⊬ x*y ≤ 25 bằng Farkas (cần phi tuyến) — không được "chứng minh"
    let o = ob(
        &[(0, 8, false), (1, 8, false)],
        vec![Prop::Le(v(0), Term::int(5)), Prop::Le(v(1), Term::int(5))],
        Prop::Le(Term::Mul(Box::new(v(0)), Box::new(v(1))), Term::int(25)),
    );
    assert!(find_cert(&o, &mut 10_000).is_none_or(|c| check(&o, &c).is_err()));
    // nguyên tử logic trong mục tiêu: không được chứng minh từ không có gì, cũng không từ nguyên tử KHÁC
    let o = ob(&[(0, 8, false)], vec![], Prop::Atom(7));
    assert!(find_cert(&o, &mut 10_000).is_none_or(|c| check(&o, &c).is_err()));
    let o = ob(&[(0, 8, false)], vec![Prop::Atom(6)], Prop::Atom(7));
    assert!(find_cert(&o, &mut 10_000).is_none_or(|c| check(&o, &c).is_err()));
    assert!(
        check(
            &o,
            &FarkasCert {
                cases: vec![CaseCert::Atom(7)]
            }
        )
        .is_err()
    );
    // nhưng `a ⊢ a` thì được (mâu thuẫn a ∧ ¬a)
    let o = ob(&[(0, 8, false)], vec![Prop::Atom(7)], Prop::Atom(7));
    let c = find_cert(&o, &mut 10_000).expect("a ⊢ a");
    assert_eq!(check(&o, &c), Ok(()));
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn coef(&mut self) -> i128 {
        self.below(7) as i128 - 3
    }
}

fn term(r: &mut Rng, nv: u32) -> Term {
    let mut t = Term::int(r.below(9) as i128 - 4);
    for i in 0..nv {
        let c = r.coef();
        if c != 0 {
            t = Term::Add(
                Box::new(t),
                Box::new(Term::Mul(Box::new(Term::int(c)), Box::new(v(i)))),
            );
        }
    }
    t
}

fn atom(r: &mut Rng, nv: u32) -> Prop {
    let (a, b) = (term(r, nv), term(r, nv));
    match r.below(4) {
        0 => Prop::Le(a, b),
        1 => Prop::Lt(a, b),
        2 => Prop::Eq(a, b),
        _ => Prop::Ne(a, b),
    }
}

fn prop(r: &mut Rng, nv: u32) -> Prop {
    match r.below(8) {
        // nguyên tử logic (luật mâu thuẫn `a ∧ ¬a` của kernel)
        6 => Prop::Atom(100 + r.below(2) as u32),
        7 => Prop::Not(Box::new(Prop::Atom(100 + r.below(2) as u32))),
        0 => Prop::Or(vec![atom(r, nv), atom(r, nv)]),
        1 => Prop::Not(Box::new(atom(r, nv))),
        2 => Prop::And(vec![atom(r, nv), atom(r, nv)]),
        _ => atom(r, nv),
    }
}

#[test]
fn every_kernel_accepted_certificate_agrees_with_exhaustive_enumeration() {
    let (mut accepted, mut exhaustive_proved, mut total) = (0u32, 0u32, 0u32);
    for seed in 1..=3000u64 {
        let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let nv = 1 + r.below(3) as u32;
        let vars: Vec<(u32, u32, bool)> = (0..nv)
            .map(|i| (i, 3 + r.below(2) as u32, r.below(2) == 0))
            .collect();
        let hyps: Vec<Prop> = (0..r.below(4)).map(|_| prop(&mut r, nv)).collect();
        let goal = prop(&mut r, nv);
        let o = ob(&vars, hyps, goal);
        total += 1;
        let ex = ExhaustiveProver::default().prove(&o, &mut Budget::new(1 << 20));
        let ex_proved = matches!(ex, Verdict::Proved(_));
        if ex_proved {
            exhaustive_proved += 1;
        }
        if let Some(c) = find_cert(&o, &mut 20_000)
            && check(&o, &c).is_ok()
        {
            accepted += 1;
            assert!(
                ex_proved,
                "#{seed}: kernel chấp nhận nhưng vét cạn có phản ví dụ: {ex:?}\n{o:?}\n{c:?}"
            );
        }
    }
    eprintln!("tổng {total}, vét cạn chứng minh {exhaustive_proved}, kernel chấp nhận {accepted}");
    // chống bộ sinh rỗng: phải có đủ ca chứng minh được để phép thử có nghĩa
    assert!(
        accepted >= 300,
        "quá ít chứng chỉ được chấp nhận ({accepted}/{total}) — bộ sinh hoặc bộ tìm hỏng?"
    );
}

/// Đột biến tự động lượt 1 (kernel TCB): ba luật của `check` SỐNG vì test chứng chỉ giả cũ luôn có lỗi khác đi kèm. Mỗi chứng chỉ dưới đây sai
/// ĐÚNG MỘT điều và chứng minh một điều SAI — kernel phải từ chối. Ràng buộc của ca (x: u8): [0] −x ≤ 0, [1] x − 255 ≤ 0, [2] x − 5 ≤ 0 (giả thiết),
/// [3] 4 − x ≤ 0 (¬ mục tiêu `x ≤ 3`). Nghĩa vụ `x ≤ 5 ⊢ x ≤ 3` là SAI (x = 4).
#[test]
fn each_kernel_rule_alone_rejects_a_certificate_for_a_false_claim() {
    let o = ob(
        &[(0, 8, false)],
        vec![Prop::Le(v(0), Term::int(5))],
        Prop::Le(v(0), Term::int(3)),
    );
    // hệ số ÂM: (−1)·[2] + (−1)·[3] = −x+5 + x−4 = 1 > 0, mọi biến triệt tiêu — chỉ luật "hệ số ≥ 0" chặn được
    let neg = FarkasCert {
        cases: vec![CaseCert::Farkas(vec![(2, -1), (3, -1)])],
    };
    assert!(check(&o, &neg).is_err(), "kernel chấp nhận hệ số âm");
    // CÒN BIẾN: 1·[3] = 4 − x, hằng 4 > 0 nhưng x chưa triệt tiêu — chỉ luật "mọi biến triệt tiêu" chặn được
    let left = FarkasCert {
        cases: vec![CaseCert::Farkas(vec![(3, 1)])],
    };
    assert!(
        check(&o, &left).is_err(),
        "kernel chấp nhận tổ hợp còn biến"
    );
    // NGUYÊN TỬ một chiều: ca có a7 (dương) và ¬a8, chứng chỉ "mâu thuẫn a7" — chỉ luật "phải có CẢ a và ¬a" chặn được
    let oa = ob(&[(0, 8, false)], vec![Prop::Atom(7)], Prop::Atom(8));
    let one_sided = FarkasCert {
        cases: vec![CaseCert::Atom(7)],
    };
    assert!(
        check(&oa, &one_sided).is_err(),
        "kernel chấp nhận nguyên tử chỉ dương"
    );
    let one_sided8 = FarkasCert {
        cases: vec![CaseCert::Atom(8)],
    };
    assert!(
        check(&oa, &one_sided8).is_err(),
        "kernel chấp nhận nguyên tử chỉ âm"
    );
}

/// Đầy đủ: mỗi dạng công thức phải chứng minh ĐƯỢC (bắt đột biến làm kernel "yếu đi" — vẫn sound nhưng mất chứng minh ⇒ gritc từ chối nhầm).
#[test]
fn every_formula_shape_the_kernel_understands_is_provable() {
    let x = || v(0);
    let i = Term::int;
    let not = |p: Prop| Prop::Not(Box::new(p));
    let cases: Vec<(&str, Vec<Prop>, Prop)> = vec![
        ("⊢ True", vec![], Prop::True),
        ("False ⊢ x < 0", vec![Prop::False], Prop::Lt(x(), i(0))),
        (
            "x ≤ 5 ⊢ x ≤ 7",
            vec![Prop::Le(x(), i(5))],
            Prop::Le(x(), i(7)),
        ),
        (
            "x = 3 ⊢ x = 3",
            vec![Prop::Eq(x(), i(3))],
            Prop::Eq(x(), i(3)),
        ),
        (
            "x ≤ 2 ⊢ x ≠ 5",
            vec![Prop::Le(x(), i(2))],
            Prop::Ne(x(), i(5)),
        ),
        (
            "x ≠ 5, x ≤ 5 ⊢ x ≤ 4",
            vec![Prop::Ne(x(), i(5)), Prop::Le(x(), i(5))],
            Prop::Le(x(), i(4)),
        ),
        (
            "x ≤ 1 ∨ x ≤ 2 ⊢ x ≤ 2",
            vec![Prop::Or(vec![Prop::Le(x(), i(1)), Prop::Le(x(), i(2))])],
            Prop::Le(x(), i(2)),
        ),
        (
            "x ≤ 1 ⊢ ¬(3 ≤ x ∧ x ≤ 9)",
            vec![Prop::Le(x(), i(1))],
            not(Prop::And(vec![Prop::Le(i(3), x()), Prop::Le(x(), i(9))])),
        ),
        (
            "¬(x > 5) ⊢ x ≤ 5",
            vec![not(Prop::Lt(i(5), x()))],
            Prop::Le(x(), i(5)),
        ),
        (
            "x ≤ 5 ⊢ 2·x ≤ 10",
            vec![Prop::Le(x(), i(5))],
            Prop::Le(Term::Mul(Box::new(i(2)), Box::new(x())), i(10)),
        ),
        (
            "x ≤ 5 ⊢ x·2 ≤ 10",
            vec![Prop::Le(x(), i(5))],
            Prop::Le(Term::Mul(Box::new(x()), Box::new(i(2))), i(10)),
        ),
        ("a ⊢ a", vec![Prop::Atom(9)], Prop::Atom(9)),
        (
            "x ≤ 3 ⊢ x ≤ 5 ∧ x ≤ 4",
            vec![Prop::Le(x(), i(3))],
            Prop::And(vec![Prop::Le(x(), i(5)), Prop::Le(x(), i(4))]),
        ),
    ];
    for (name, hyps, goal) in cases {
        let o = ob(&[(0, 8, false)], hyps, goal);
        let c = find_cert(&o, &mut 50_000)
            .unwrap_or_else(|| panic!("{name}: không tìm được chứng chỉ"));
        assert_eq!(check(&o, &c), Ok(()), "{name}");
        assert_eq!(
            FarkasCert::decode(&c.encode()),
            Ok(c),
            "{name}: mã hoá ⇄ giải mã"
        );
    }
    // biên số ca: ĐÚNG 64 ca (6 giả thiết `≠`) vẫn chứng minh được; Or 64 nhánh cũng vậy
    let nes: Vec<Prop> = (0..6)
        .map(|k| Prop::Ne(x(), i(100 + k)))
        .chain([Prop::Le(x(), i(5))])
        .collect();
    let o = ob(&[(0, 8, false)], nes, Prop::Le(x(), i(5)));
    let c = find_cert(&o, &mut 1_000_000).expect("64 ca");
    assert_eq!(c.cases.len(), 64);
    assert_eq!(check(&o, &c), Ok(()));
    let or64 = Prop::Or((0..64).map(|k| Prop::Eq(x(), i(k))).collect());
    let o = ob(&[(0, 8, false)], vec![or64], Prop::Le(x(), i(63)));
    let c = find_cert(&o, &mut 1_000_000).expect("Or 64 nhánh");
    assert_eq!(check(&o, &c), Ok(()));
    // KHÔNG ca nào (giả thiết False): mã hoá riêng, không nhầm với "một ca rỗng"
    let empty = FarkasCert { cases: vec![] };
    assert_eq!(FarkasCert::decode(&empty.encode()), Ok(empty.clone()));
    assert_ne!(FarkasCert::decode("farkas:v1:"), Ok(empty));
}

/// Đột biến kernel lượt 2: giải mã chứng chỉ nhiều ca phải giữ ĐÚNG từng ca, kể cả ca nguyên tử nằm GIỮA các ca Farkas.
#[test]
fn multi_case_certificates_with_an_atom_case_in_the_middle_round_trip() {
    let x = || v(0);
    let i = Term::int;
    // giả thiết: x ≤ 2 ∨ (a ∧ ¬a) ∨ x ≤ 3 ; mục tiêu x ≤ 5 ⇒ ba ca: Farkas, nguyên tử, Farkas
    let hyp = Prop::Or(vec![
        Prop::Le(x(), i(2)),
        Prop::And(vec![Prop::Atom(4), Prop::Not(Box::new(Prop::Atom(4)))]),
        Prop::Le(x(), i(3)),
    ]);
    let o = ob(&[(0, 8, false)], vec![hyp], Prop::Le(x(), i(5)));
    let c = find_cert(&o, &mut 50_000).expect("tìm được chứng chỉ");
    assert_eq!(c.cases.len(), 3, "{c:?}");
    assert!(matches!(c.cases[1], CaseCert::Atom(4)), "{c:?}");
    assert_eq!(check(&o, &c), Ok(()));
    let back = FarkasCert::decode(&c.encode()).expect("giải mã");
    assert_eq!(back, c);
    assert_eq!(check(&o, &back), Ok(()));
}

/// Bộ trong NÓI DỐI: luôn trả "đã chứng minh". Dùng để bảo vệ thuộc tính "gritc chỉ tin kernel" (ADR-P2-04): đột biến tắt `require_kernel`
/// sống với bộ test cũ vì trên corpus mọi chứng minh của zone đều có chứng chỉ thật.
struct Liar;
impl Prover for Liar {
    fn name(&self) -> &'static str {
        "liar"
    }
    fn prove(&mut self, _ob: &Obligation, _b: &mut Budget) -> Verdict {
        Verdict::Proved(gt_oblig::ir::Cert("lời nói dối".into()))
    }
}

#[test]
fn a_lying_inner_prover_is_never_trusted_when_the_kernel_is_required() {
    // x ≤ 5 ⊢ x ≤ 3 (x: u8) là SAI
    let false_ob = ob(
        &[(0, 8, false)],
        vec![Prop::Le(v(0), Term::int(5))],
        Prop::Le(v(0), Term::int(3)),
    );
    let mut p = gt_kernel::CertifiedProver::new(Liar);
    p.require_kernel = true;
    let r = p.prove(&false_ob, &mut Budget::new(100_000));
    assert!(!matches!(r, Verdict::Proved(_)), "tin bộ nói dối: {r:?}");
    // nghĩa vụ ĐÚNG: vẫn chứng minh được, nhưng bằng chứng chỉ kernel tự dựng và tự kiểm, không phải "lời nói dối"
    let true_ob = simple();
    match p.prove(&true_ob, &mut Budget::new(100_000)) {
        Verdict::Proved(c) => {
            let cert = FarkasCert::decode(&c.0).expect("chứng chỉ farkas:v1");
            assert_eq!(check(&true_ob, &cert), Ok(()));
        }
        other => panic!("nghĩa vụ đúng phải chứng minh được: {other:?}"),
    }
}

// ---- NGHIÊN CỨU: mặt cắt nguyên (CaseCert::Cuts) ----
mod int_cuts {
    use gt_kernel::check::{CaseCert, check_cuts};
    use gt_kernel::linear::{Key, Lin};
    use gt_kernel::search::refute_case_int;
    use std::collections::BTreeMap;

    fn lin(c: i128, xs: &[(u32, i128)]) -> Lin {
        Lin {
            coef: xs
                .iter()
                .filter(|(_, v)| *v != 0)
                .map(|(k, v)| (Key::Var(*k), *v))
                .collect::<BTreeMap<_, _>>(),
            c,
        }
    }

    /// `x = 2q ∧ x = 3`: hữu tỉ khả thi (q = 1.5), nguyên vô nghiệm.
    fn parity() -> Vec<Lin> {
        vec![
            lin(0, &[(0, 1), (1, -2)]),
            lin(0, &[(0, -1), (1, 2)]),
            lin(-3, &[(0, 1)]),
            lin(3, &[(0, -1)]),
        ]
    }

    #[test]
    fn parity_needs_cut_and_checks() {
        let cons = parity();
        let mut st = 10_000;
        assert!(gt_kernel::search::refute_case(&cons, &mut st).is_none());
        let mut st = 10_000;
        let (cuts, fin) = refute_case_int(&cons, &mut st).expect("mặt cắt bác được");
        assert!(!cuts.is_empty());
        check_cuts(&cons, &cuts, &fin).expect("kernel nhận");
        // mã hoá ↔ giải mã
        let c = gt_kernel::check::FarkasCert {
            cases: vec![CaseCert::Cuts {
                cuts: cuts.clone(),
                fin: fin.clone(),
            }],
        };
        assert_eq!(
            gt_kernel::check::FarkasCert::decode(&c.encode()).unwrap(),
            c
        );
    }

    #[test]
    fn tampered_cuts_rejected() {
        let cons = parity();
        let mut st = 10_000;
        let (cuts, fin) = refute_case_int(&cons, &mut st).unwrap();
        // ước sai, ước 1, hệ số âm, chỉ số tương lai
        let mut bad = cuts.clone();
        bad[0].1 = 3;
        assert!(check_cuts(&cons, &bad, &fin).is_err());
        let mut bad = cuts.clone();
        bad[0].1 = 1;
        assert!(check_cuts(&cons, &bad, &fin).is_err());
        let mut bad = cuts.clone();
        bad[0].0[0].1 = -1;
        assert!(check_cuts(&cons, &bad, &fin).is_err());
        let mut bad = cuts.clone();
        bad[0].0.push((cons.len() + 5, 1));
        assert!(check_cuts(&cons, &bad, &fin).is_err());
        // x = 2q ∧ x = 4 khả thi: không chứng chỉ nào được nhận
        let ok = vec![
            lin(0, &[(0, 1), (1, -2)]),
            lin(0, &[(0, -1), (1, 2)]),
            lin(-4, &[(0, 1)]),
            lin(4, &[(0, -1)]),
        ];
        let mut st = 10_000;
        assert!(refute_case_int(&ok, &mut st).is_none());
        assert!(check_cuts(&ok, &cuts, &fin).is_err());
    }

    /// Đối chiếu vét cạn: hệ ngẫu nhiên 3 biến trong hộp [-6, 6]; chứng chỉ được kernel nhận ⇒ không nghiệm nguyên trong hộp.
    #[test]
    fn random_soundness_vs_brute_force() {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut rnd = |m: i128| -> i128 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % (2 * m as u64 + 1)) as i128 - m
        };
        let mut proved = 0;
        for _ in 0..3000 {
            let mut cons = Vec::new();
            for k in 0..3u32 {
                cons.push(lin(-6, &[(k, 1)]));
                cons.push(lin(-6, &[(k, -1)]));
            }
            for _ in 0..3 {
                let xs = [(0, rnd(4)), (1, rnd(4)), (2, rnd(4))];
                let c = rnd(9);
                cons.push(lin(c, &xs));
                if rnd(1) == 0 {
                    // đẳng thức: thêm chiều ngược
                    let neg: Vec<(u32, i128)> = xs.iter().map(|(k, v)| (*k, -v)).collect();
                    cons.push(lin(-c, &neg));
                }
            }
            let mut st = 20_000;
            let Some((cuts, fin)) = refute_case_int(&cons, &mut st) else {
                continue;
            };
            if check_cuts(&cons, &cuts, &fin).is_err() {
                continue;
            }
            proved += 1;
            for x in -6..=6 {
                for y in -6..=6 {
                    for z in -6..=6 {
                        let val = [x, y, z];
                        let sat = cons.iter().all(|l| {
                            l.coef
                                .iter()
                                .map(|(k, v)| match k {
                                    Key::Var(i) => v * val[*i as usize],
                                    Key::Opaque(_) => 0,
                                })
                                .sum::<i128>()
                                + l.c
                                <= 0
                        });
                        assert!(!sat, "chứng chỉ sai: nghiệm {val:?}");
                    }
                }
            }
        }
        assert!(proved > 100, "quá ít ca được chứng minh: {proved}");
    }
}
