//! Kiểm kê GĐ1 (2026-12-01): oracle độ ĐÚNG cho biến TRƯỜNG của M7 (`⊳ v.n > K` chứng minh từ sự kiện về trường của đối số), chạy NHANH ở
//! mức thư viện (M5 → M7 → thông dịch MIR sau M7; không qua gritc) để làm bộ test của `tools/mut.py` trên mã biến trường. Cùng tiêu chí
//! với `crates/gt-driver/tests/field_facts_oracle.rs`: M7 không báo E0901/E0902 ⇒ chạy `run(a, b)` với nhiều đầu vào: hoặc abort
//! `precondition` (kiểm lúc chạy còn giữ), hoặc giá trị < 1000 (dấu 1000 = `need` nhận `v.n ≤ K` mà không bị chặn = M7 chứng minh SAI).
//! Thêm: tham số tham chiếu `needr(&w)` (`(*v).n`, ánh xạ qua tạm `&w`), tuple dựng tại chỗ, đối chứng có chương trình được chứng minh.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_mir::MirOutput;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::driver::analyze_program;
use gt_oblig::prover::ZoneProver;
use std::fmt::Write as _;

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
    fn c(&mut self) -> i64 {
        self.below(9) as i64 - 1
    }
}

fn stmts(r: &mut Rng, depth: u32, id: &mut u32, out: &mut String) {
    for _ in 0..1 + r.below(3) {
        let c = r.c();
        let s = match r.below(if depth < 2 { 14 } else { 11 }) {
            0 => format!("w.n ← {c}i32;"),
            1 => format!("w.m ← {c}i32;"),
            2 => "w.n ← w.m;".to_string(),
            3 => "w.m ← w.n;".to_string(),
            4 => format!("w.n ← w.n - {}i32;", r.below(3)),
            5 => format!("w ← Bx {{ n: {c}i32, m: w.n }};"),
            6 => "set(&!w);".to_string(),
            7 => format!("w.n ← a + {}i32;", r.below(3)),
            8 => {
                *id += 1;
                format!("q{id} ≔ &!w; q{id}.n ← q{id}.m;")
            }
            9 => format!("⎇ w.n <= {c}i32 {{ ⏎ 0i32; }}"),
            10 => format!("w.n ← zero() + {c}i32;"),
            11 | 12 => {
                let (mut t, mut e) = (String::new(), String::new());
                stmts(r, depth + 1, id, &mut t);
                stmts(r, depth + 1, id, &mut e);
                let f = if r.below(2) == 0 { "n" } else { "m" };
                format!("⎇ w.{f} > {c}i32 {{ {t} }} ⇝ {{ {e} }}")
            }
            _ => {
                let mut t = String::new();
                *id += 1;
                let i = *id;
                stmts(r, depth + 1, id, &mut t);
                format!("⟳ i{i} in 0..2 {{ {t} }}")
            }
        };
        out.push_str(&s);
        out.push(' ');
    }
}

