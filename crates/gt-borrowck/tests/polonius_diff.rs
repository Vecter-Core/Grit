//! R2 (NGHIÊN CỨU): thử VI SAI giữa NLL (borrowck hiện tại) và khoản vay sống theo vị trí kiểu Polonius (`check_program_polonius`).
//!
//! Tính chất phải giữ: (1) Polonius KHÔNG BAO GIỜ báo lỗi khoản vay ở nơi NLL chấp nhận (cùng ràng buộc, chỉ chính xác hơn);
//! (2) mọi chương trình Polonius chấp nhận mà NLL từ chối phải sạch trên oracle động (nếu không: Polonius sai ⇒ lỗ hổng).
//! Chạy: `cargo test -p gt-borrowck --features research-polonius --test polonius_diff -- --nocapture`.
#![cfg(feature = "research-polonius")]
mod common;
mod support;
use common::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::oracle::{Oracle, Outcome, V};
use support::progen::{self, Gen};

const FUEL: u64 = 300_000;

fn codes(r: &gt_diag::Report) -> Vec<String> {
    let mut v: Vec<String> = r
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// (mã NLL, mã Polonius) hoặc `None` nếu M4/M5 báo lỗi.
fn both(src: &str) -> Option<(Vec<String>, Vec<String>, gt_mir::MirOutput)> {
    let t = one(src);
    if !t.report.diagnostics.is_empty() {
        return None;
    }
    let mut m = gt_mir::lower_program(&t);
    if !m.report.diagnostics.is_empty() {
        return None;
    }
    let _ = gt_dataflow::elaborate_program(&t, &mut m);
    let a = codes(&gt_borrowck::check_program(&t, &m));
    let b = codes(&gt_borrowck::check_program_polonius(&t, &m));
    Some((a, b, m))
}

/// Polonius ⊆ NLL theo tập mã (khác biệt chỉ được theo hướng Polonius báo ÍT hơn).
fn subset(p: &[String], n: &[String]) -> bool {
    p.iter().all(|c| n.contains(c))
}

#[test]
fn problem_case_3_is_rejected_by_nll_and_accepted_by_polonius() {
    let src = "ƒ get<'a>(m: &!'a [i32], c: bool) → &!'a i32 ! ∅ {\n  r ≔ &!m[0];\n  ⎇ c { ⏎ r; };\n  &!m[1]\n}\n";
    let (n, p, _) = both(src).expect("M4/M5 sạch");
    eprintln!("NLL {n:?} | Polonius {p:?}");
    assert!(!n.is_empty(), "NLL phải từ chối problem case #3");
    assert!(
        p.is_empty(),
        "Polonius phải chấp nhận problem case #3: {p:?}"
    );
}

#[test]
fn polonius_still_rejects_a_real_conflict_across_the_branch() {
    let src = "ƒ get<'a>(m: &!'a [i32], c: bool) → &!'a i32 ! ∅ {\n  r ≔ &!m[0];\n  ⎇ c { ⏎ r; };\n  q ≔ &!m[1];\n  *r ← 1;\n  q\n}\n";
    let (n, p, _) = both(src).expect("M4/M5 sạch");
    eprintln!("NLL {n:?} | Polonius {p:?}");
    assert!(
        p.contains(&"E0402".to_string()),
        "Polonius phải báo E0402: {p:?}"
    );
}

fn files(kind: &str) -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests")
        .join(kind);
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("thư mục corpus")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "gt"))
        .collect();
    v.sort();
    v
}

