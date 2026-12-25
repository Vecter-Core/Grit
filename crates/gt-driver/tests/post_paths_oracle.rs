//! ADR-M8-13: oracle độ ĐÚNG cho hậu điều kiện chứng minh theo từng đường và cho quan hệ của `result`. Sinh hàm ngẫu nhiên (nhánh lồng nhau,
//! trả sớm, vòng lặp, gán lại) với `⊲` ngẫu nhiên có `∧`/`∨`. M7 không phát N0902/E0902 cho hàm ⇒ đã chứng minh; `Checks::All` vẫn chèn
//! kiểm tra lúc chạy nên nếu thông dịch abort `postcondition` thì chứng minh đó SAI.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_kernel::CertifiedProver;
use gt_mir::MirOutput;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::{Checks, analyze_program, analyze_program_with};
use gt_oblig::prover::ZoneProver;
use std::fmt::Write;

/// Đúng bộ chứng minh của `gritc` (`pipeline::kernel_prover`): zone tìm, kernel quyết định.
fn prover() -> CertifiedProver<ZoneProver> {
    let mut p = CertifiedProver::new(ZoneProver::new(24));
    p.require_kernel = true;
    p
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
    fn pick<'a>(&mut self, xs: &[&'a str]) -> &'a str {
        xs[self.below(xs.len() as u64) as usize]
    }
}

/// `set`: giá trị chỉ lấy từ `a`, `b`, `1`, `2` (kể cả qua `x`) ⇒ viết được `⊲` dạng "bằng một trong các giá trị"
fn value(r: &mut Rng, set: bool) -> String {
    if set {
        return r.pick(&["a", "b", "x", "a", "b", "1u32"]).into();
    }
    match r.below(8) {
        0 | 1 => "a".into(),
        2 | 3 => "b".into(),
        4 | 5 => "x".into(),
        6 => format!("{}u32", r.below(5)),
        _ => format!("{} +% 1u32", r.pick(&["a", "x"])),
    }
}

fn cond(r: &mut Rng) -> String {
    if r.below(5) == 0 {
        return "c".into();
    }
    let op = r.pick(&["<", "<=", ">", ">=", "==", "!="]);
    format!(
        "{} {op} {}",
        r.pick(&["a", "b", "x"]),
        r.pick(&["a", "b", "x", "2u32"])
    )
}

fn stmts(r: &mut Rng, set: bool, depth: u32, id: &mut u32, out: &mut String) {
    for _ in 0..r.below(3) {
        let s = match r.below(if depth < 2 { 7 } else { 4 }) {
            0 | 1 => format!("x ← {};", value(r, set)),
            2 => format!("⎇ {} {{ ⏎ {}; }}", cond(r), value(r, set)),
            3 => {
                *id += 1;
                format!("t{id} ≔ {}; ⎇ t{id} < b {{ x ← t{id}; }}", value(r, set))
            }
            4 | 5 => {
                let (mut t, mut e) = (String::new(), String::new());
                stmts(r, set, depth + 1, id, &mut t);
                stmts(r, set, depth + 1, id, &mut e);
                format!("⎇ {} {{ {t} }} ⇝ {{ {e} }}", cond(r))
            }
            _ => {
                *id += 1;
                let i = *id;
                let mut t = String::new();
                stmts(r, set, depth + 1, id, &mut t);
                format!("⟳ i{i} in 0..2 {{ {t} }}")
            }
        };
        out.push_str(&s);
        out.push(' ');
    }
}

fn tail(r: &mut Rng, set: bool, depth: u32) -> String {
    if depth < 2 && r.below(3) > 0 {
        let c = cond(r);
        return format!(
            "⎇ {c} {{ {} }} ⇝ {{ {} }}",
            tail(r, set, depth + 1),
            tail(r, set, depth + 1)
        );
    }
    value(r, set)
}

fn post(r: &mut Rng, depth: u32) -> String {
    if depth < 2 && r.below(3) > 0 {
        let op = r.pick(&["∧", "∨", "∨"]);
        return format!("({} {op} {})", post(r, depth + 1), post(r, depth + 1));
    }
    let op = r.pick(&["<=", ">=", "==", "==", "<", ">"]);
    format!("result {op} {}", r.pick(&["a", "b", "a", "b", "3u32"]))
}

/// "bằng một trong các giá trị", đôi khi thiếu một giá trị (khi đó thường là SAI), đôi khi kèm một cận
fn one_of(r: &mut Rng) -> String {
    // tối đa 3 vế: từ 4 vế `∨` trở lên M7 không chứng minh được (thân hợp đồng hợp trạng thái giữa chừng)
    let mut vs = vec!["a", "b", "1u32"];
    if r.below(3) == 0 {
        vs.remove(r.below(vs.len() as u64) as usize);
    }
    let any = vs
        .iter()
        .map(|v| format!("result == {v}"))
        .collect::<Vec<_>>()
        .join(" ∨ ");
    match r.below(4) {
        0 => format!("(({any}) ∧ result <= {})", r.pick(&["a", "b", "4u32"])),
        _ => format!("({any})"),
    }
}