/// ADR-M8-12: như `stmts`, cho ĐỘ DÀI của lát trong trường (`w.d.len()`).
fn len_stmts(r: &mut Rng, depth: u32, id: &mut u32, out: &mut String) {
    for _ in 0..1 + r.below(3) {
        let c = r.below(6);
        let s = match r.below(if depth < 2 { 23 } else { 20 }) {
            0 => "w.d ← s;".to_string(),
            1 => "w.e ← s;".to_string(),
            2 => "w.d ← w.e;".to_string(),
            3 => "w.e ← w.d;".to_string(),
            4 => "w.d ← &w.d[1..];".to_string(),
            5 => format!("w.d ← &w.d[..{}];", r.below(4)),
            6 => format!("w ← Ln {{ d: w.e, e: w.d, b: [0u8; 3], i: {c}usize }};"),
            7 => "set(&!w, s);".to_string(),
            8 => {
                *id += 1;
                format!("q{id} ≔ &!w.d; *q{id} ← s;")
            }
            9 => format!("⎇ w.d.len() <= {c}usize {{ ⏎ 0i32; }}"),
            10 => "w.d ← same(w.e);".to_string(),
            11 => {
                *id += 1;
                format!("t{id} ≔ w.d; w.d ← s; w.e ← &t{id}[..];")
            }
            12 => {
                *id += 1;
                format!("n{id} ≔ w.d.len(); w.d ← w.e; ⎇ n{id} <= {c}usize {{ ⏎ 0i32; }}")
            }
            13 => ["w.i ← w.d.len();", "w.i ← w.i / 2;", "w.i ← w.e.len() / 2;"]
                [r.below(3) as usize]
                .to_string(),
            14 => {
                *id += 1;
                format!("q{id} ≔ &!w; q{id}.d ← q{id}.e;")
            }
            15 => {
                format!("w.i ← (⎇ s.len() > {c}usize {{ w.d }} ⇝ {{ w.e }}).len();")
            }
            16 => "w.i ← ({ w.d ← w.e; w.d }).len();".to_string(),
            17 => {
                *id += 1;
                format!("w.i ← ({{ t{id} ≔ w.d; w.d ← s; t{id} }}).len() / 2;")
            }
            18 => "w.b[w.i % 3] ← 7u8;".to_string(),
            19 => format!("w.b[{}] ← 1u8; w.i ← w.b.len();", c % 3),
            20 | 21 => {
                let (mut t, mut e) = (String::new(), String::new());
                len_stmts(r, depth + 1, id, &mut t);
                len_stmts(r, depth + 1, id, &mut e);
                let f = ["w.d.len()", "w.e.len()", "w.i"][r.below(3) as usize];
                format!("⎇ {f} > {c}usize {{ {t} }} ⇝ {{ {e} }}")
            }
            _ => {
                let mut t = String::new();
                *id += 1;
                let i = *id;
                len_stmts(r, depth + 1, id, &mut t);
                format!("⟳ i{i} in 0..2 {{ {t} }}")
            }
        };
        out.push_str(&s);
        out.push(' ');
    }
}

fn len_program(r: &mut Rng) -> String {
    let k = r.below(4);
    let mut body = String::new();
    len_stmts(r, 0, &mut 0, &mut body);
    let call = ["needr(&w)", "need(w)", "needi(&w)"][r.below(3) as usize];
    let tail = if call == "needi(&w)" && r.below(4) > 0 {
        let c = r.below(4);
        format!("w.i ← {c}usize; ⎇ w.i < w.d.len() {{ {call} }} ⇝ {{ 0i32 }}")
    } else if r.below(2) == 0 {
        format!(
            "⎇ w.d.len() > {}usize {{ {call} }} ⇝ {{ 0i32 }}",
            (k + r.below(3)).saturating_sub(1)
        )
    } else {
        call.to_string()
    };
    let guard = format!("⎇ v.d.len() > {k}usize {{ 1i32 }} ⇝ {{ 1000i32 }}");
    format!(
        "▢ Ln<'a> {{ d: &'a [u8], e: &'a [u8], b: [u8; 3], i: usize }}\n\
         ƒ need(v: Ln) → i32 ! ∅ ⊳ v.d.len() > {k}usize {{ {guard} }}\n\
         ƒ needr(v: &Ln) → i32 ! ∅ ⊳ v.d.len() > {k}usize {{ {guard} }}\n\
         ƒ needi(v: &Ln) → i32 ! ∅ ⊳ v.i < v.d.len() {{ ⎇ v.i < v.d.len() {{ 1i32 }} ⇝ {{ 1000i32 }} }}\n\
         ƒ set<'a>(v: &!Ln<'a>, s: &'a [u8]) ! ∅ {{ v.d ← s; }}\n\
         ƒ same<'a>(s: &'a [u8]) → &'a [u8] ! ∅ {{ s }}\n\
         ƒ go<'a>(d: &'a [u8], s: &'a [u8]) → i32 ! ∅ {{ μw ≔ Ln {{ d: d, e: s, b: [0u8; 3], i: 0usize }}; {body}{tail} }}\n\
         ƒ run(a: usize, b: usize) → i32 ! ∅ {{ all ≔ [0u8; 9]; go(&all[..a], &all[..b]) }}\n"
    )
}