#[test]
fn corpus_polonius_never_adds_errors_and_keeps_every_bad_sample() {
    let (mut same, mut fewer, mut skipped) = (0usize, Vec::new(), 0usize);
    let mut more = Vec::new();
    // Mẫu `fail` phải giữ đúng mã lỗi mong đợi (đột biến `nouniv`/`noevery` từng lọt vì thiếu kiểm này).
    let mut lost = Vec::new();
    for kind in ["fail", "pass"] {
        for f in files(kind) {
            let name = f.file_stem().expect("tên").to_string_lossy().to_string();
            let src = std::fs::read_to_string(&f)
                .expect("đọc")
                .replace("\r\n", "\n");
            let Some((n, p, _)) = both(&src) else {
                skipped += 1;
                continue;
            };
            let want = src
                .lines()
                .next()
                .and_then(|l| l.strip_prefix("// expect: fail "))
                .map(|c| c.trim().to_string());
            if kind == "fail"
                && let Some(c) = want
                && n.contains(&c)
                && !p.contains(&c)
            {
                lost.push(format!(
                    "{kind}/{name}: mong đợi {c}, NLL {n:?} → Polonius {p:?}"
                ));
            }
            if n == p {
                same += 1;
            } else if subset(&p, &n) {
                fewer.push(format!("{kind}/{name}: NLL {n:?} → Polonius {p:?}"));
            } else {
                more.push(format!("{kind}/{name}: NLL {n:?} → Polonius {p:?}"));
            }
        }
    }
    eprintln!(
        "corpus: giống {same}, Polonius ít lỗi hơn {}, nhiều hơn {}, bỏ qua (M4/M5) {skipped}",
        fewer.len(),
        more.len()
    );
    for x in &fewer {
        eprintln!("  ÍT HƠN {x}");
    }
    assert!(
        more.is_empty(),
        "Polonius báo THÊM lỗi:\n{}",
        more.join("\n")
    );
    assert!(
        lost.is_empty(),
        "Polonius mất mã lỗi mong đợi của mẫu fail:\n{}",
        lost.join("\n")
    );
}