#[test]
fn proved_postconditions_never_fail_in_the_interpreter() {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let n: u64 = std::env::var("GT_POST_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1500);
    let (mut proved, mut kept, mut false_at_run) = (0u64, 0u64, 0u64);
    for case in 0..n {
        let set = r.below(2) == 0;
        let mut body = String::new();
        stmts(&mut r, set, 0, &mut 0, &mut body);
        let mut posts = String::new();
        for _ in 0..1 + u64::from(r.below(3) == 0) {
            let p = if set { one_of(&mut r) } else { post(&mut r, 0) };
            let _ = write!(posts, "⊲ {p} ");
        }
        let src = format!(
            "ƒ run(a: u32, b: u32, c: bool) → u32 ! ∅ {posts}{{ μx ≔ {}; {body}{} }}\n",
            r.pick(&["a", "b", "1u32"]),
            tail(&mut r, set, 0),
        );
        let (t, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "ca {case}: M5 {:?}\n{src}",
            common::mir_codes(&m)
        );
        // `Checks::All`: giữ cả kiểm tra của hậu điều kiện ĐÃ chứng minh, không thì chứng minh sai không bao giờ lộ ra
        let o = analyze_program_with(&t, &m, &mut prover(), Checks::All);
        let codes: Vec<&str> = o
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        // hậu điều kiện luôn sai (E0901): chương trình bị bác, không chạy
        if codes.iter().any(|c| c.starts_with('E')) {
            continue;
        }
        let claimed = !codes.contains(&"N0902");
        if claimed {
            proved += 1;
        } else {
            kept += 1;
        }
        let after = MirOutput {
            report: gt_diag::Diagnostics::new(1).finish(),
            bodies: o.bodies.clone(),
            keys: m.keys.clone(),
        };
        for a in 0..5i128 {
            for b in 0..5i128 {
                for c in [false, true] {
                    let int = |x| V::Int(x, gt_types::IntTy::U32);
                    match Interp::new(&after, 1_000_000)
                        .call_key("main::run", vec![int(a), int(b), V::Bool(c)])
                    {
                        Outcome::Value(_) => {}
                        Outcome::Abort(k) if k == "postcondition" => {
                            assert!(
                                !claimed,
                                "ÂM TÍNH GIẢ ca {case} (a={a}, b={b}, c={c})\n{src}"
                            );
                            false_at_run += 1;
                        }
                        other => panic!("ca {case} (a={a}, b={b}, c={c}): {other:?}\n{src}"),
                    }
                }
            }
        }
    }
    eprintln!("post_paths: {n} ct — chứng minh {proved}, giữ kiểm {kept}, abort {false_at_run}");
    // không tách đường (ADR-M8-13) chỉ được khoảng 26%, `_0` ngoài zone khoảng 30%
    assert!(proved * 3 >= n, "quá ít ca chứng minh: {proved}/{n}");
    assert!(
        false_at_run > n,
        "quá ít lần hậu điều kiện sai lúc chạy: {false_at_run}"
    );
}

fn unproven(src: &str) -> bool {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let o = analyze_program(&t, &m, &mut prover());
    o.report
        .diagnostics
        .iter()
        .any(|d| ["N0902", "E0901", "E0902"].contains(&d.code.as_str()))
}

#[test]
fn the_usual_branching_postconditions_are_proved() {
    for src in [
        "ƒ f(c: bool, a: u32, b: u32) → u32 ! ∅ ⊲ result == a ∨ result == b { ⎇ c { a } ⇝ { b } }",
        "ƒ f(c: bool, a: u32, b: u32) → u32 ! ∅ ⊲ result == a ∨ result == b { r ≔ ⎇ c { a } ⇝ { b }; r }",
        "ƒ f(c: bool, a: u32, b: u32) → u32 ! ∅ ⊲ result == a ∨ result == b { ⎇ c { ⏎ a; } b }",
        "ƒ f(x: u32, lo: u32, hi: u32) → u32 ! ∅ ⊳ lo <= hi ⊲ result >= lo ∧ result <= hi { ⎇ x < lo { lo } ⇝ ⎇ x > hi { hi } ⇝ { x } }",
        // chỉ số trả về giữa vòng lặp, `s.len()` trả về cuối
        "ƒ f(s: &[u8], b: u8) → usize ! ∅ ⊲ result <= s.len() { μi ≔ 0usize; ⟳ i < s.len() ↓ s.len() - i { ⎇ s[i] == b { ⏎ i; } i ← i + 1; } i }",
        "ƒ f(s: &[u8], b: u8) → usize ! ∅ ⊲ result < s.len() ∨ result == s.len() { μi ≔ 0usize; ⟳ i < s.len() ↓ s.len() - i { ⎇ s[i] == b { ⏎ i; } i ← i + 1; } i }",
    ] {
        assert!(!unproven(src), "phải chứng minh được:\n{src}");
    }
}

#[test]
fn a_postcondition_false_on_one_path_is_not_proved() {
    for src in [
        "ƒ f(c: bool, a: u32, b: u32) → u32 ! ∅ ⊲ result == a ∨ result == 1u32 { ⎇ c { a } ⇝ { b } }",
        "ƒ f(c: bool, a: u32, b: u32) → u32 ! ∅ ⊲ result == a ∨ result == b { ⎇ c { ⏎ 1u32; } b }",
        "ƒ f(x: u32, lo: u32, hi: u32) → u32 ! ∅ ⊲ result >= lo ∧ result <= hi { ⎇ x < lo { lo } ⇝ ⎇ x > hi { hi } ⇝ { x } }",
        "ƒ f(s: &[u8], b: u8) → usize ! ∅ ⊲ result < s.len() { μi ≔ 0usize; ⟳ i < s.len() ↓ s.len() - i { ⎇ s[i] == b { ⏎ i; } i ← i + 1; } i }",
    ] {
        assert!(unproven(src), "KHÔNG được chứng minh:\n{src}");
    }
}