#[test]
fn proved_field_length_preconditions_never_fail_in_the_interpreter() {
    let mut r = Rng(0x1E46_7D11);
    let n: u64 = std::env::var("GT_FIELD_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(400);
    let (mut red, mut proved, mut ran) = (0u64, 0u64, 0u64);
    for case in 0..n {
        let src = len_program(&mut r);
        let (t, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "ca {case}: M5 {:?}\n{src}",
            common::mir_codes(&m)
        );
        let o = analyze_program(&t, &m, &mut ZoneProver::new(24));
        let codes: Vec<&str> = o
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        if codes.iter().any(|c| c.starts_with('E')) {
            red += 1;
            continue;
        }
        proved += u64::from(!codes.contains(&"N0901"));
        let after = MirOutput {
            report: gt_diag::Diagnostics::new(1).finish(),
            bodies: o.bodies.clone(),
            keys: m.keys.clone(),
        };
        for (a, b) in [(0i128, 0i128), (0, 5), (1, 9), (3, 3), (5, 1), (9, 0)] {
            let arg = |x| V::Int(x, gt_types::IntTy::Usize);
            let out = Interp::new(&after, 1_000_000).call_key("main::run", vec![arg(a), arg(b)]);
            match out {
                Outcome::Value(V::Int(v, _)) => {
                    ran += 1;
                    assert!(
                        v < 1000,
                        "ÂM TÍNH GIẢ ca {case} (a={a}, b={b}): M7 chứng minh `⊳` sai\n{src}"
                    );
                }
                Outcome::Abort(k) if k == "precondition" || k == "slice_range" => {}
                other => panic!("ca {case} (a={a}, b={b}): {other:?}\n{src}"),
            }
        }
    }
    eprintln!("field_len: {n} ct — đỏ {red}, chứng minh {proved}, lượt chạy hết {ran}");
    assert!(proved * 10 >= n, "quá ít ca chứng minh: {proved}/{n}");
    assert!(red * 10 >= n, "quá ít ca đỏ: {red}/{n}");
    assert!(ran >= n, "quá ít lượt chạy hết: {ran}");
}

fn program(r: &mut Rng, copy: bool) -> String {
    let k = r.below(5) as i64;
    let mut body = String::new();
    stmts(r, 0, &mut 0, &mut body);
    let call = match r.below(3) {
        0 => "needr(&w)".to_string(),
        1 => "needt((w, w.n))".to_string(),
        _ => "need(w)".to_string(),
    };
    let tail = if r.below(2) == 0 {
        format!(
            "⎇ w.n > {}i32 {{ {call} }} ⇝ {{ 0i32 }}",
            k + r.below(3) as i64 - 1
        )
    } else {
        call
    };
    let mut src = String::from("▢ Bx { n: i32, m: i32 }\n");
    if copy {
        src.push_str("⊐ Copy for Bx { }\n");
    }
    let _ = writeln!(
        src,
        "ƒ need(v: Bx) → i32 ! ∅ ⊳ v.n > {k}i32 {{ ⎇ v.n > {k}i32 {{ 1i32 }} ⇝ {{ 1000i32 }} }}"
    );
    let _ = writeln!(
        src,
        "ƒ needr(v: &Bx) → i32 ! ∅ ⊳ v.n > {k}i32 {{ ⎇ v.n > {k}i32 {{ 1i32 }} ⇝ {{ 1000i32 }} }}"
    );
    let _ = writeln!(
        src,
        "ƒ needt(t: (Bx, i32)) → i32 ! ∅ ⊳ t.1 > {k}i32 {{ ⎇ t.1 > {k}i32 {{ 1i32 }} ⇝ {{ 1000i32 }} }}"
    );
    src.push_str("ƒ set(v: &!Bx) ! ∅ { v.n ← 0i32; }\nƒ zero() → i32 ! ∅ { 0i32 }\n");
    let _ = writeln!(
        src,
        "ƒ run(a: i32, b: i32) → i32 ! ∅ {{ μw ≔ Bx {{ n: a, m: b }}; {body}{tail} }}"
    );
    src
}

#[test]
fn proved_field_preconditions_never_fail_in_the_interpreter() {
    let mut r = Rng(0x0F1E_1D5A);
    let n: u64 = std::env::var("GT_FIELD_PROGRAMS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(400);
    let (mut red, mut proved, mut aborts) = (0u64, 0u64, 0u64);
    for case in 0..n {
        let src = program(&mut r, case % 2 == 0);
        let (t, m) = common::mir(&src);
        assert!(
            m.report.diagnostics.is_empty(),
            "ca {case}: M5 {:?}\n{src}",
            common::mir_codes(&m)
        );
        let o = analyze_program(&t, &m, &mut ZoneProver::new(24));
        let codes: Vec<&str> = o
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        if codes.iter().any(|c| c.starts_with('E')) {
            assert!(
                codes
                    .iter()
                    .filter(|c| c.starts_with('E'))
                    .all(|c| *c == "E0901" || *c == "E0902"),
                "ca {case}: {codes:?}\n{src}"
            );
            red += 1;
            continue;
        }
        if !codes.contains(&"N0901") {
            proved += 1;
        }
        let after = MirOutput {
            report: gt_diag::Diagnostics::new(1).finish(),
            bodies: o.bodies.clone(),
            keys: m.keys.clone(),
        };
        for (a, b) in [
            (-2i128, 0i128),
            (0, 5),
            (3, 3),
            (4, -1),
            (5, 9),
            (8, 2),
            (12, 12),
        ] {
            let out = Interp::new(&after, 1_000_000).call_key(
                "main::run",
                vec![
                    V::Int(a, gt_types::IntTy::I32),
                    V::Int(b, gt_types::IntTy::I32),
                ],
            );
            match out {
                Outcome::Value(V::Int(v, _)) => assert!(
                    v < 1000,
                    "ÂM TÍNH GIẢ ca {case} (a={a}, b={b}): M7 chứng minh `⊳` sai\n{src}"
                ),
                Outcome::Abort(k) if k == "precondition" => aborts += 1,
                other => panic!("ca {case} (a={a}, b={b}): {other:?}\n{src}"),
            }
        }
    }
    eprintln!(
        "field_facts: {n} ct — đỏ {red}, chứng minh (không N0901) {proved}, abort precondition {aborts}"
    );
    assert!(proved * 10 >= n, "quá ít ca chứng minh: {proved}/{n}");
    assert!(red * 10 >= n, "quá ít ca đỏ: {red}/{n}");
    assert!(aborts > 0, "không có ca abort");
}

fn verdict(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "M5 {:?}\n{src}",
        common::mir_codes(&m)
    );
    let o = analyze_program(&t, &m, &mut ZoneProver::new(24));
    let mut v: Vec<String> = o
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E') || c == "N0901")
        .collect();
    v.sort();
    v
}

const BX: &str = "▢ Bx { n: i32, m: i32 }\nƒ need(v: Bx) → i32 ! ∅ ⊳ v.n > 3 { v.n }\n";

/// Từng đường cấp/ánh xạ biến trường phải CHỨNG MINH được ca đúng (không E0902, không N0901 — đối số không Copy hoặc ref đã chứng minh):
/// struct/tuple dựng tại chỗ, `⊳` của hàm gọi chuyền tiếp, tham số `&Bx` qua tạm `&w`, hợp đồng nhắc HAI trường.
#[test]
fn every_field_source_proves_its_precondition() {
    for (what, body) in [
        (
            "struct dựng tại chỗ",
            "ƒ f() → i32 ! ∅ { need(Bx { n: 5i32, m: 0i32 }) }",
        ),
        (
            "⊳ của hàm gọi",
            "ƒ f(w: Bx) → i32 ! ∅ ⊳ w.n > 3 { need(w) }",
        ),
        (
            "nhánh",
            "ƒ f(w: Bx) → i32 ! ∅ { ⎇ w.n > 5 { need(w) } ⇝ { 0i32 } }",
        ),
        (
            "tham số &Bx qua &w",
            "ƒ needr(v: &Bx) → i32 ! ∅ ⊳ v.n > 3 { v.n }\nƒ f(w: Bx) → i32 ! ∅ { ⎇ w.n > 5 { needr(&w) } ⇝ { 0i32 } }",
        ),
        (
            "tuple dựng tại chỗ",
            "ƒ needt(t: (Bx, i32)) → i32 ! ∅ ⊳ t.1 > 3 { t.1 }\nƒ f(w: Bx) → i32 ! ∅ { needt((w, 7i32)) }",
        ),
        (
            "hai trường",
            "ƒ need2(v: Bx) → i32 ! ∅ ⊳ v.n > 3 ∧ v.m > 3 { v.m }\nƒ f(w: Bx) → i32 ! ∅ { ⎇ w.n > 5 ∧ w.m > 4 { need2(w) } ⇝ { 0i32 } }",
        ),
    ] {
        let src = format!("{BX}{body}\n");
        assert_eq!(verdict(&src), Vec::<String>::new(), "{what}:\n{src}");
    }
}

/// Ca SAI phải giữ fail-closed: ghi trường bằng kết quả lời gọi, đối số là trường lồng (`o.inn`) khi chỉ biết trường KHÁC của `o`,
/// struct > 64 trường (chỉ số trường ngoài miền biến trường — không được đè lên biến trường của local kế tiếp).
#[test]
fn field_facts_never_leak_to_the_wrong_value() {
    let call_write = format!(
        "{BX}ƒ any(x: i32) → i32 ! ∅ {{ x }}\nƒ f(μw: Bx) → i32 ! ∅ {{ ⎇ w.n > 5 {{ w.n ← any(1i32); need(w) }} ⇝ {{ 0i32 }} }}\n"
    );
    assert_eq!(verdict(&call_write), vec!["E0902"], "{call_write}");
    let nested = format!(
        "{BX}▢ Out {{ a: i32, inn: Bx }}\nƒ f(o: Out) → i32 ! ∅ {{ ⎇ o.a > 5 {{ need(o.inn) }} ⇝ {{ 0i32 }} }}\n"
    );
    assert_eq!(verdict(&nested), vec!["E0902"], "{nested}");
    let fields: String = (0..130).map(|i| format!("f{i}: i32, ")).collect();
    let big = format!(
        "{BX}▢ Big {{ {fields}}}\nƒ f(a: Big, b: Bx) → i32 ! ∅ {{ ⎇ a.f128 > 5 ∧ a.f64 > 5 ∧ a.f65 > 5 {{ need(b) }} ⇝ {{ 0i32 }} }}\n"
    );
    assert_eq!(verdict(&big), vec!["E0902"], "struct 130 trường");
    // trường nguyên thứ 65 không được đặt kiểu cho biến độ dài của trường 0 (cùng số `0 + FIELD_LEN`)
    let ints: String = (1..=64).map(|i| format!("f{i}: u8, ")).collect();
    let init: String = (1..=64).map(|i| format!("f{i}: 0u8, ")).collect();
    let wide = format!(
        "▢ W<'a> {{ d: &'a [u8], {ints}}}\nƒ need(n: usize) → usize ! ∅ ⊳ n < 256 {{ n }}\nƒ f<'a>(v: W<'a>, d: &'a [u8]) → usize ! ∅ {{ μw ≔ v; n ≔ need(w.d.len()); w ← W {{ d: d, {init}}}; n +% (w.f1 as usize) }}\n"
    );
    assert_eq!(verdict(&wide), vec!["N0901"], "{wide}");
}