fn programs() -> u64 {
    std::env::var("GT_POLO_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2000)
}

#[test]
fn random_programs_polonius_is_more_precise_and_still_sound() {
    let sets: Vec<Vec<V>> = (0..8u8)
        .map(|m| (0..3).map(|i| V::Bool((m >> i) & 1 == 1)).collect())
        .collect();
    let (mut total, mut same, mut skipped) = (0usize, 0usize, 0usize);
    let mut more = Vec::new();
    let mut gained_clean = 0usize;
    let mut gained_viol = Vec::new();
    let mut gained_bug = 0usize;
    let mut gain_by: BTreeMap<String, usize> = BTreeMap::new();
    let mut nll_rej_clean = 0usize;
    for seed in 1..=programs() {
        let prog = Gen::new(seed).program();
        let src = prog.source();
        let Some((n, p, m)) = both(&src) else {
            skipped += 1;
            continue;
        };
        total += 1;
        let mut viol = None;
        let mut bug = false;
        for a in &sets {
            let mut o = Oracle::new(&m, FUEL);
            match o.call_key("main::entry", a.clone()) {
                Outcome::Violation(v) => {
                    viol.get_or_insert(v.kind);
                }
                Outcome::Bug(_) => bug = true,
                _ => {}
            }
        }
        if !n.is_empty() && viol.is_none() && !bug {
            nll_rej_clean += 1;
        }
        if n == p {
            same += 1;
            continue;
        }
        if !subset(&p, &n) {
            more.push(format!("#{seed}: NLL {n:?} → Polonius {p:?}\n{src}"));
            continue;
        }
        if p.is_empty() {
            *gain_by.entry(n.join(",")).or_default() += 1;
            if bug {
                gained_bug += 1;
            } else if let Some(k) = viol {
                gained_viol.push(format!(
                    "#{seed} ({k:?}): Polonius CHẤP NHẬN, NLL {n:?}, oracle thấy vi phạm\n{}",
                    src.replace(progen::PRELUDE, "")
                ));
            } else {
                gained_clean += 1;
            }
        }
    }
    eprintln!(
        "== {} chương trình; dựng được {total}, bỏ {skipped}",
        programs()
    );
    eprintln!("giống hệt: {same}; NLL từ chối mà oracle sạch: {nll_rej_clean}");
    eprintln!(
        "Polonius chấp nhận thêm: sạch {gained_clean}, VI PHẠM {}, oracle Bug {gained_bug}; theo mã NLL: {gain_by:?}",
        gained_viol.len()
    );
    eprintln!("Polonius báo THÊM lỗi: {}", more.len());
    for x in gained_viol.iter().take(5) {
        eprintln!("{x}");
    }
    for x in more.iter().take(5) {
        eprintln!("{x}");
    }
    assert!(more.is_empty(), "Polonius báo THÊM lỗi ({} ca)", more.len());
    assert!(
        gained_viol.is_empty(),
        "Polonius chấp nhận chương trình vi phạm ({} ca)",
        gained_viol.len()
    );
}

// ===================================================================== bộ sinh nhắm vào chỗ Polonius ≠ NLL

/// Hàm phụ `h<'a>(m: &!'a W, c, d) → &!'a i32` với trả tham chiếu CÓ ĐIỀU KIỆN (nhánh, vòng lặp), mượn lại `*m`, ghi qua `m`,
/// gán lại biến tham chiếu; `entry` gọi `h` rồi dùng kết quả. Thứ tự ngẫu nhiên ⇒ nhiều chương trình vi phạm (cố ý).
fn polgen(seed: u64) -> String {
    let mut r = progen::Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut vars: Vec<(String, bool)> = Vec::new(); // (tên, &!)
    let mut out = String::new();
    let places = ["m.n", "m.b.v"];
    let n = 3 + r.below(5);
    fn stmt(
        r: &mut progen::Rng,
        vars: &mut Vec<(String, bool)>,
        top: bool,
        depth: usize,
        places: &[&str],
    ) -> String {
        let cond = ["c", "d"][r.below(2) as usize];
        match r.below(if depth > 1 { 6 } else { 8 }) {
            0 if top && r.chance(30) => {
                // ghi qua `&!&i32`: khoản vay mới chảy vào region của `q` qua tham chiếu bất biến (cần luật subset qua cạnh)
                let name = format!("r{}", vars.len());
                let (a, b) = (*r.pick(places), *r.pick(places));
                vars.push((name.clone(), false));
                format!("μ{name} ≔ &{a}; p{name} ≔ &!{name}; *p{name} ← &{b};")
            }
            0 if top => {
                let name = format!("r{}", vars.len());
                let uniq = r.chance(75);
                let pl = *r.pick(places);
                vars.push((name.clone(), uniq));
                format!("μ{name} ≔ &{}{pl};", if uniq { "!" } else { "" })
            }
            1 | 2 => {
                let us: Vec<String> = vars.iter().filter(|v| v.1).map(|v| v.0.clone()).collect();
                if us.is_empty() {
                    "m.n ← m.n +% 1;".to_string()
                } else {
                    let v = r.pick(&us).clone();
                    format!("⎇ {cond} {{ ⏎ {v}; }};")
                }
            }
            3 if !vars.is_empty() => {
                let i = r.below(vars.len() as u64) as usize;
                let (v, u) = vars[i].clone();
                if u && r.chance(50) {
                    format!("*{v} ← 7;")
                } else {
                    format!("use_i(*{v});")
                }
            }
            4 => format!("{} ← {} +% 1;", r.pick(places), r.pick(places)),
            5 if !vars.is_empty() => {
                let i = r.below(vars.len() as u64) as usize;
                let (v, u) = vars[i].clone();
                format!("{v} ← &{}{};", if u { "!" } else { "" }, r.pick(places))
            }
            6 => {
                let k = 1 + r.below(2);
                let body: Vec<String> = (0..k)
                    .map(|_| stmt(r, vars, false, depth + 1, places))
                    .collect();
                format!("⎇ {cond} {{ {} }};", body.join(" "))
            }
            7 => {
                let k = 1 + r.below(3);
                let body: Vec<String> = (0..k)
                    .map(|_| stmt(r, vars, false, depth + 1, places))
                    .collect();
                format!("⟳ j{depth} in 0..2 {{ {} }}", body.join(" "))
            }
            _ => "use_i(m.n);".to_string(),
        }
    }
    for _ in 0..n {
        out.push_str("  ");
        out.push_str(&stmt(&mut r, &mut vars, true, 0, &places));
        out.push('\n');
    }
    let tail = if r.chance(50) { "&!m.n" } else { "&!m.b.v" };
    let after = match r.below(4) {
        0 => "use_i(w.n); *x ← 5;",
        1 => "*x ← 5; use_i(w.n);",
        2 => "use_i(*x); w.b.v ← 1;",
        _ => "*x ← 5;",
    };
    format!(
        "{}ƒ h<'a>(m: &!'a W, c: bool, d: bool) → &!'a i32 ! ∅ {{\n{out}  {tail}\n}}\nƒ entry(c: bool, d: bool, e: bool) → i32 ! {{mem}} {{\n  μw ≔ mkw();\n  x ≔ h(&!w, c, d);\n  {after}\n  0\n}}\n",
        progen::PRELUDE
    )
}

#[test]
fn targeted_programs_polonius_differs_and_stays_sound() {
    let sets: Vec<Vec<V>> = (0..8u8)
        .map(|m| (0..3).map(|i| V::Bool((m >> i) & 1 == 1)).collect())
        .collect();
    let (mut total, mut skipped, mut same) = (0usize, 0usize, 0usize);
    let (mut gained_clean, mut gained_bug) = (0usize, 0usize);
    let mut gained_viol = Vec::new();
    let mut more = Vec::new();
    let mut fewer_partial = 0usize;
    let mut acc_viol_both = Vec::new();
    let mut first_skip = None;
    let mut any_viol = 0usize;
    for seed in 1..=programs() {
        let src = polgen(seed);
        let Some((n, p, m)) = both(&src) else {
            skipped += 1;
            first_skip.get_or_insert(src.replace(progen::PRELUDE, ""));
            continue;
        };
        total += 1;
        let mut viol = None;
        let mut bug = false;
        for a in &sets {
            let mut o = Oracle::new(&m, FUEL);
            match o.call_key("main::entry", a.clone()) {
                Outcome::Violation(v) => {
                    viol.get_or_insert(v.kind);
                }
                Outcome::Bug(_) => bug = true,
                _ => {}
            }
        }
        if viol.is_some() {
            any_viol += 1;
        }
        if n.is_empty() && viol.is_some() {
            acc_viol_both.push(format!("#{seed}\n{}", src.replace(progen::PRELUDE, "")));
        }
        if n == p {
            same += 1;
            continue;
        }
        if !subset(&p, &n) {
            more.push(format!(
                "#{seed}: NLL {n:?} → Polonius {p:?}\n{}",
                src.replace(progen::PRELUDE, "")
            ));
            continue;
        }
        if !p.is_empty() {
            fewer_partial += 1;
            continue;
        }
        if bug {
            gained_bug += 1;
        } else if let Some(k) = viol {
            gained_viol.push(format!(
                "#{seed} ({k:?}): Polonius CHẤP NHẬN, NLL {n:?}, oracle thấy vi phạm\n{}",
                src.replace(progen::PRELUDE, "")
            ));
        } else {
            gained_clean += 1;
        }
    }
    eprintln!(
        "== nhắm mục tiêu: {} chương trình; dựng được {total}, bỏ {skipped}",
        programs()
    );
    if let Some(s) = &first_skip {
        eprintln!("ví dụ bị bỏ:\n{s}");
    }
    eprintln!(
        "oracle thấy vi phạm ở {any_viol} chương trình; giống hệt {same}; Polonius bớt một phần mã {fewer_partial}"
    );
    eprintln!(
        "Polonius chấp nhận thêm: sạch {gained_clean}, VI PHẠM {}, oracle Bug {gained_bug}",
        gained_viol.len()
    );
    eprintln!(
        "Polonius báo THÊM lỗi: {}; NLL chấp nhận mà oracle vi phạm: {}",
        more.len(),
        acc_viol_both.len()
    );
    for x in gained_viol
        .iter()
        .chain(more.iter())
        .chain(acc_viol_both.iter())
        .take(6)
    {
        eprintln!("{x}");
    }
    assert!(more.is_empty() && gained_viol.is_empty() && acc_viol_both.is_empty());
}

/// Dạng "ghi tham chiếu cục bộ ra tham số" mà cả hai bộ sinh không tạo ra; kiểm thử đột biến cho thấy chỉ một mẫu corpus canh
/// luật region phổ quát (`nouniv`) và ràng buộc không vị trí (`noevery`). Ba biến thể: thẳng, trong nhánh, trong vòng lặp.
#[test]
fn polonius_rejects_local_escaping_through_param() {
    for src in [
        "ƒ f(out: &!&i32) ! ∅ { x ≔ 1; *out ← &x; }\n",
        "ƒ f(out: &!&i32, c: bool) ! ∅ { x ≔ 1; ⎇ c { *out ← &x; }; }\n",
        "ƒ f(out: &!&i32) ! ∅ { x ≔ 1; ⟳ j in 0..2 { *out ← &x; } }\n",
    ] {
        let (n, p, _) = both(src).expect("M4/M5 sạch");
        eprintln!("NLL {n:?} | Polonius {p:?}");
        assert!(
            n.contains(&"E0404".to_string()),
            "NLL phải báo E0404: {n:?}\n{src}"
        );
        assert!(
            p.contains(&"E0404".to_string()),
            "Polonius phải báo E0404: {p:?}\n{src}"
        );
    }
}

/// Luật "subset đi qua cạnh CFG" phải chạy tới điểm cố định qua CẠNH LÙI: ràng buộc `pr ← &!r` sinh ở cuối thân vòng, phép ghi
/// `*pr ← &m.b.v` ở vòng sau cần nó để khoản vay chảy vào `r`. Đột biến `subset_once` (không quay lại) từng lọt qua 40 000 chương
/// trình `polgen`; ca dựng tay này bắt được nó. Oracle động xác nhận chương trình thật sự vi phạm khi vòng chạy hai lần.
#[test]
fn polonius_subset_must_flow_around_back_edge() {
    let sets: Vec<Vec<V>> = (0..8u8)
        .map(|m| (0..3).map(|i| V::Bool((m >> i) & 1 == 1)).collect())
        .collect();
    for body in [
        "  μs ≔ &m.n;\n  μr ≔ &m.n;\n  μpr ≔ &!s;\n  ⟳ j in 0..2 { *pr ← &m.b.v; pr ← &!r; }\n  m.b.v ← 1;\n  use_i(*r);\n  &!m.n\n",
        "  μs ≔ &m.n;\n  μr ≔ &m.n;\n  μpr ≔ &!s;\n  ⟳ j in 0..2 { ⎇ c { *pr ← &m.b.v; }; pr ← &!r; }\n  m.b.v ← 1;\n  use_i(*r);\n  &!m.n\n",
    ] {
        let src = format!(
            "{}ƒ h<'a>(m: &!'a W, c: bool, d: bool) → &!'a i32 ! ∅ {{\n{body}}}\nƒ entry(c: bool, d: bool, e: bool) → i32 ! {{mem}} {{\n  μw ≔ mkw();\n  x ≔ h(&!w, c, d);\n  *x ← 5;\n  0\n}}\n",
            progen::PRELUDE
        );
        let (n, p, m) = both(&src).expect("M4/M5 sạch");
        eprintln!("NLL {n:?} | Polonius {p:?}");
        let viol = sets.iter().any(|a| {
            matches!(
                Oracle::new(&m, FUEL).call_key("main::entry", a.clone()),
                Outcome::Violation(_)
            )
        });
        assert!(
            viol,
            "oracle phải thấy vi phạm (ca kiểm mất sức tấn công)\n{body}"
        );
        assert!(!n.is_empty(), "NLL phải từ chối: {n:?}");
        assert!(
            !p.is_empty(),
            "Polonius phải từ chối (subset qua cạnh lùi): {p:?}\n{body}"
        );
    }
}

#[test]
fn static_regressions_both_solvers() {
    let mut count = 0;
    for path in files("fail") {
        let name = path.file_name().unwrap().to_str().unwrap();
        if name.contains("_bckstatic_") {
            let src = std::fs::read_to_string(&path).unwrap();
            let (n, p, _) = both(&src).expect("M4/M5 sạch");
            for codes in [n, p] {
                assert!(
                    codes.iter().any(|c| name.starts_with(c)),
                    "{name} {codes:?}"
                );
            }
            count += 1;
        }
    }
    assert!(count >= 15);
    // Bản gốc p1b có cả xung đột mượn và hai khoản vay vượt phạm vi.
    let (n, p, _) = both(
        "▢ Sm { r: &!'static i32 }
ƒ two(a: &!i32, b: &!i32) ! ∅ { *a ← 1; *b ← 2; }
ƒ main() → i32 ! ∅ { μx: i32 ≔ 0; s1 ≔ Sm { r: &!x }; s2 ≔ Sm { r: &!x }; two(s1.r, s2.r); 0 }
",
    )
    .expect("M4/M5 sạch");
    for got in [n, p] {
        assert_eq!(got, ["E0402", "E0404"]);
    }
}
