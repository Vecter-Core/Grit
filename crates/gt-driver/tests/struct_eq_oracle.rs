//! Kiểm kê GĐ1 (2026-11-30): `==`/`≠` theo cấu trúc (tuple, `Option`, struct/enum có `⊐ Eq`) — M5 khai triển thành so lá + `Discriminant`.
//! Oracle: mô hình Rust ĐỘC LẬP (`#[derive(PartialEq)]`) ⇄ thông dịch MIR ⇄ exe LLVM (dev và release-o2), 40 chương trình sinh ngẫu nhiên
//! (hạt giống cố định), mỗi chương trình 16 cặp giá trị (nửa số cặp được làm GẦN bằng: chép rồi đổi một lá) qua `==` và `≠`.
#![cfg(feature = "llvm")]
use std::path::PathBuf;
use std::process::Command;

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
}

#[derive(Clone, PartialEq, Debug)]
struct P {
    x: u8,
    s: &'static str,
    o: Option<i16>,
}

#[derive(Clone, PartialEq, Debug)]
enum E {
    A,
    B(u8),
    C(P, bool),
    D(Option<u32>, (char, u8)),
}

const STRS: [&str; 4] = ["", "a", "hé", "ab"];
const CHARS: [char; 3] = ['a', 'é', 'z'];

fn gen_p(r: &mut Rng) -> P {
    P {
        x: r.below(3) as u8,
        s: STRS[r.below(4) as usize],
        o: match r.below(3) {
            0 => None,
            _ => Some(r.below(3) as i16 - 1),
        },
    }
}

fn gen_e(r: &mut Rng) -> E {
    match r.below(4) {
        0 => E::A,
        1 => E::B(r.below(3) as u8),
        2 => E::C(gen_p(r), r.below(2) == 0),
        _ => E::D(
            if r.below(2) == 0 {
                None
            } else {
                Some(r.below(3) as u32)
            },
            (CHARS[r.below(3) as usize], r.below(2) as u8),
        ),
    }
}

/// đổi đúng MỘT lá (có thể vô tình giữ nguyên giá trị — mô hình quyết định kết quả, không giả định "khác")
fn tweak(e: &E, r: &mut Rng) -> E {
    let mut e = e.clone();
    match &mut e {
        E::A => return E::B(0),
        E::B(x) => *x = (*x + 1) % 3,
        E::C(p, b) => match r.below(4) {
            0 => p.x = (p.x + 1) % 3,
            1 => p.s = STRS[r.below(4) as usize],
            2 => p.o = if p.o.is_some() { None } else { Some(0) },
            _ => *b = !*b,
        },
        E::D(o, (c, u)) => match r.below(3) {
            0 => *o = if o.is_some() { None } else { Some(1) },
            1 => *c = CHARS[r.below(3) as usize],
            _ => *u ^= 1,
        },
    }
    e
}

fn lit_p(p: &P) -> String {
    let o = match p.o {
        None => "none16()".to_string(),
        Some(v) => format!("Some({v}i16)"),
    };
    format!("P {{ x: {}u8, s: {:?}, o: {o} }}", p.x, p.s)
}

fn lit_e(e: &E) -> String {
    match e {
        E::A => "E::A".to_string(),
        E::B(x) => format!("E::B({x}u8)"),
        E::C(p, b) => format!("E::C({}, {b})", lit_p(p)),
        E::D(o, (c, u)) => {
            let o = match o {
                None => "none32()".to_string(),
                Some(v) => format!("Some({v}u32)"),
            };
            format!("E::D({o}, ('{c}', {u}u8))")
        }
    }
}

const HEADER: &str = "\
▢ P { x: u8, s: &'static str, o: Option<i16> }
⊐ Eq for P { }
⊔ E { A, B(u8), C(P, bool), D(Option<u32>, (char, u8)) }
⊐ Eq for E { }
ƒ none16() → Option<i16> ! ∅ { None }
ƒ none32() → Option<u32> ! ∅ { None }
";

fn run(src: &str, backend: &str, profile: &str, tag: &str) -> String {
    let d = std::env::temp_dir().join(format!("gt-seq-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let f: PathBuf = d.join("prog.gt");
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args([
            "run",
            "--json",
            &format!("--backend={backend}"),
            &format!("--profile={profile}"),
        ])
        .arg(&f)
        .output()
        .expect("chạy gritc");
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{backend}/{profile}: {text}\n{}\n{src}",
        String::from_utf8_lossy(&o.stderr)
    );
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
    let raw = v["run"]["value"].as_str().unwrap_or("").to_string();
    let _ = std::fs::remove_dir_all(&d);
    raw.strip_prefix("Int(")
        .and_then(|s| s.split(',').next())
        .map_or(raw.clone(), str::to_string)
}

#[test]
fn structural_equality_matches_an_independent_model_on_both_backends() {
    let mut r = Rng(0x5EC0_E901);
    let (mut eqs, mut total) = (0usize, 0usize);
    for case in 0..40 {
        let mut body = String::from("ƒ main() → u64 ! ∅ {\n  μr ≔ 0u64;\n");
        let mut want: u64 = 0;
        for i in 0..16u32 {
            let a = gen_e(&mut r);
            let b = match r.below(3) {
                0 => a.clone(),
                1 => tweak(&a, &mut r),
                _ => gen_e(&mut r),
            };
            // nửa số phép so dùng tuple bọc `(E, u8)`/`Option<E>` để phủ tuple/Option lồng enum người dùng
            let (la, lb, eq) = match r.below(3) {
                0 => (lit_e(&a), lit_e(&b), a == b),
                1 => {
                    let k = r.below(2) as u8;
                    (
                        format!("({}, {k}u8)", lit_e(&a)),
                        format!("({}, {k}u8)", lit_e(&b)),
                        a == b,
                    )
                }
                _ => (
                    format!("Some({})", lit_e(&a)),
                    format!("Some({})", lit_e(&b)),
                    a == b,
                ),
            };
            let (op, holds) = if r.below(2) == 0 {
                ("==", eq)
            } else {
                ("≠", !eq)
            };
            if holds {
                want |= 1u64 << i;
            }
            eqs += usize::from(eq);
            total += 1;
            body.push_str(&format!(
                "  ⎇ {la} {op} {lb} {{ r ← r + {}u64; }}\n",
                1u64 << i
            ));
        }
        body.push_str("  r\n}\n");
        let src = format!("{HEADER}{body}");
        for (backend, profile) in [
            ("interpreter", "dev"),
            ("llvm", "dev"),
            ("llvm", "release-o2"),
        ] {
            let got = run(
                &src,
                backend,
                profile,
                &format!("{case}-{backend}-{profile}"),
            );
            assert_eq!(
                got,
                want.to_string(),
                "ca {case} {backend}/{profile}:\n{src}"
            );
        }
    }
    // phủ cả hai phía: không phải gần như mọi cặp đều khác (hay đều bằng)
    assert!(
        eqs * 5 > total && eqs * 5 < total * 4,
        "phân bố bằng/khác lệch: {eqs}/{total}"
    );
}

/// FB-P2-05 (2026-11-30): `==`/`≠` gặp khi kiểu toán hạng còn biến suy diễn LỒNG (`Option<_>`, `(Option<_>, u8)`, `Result<_, u8>`…) phải
/// được kiểm lại SAU khi giải. Lưới VÉT CẠN vỏ × kiểu lõi (so được / không) × thứ tự (so TRƯỚC hay SAU khi lõi được biết) × `==`/`≠`:
/// mô hình — lõi so được ⇒ xanh; lõi không so được ⇒ ĐỎ, chỉ E0301/E0303, KHÔNG BAO GIỜ xanh hay ICE (trước sửa: `Secret` xanh, `f64`/`&T` ICE).
#[test]
fn equality_on_late_resolved_types_is_rechecked_after_inference() {
    // (vỏ ban đầu chưa biết lõi, vỏ chứa lõi `{}`)
    let shells = [
        ("None", "Some({})"),
        ("(None, 1u8)", "(Some({}), 1u8)"),
        ("Err(0u8)", "Ok({})"),
        ("Some(None)", "Some(Some({}))"),
        ("(2u8, (None, 'q'))", "(2u8, (Some({}), 'q'))"),
    ];
    // (lõi, so được?)
    let cores = [
        ("5u32", true),
        ("'c'", true),
        ("true", true),
        ("\"s\"", true),
        ("YesEq { x: 1 }", true),
        ("Ordering::Less", true),
        ("(1u8, -2i64)", true),
        ("1.5", false),
        ("&v", false),
        ("Secret::new(1u8)", false),
        ("NoEq { x: 1 }", false),
        ("(1.5, 2u8)", false),
        ("Some(&v)", false),
    ];
    let mut n = 0usize;
    for (i, (init, wrap)) in shells.iter().enumerate() {
        for (j, (core, ok)) in cores.iter().enumerate() {
            for before in [true, false] {
                for op in ["==", "≠"] {
                    let full = wrap.replace("{}", core);
                    let assign = format!("  a ← {full};\n");
                    let cmp = format!("  r ≔ a {op} {init};\n");
                    let (s1, s2) = if before {
                        (&cmp, &assign)
                    } else {
                        (&assign, &cmp)
                    };
                    let src = format!(
                        "▢ NoEq {{ x: u8 }}\n▢ YesEq {{ x: u8 }}\n⊐ Eq for YesEq {{ }}\n\
                         ƒ f() → bool ! ∅ {{\n  v ≔ 3i32;\n  μa ≔ {init};\n{s1}{s2}  r\n}}\n"
                    );
                    let d = std::env::temp_dir().join(format!(
                        "gt-seq-late-{}-{i}-{j}-{before}-{}",
                        std::process::id(),
                        op.len()
                    ));
                    let _ = std::fs::remove_dir_all(&d);
                    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
                    let f = d.join("prog.gt");
                    std::fs::write(&f, &src).expect("ghi");
                    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
                        .args(["check", "--json"])
                        .arg(&f)
                        .output()
                        .expect("chạy gritc");
                    let _ = std::fs::remove_dir_all(&d);
                    let text = String::from_utf8_lossy(&o.stdout).into_owned();
                    let line = text
                        .lines()
                        .rev()
                        .find(|l| l.starts_with('{'))
                        .unwrap_or("");
                    let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
                    let verdict = v["verdict"].as_str().unwrap_or("").to_string();
                    let codes: Vec<String> = v["diagnostics"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|d| d["code"].as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    if *ok {
                        assert_eq!(verdict, "green", "{codes:?}\n{src}");
                    } else {
                        assert_eq!(verdict, "red", "{codes:?}\n{src}");
                        assert!(
                            !codes.is_empty() && codes.iter().all(|c| c == "E0301" || c == "E0303"),
                            "{codes:?}\n{src}"
                        );
                    }
                    n += 1;
                }
            }
        }
    }
    assert_eq!(n, 5 * 13 * 2 * 2);
}

/// `gritc check --json` trên một chương trình: (phán quyết, tập mã chẩn đoán đã sắp xếp)
fn check_verdict(dir: &std::path::Path, src: &str) -> (String, Vec<String>) {
    let f = dir.join("prog.gt");
    std::fs::write(&f, src).expect("ghi");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["check", "--json"])
        .arg(&f)
        .output()
        .expect("chạy gritc");
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let line = text
        .lines()
        .rev()
        .find(|l| l.starts_with('{'))
        .unwrap_or("");
    let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
    let mut codes: Vec<String> = v["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|d| d["code"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    codes.sort();
    codes.dedup();
    (v["verdict"].as_str().unwrap_or("").to_string(), codes)
}

/// Rà lớp FB-P2-05 (QĐ-1 2026-12-02, việc 3): `< ≤ > ≥` trên kiểu có `Ord` mà tham số kiểu còn biến suy diễn LỒNG lúc gặp toán tử. Vỏ: `H<T> { v: Option<T> }`
/// và `G<T> { v: Option<Option<T>> }` có `⊐ <T: Ord> Ord`; lõi sau cùng được gán ở lệnh SAU (`before`) hay TRƯỚC (`after`) phép so.
/// Bất biến AN TOÀN (không bao giờ xanh khi lõi không `Ord`): lõi không `Ord` ⇒ ĐỎ chỉ E0301/E0309 ở mọi thứ tự; lõi `Ord` ⇒ XANH khi đã giải
/// trước phép so; khi phép so đến TRƯỚC lúc giải, M4 TỪ CHỐI bảo thủ (E0301) — giới hạn đã biết (ghi KNOWN_LIMITATIONS), không bao giờ chấp nhận sai.
/// Prelude (không có `lib/std`) không cài `Ord` cho số/`char`/`bool`/`&str`: chúng là lõi KHÔNG `Ord` ở đây (E0309).
#[test]
fn ordering_on_late_resolved_types_is_never_accepted_for_a_core_without_ord() {
    let shells = [
        ("H { v: None }", "H { v: Some({}) }"),
        ("G { v: None }", "G { v: Some(Some({})) }"),
    ];
    // (lõi, có Ord?)
    let cores = [
        ("YesOrd { x: 1 }", true),
        ("5u32", false),
        ("'c'", false),
        ("true", false),
        ("\"s\"", false),
        ("1.5", false),
        ("&v", false),
        ("Secret::new(1u8)", false),
        ("NoOrd { x: 1 }", false),
        ("(1u8, 2u8)", false),
        ("Some(3u8)", false),
    ];
    let d = std::env::temp_dir().join(format!("gt-sord-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let (mut n, mut green_after, mut red_before_ord) = (0usize, 0usize, 0usize);
    for (init, wrap) in &shells {
        for (core, ord) in &cores {
            for before in [true, false] {
                for op in ["<", "≤", ">", "≥"] {
                    let full = wrap.replace("{}", core);
                    let assign = format!("  a ← {full};\n");
                    let cmp = format!("  r ≔ a {op} {init};\n");
                    let (s1, s2) = if before {
                        (&cmp, &assign)
                    } else {
                        (&assign, &cmp)
                    };
                    let src = format!(
                        "▢ NoOrd {{ x: u8 }}\n▢ YesOrd {{ x: u8 }}\n\
                         ⊐ Ord for YesOrd {{ ƒ cmp(&self, o: &YesOrd) → Ordering ! ∅ {{ Ordering::Equal }} }}\n\
                         ▢ H<T> {{ v: Option<T> }}\n⊐ <T: Ord> Ord for H<T> {{ ƒ cmp(&self, o: &H<T>) → Ordering ! ∅ {{ Ordering::Equal }} }}\n\
                         ▢ G<T> {{ v: Option<Option<T>> }}\n⊐ <T: Ord> Ord for G<T> {{ ƒ cmp(&self, o: &G<T>) → Ordering ! ∅ {{ Ordering::Equal }} }}\n\
                         ƒ f() → bool ! ∅ {{\n  v ≔ 3i32;\n  μa ≔ {init};\n{s1}{s2}  r\n}}\n"
                    );
                    let (verdict, codes) = check_verdict(&d, &src);
                    if !*ord {
                        assert_eq!(
                            verdict, "red",
                            "lõi không Ord bị chấp nhận!\n{codes:?}\n{src}"
                        );
                        assert!(
                            !codes.is_empty() && codes.iter().all(|c| c == "E0301" || c == "E0309"),
                            "{codes:?}\n{src}"
                        );
                    } else if before {
                        // đến trước lúc giải: từ chối bảo thủ (E0301) hoặc (nếu sau này M4 hoãn) xanh
                        assert!(
                            verdict == "green" || codes == ["E0301"],
                            "{verdict} {codes:?}\n{src}"
                        );
                        red_before_ord += usize::from(verdict == "red");
                    } else {
                        assert_eq!(verdict, "green", "{codes:?}\n{src}");
                        green_after += 1;
                    }
                    n += 1;
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(n, 2 * 11 * 2 * 4);
    assert_eq!(green_after, 2 * 4, "phủ phía xanh");
    // hiện trạng ghi nhận: 8 ca lõi Ord đến-trước bị từ chối bảo thủ (khoá để thay đổi hành vi phải có chủ ý)
    assert_eq!(
        red_before_ord,
        2 * 4,
        "giới hạn đã biết (hoãn kiểm Ord) đổi"
    );
}

/// Rà lớp FB-P2-05: `[v; N]` đòi `T: Copy` khi `N ≠ 1` (E0309, QĐ-4) phải được kiểm lại SAU khi `T` được giải (`v` là vỏ `M<T>`
/// còn biến suy diễn lúc dựng mảng) và với `N` là hằng/biểu thức. Mô hình ĐỘC LẬP: `N = 1` ⇒ xanh (chỉ move); `N ≠ 1` ⇒ xanh ⇔ lõi `Copy`; không bao giờ xanh với
/// lõi không `Copy` khi `N ≠ 1` (nhân bản bit `Owned`/`Secret`/`&!` = D13/ĐKC #12).
#[test]
fn repeat_array_copy_requirement_is_rechecked_after_inference_and_for_const_lengths() {
    // (biểu thức độ dài, giá trị)
    let lens = [
        ("1usize", 1u32),
        ("2usize", 2),
        ("3usize", 3),
        ("K1", 1),
        ("K3", 3),
        ("2usize - 1usize", 1),
        ("1usize + 1usize", 2),
    ];
    // (lõi, Copy?)
    let cores = [
        ("5u8", true),
        ("true", true),
        ("'c'", true),
        ("YesCopy { x: 1 }", true),
        ("(1u8, 'q')", true),
        ("Secret::new(1u8)", false),
        ("NoCopy { x: 1 }", false),
        ("&!z", false),
        // OPTCOPY: `Option<T>` là Copy đúng khi `T` là Copy
        ("Some(2u8)", true),
        ("Some(NoCopy { x: 1 })", false),
        ("Some(Secret::new(1u8))", false),
    ];
    let d = std::env::temp_dir().join(format!("gt-srep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let (mut n, mut greens, mut reds) = (0usize, 0usize, 0usize);
    for (len, val) in &lens {
        for (core, copy) in &cores {
            for before in [true, false] {
                let body = if before {
                    format!("  μa ≔ [M::N; {len}];\n  a[0usize] ← M::S({core});\n")
                } else {
                    format!("  x ≔ M::S({core});\n  μa ≔ [M::N; {len}];\n  a[0usize] ← x;\n")
                };
                let src = format!(
                    "▢ NoCopy {{ x: u8 }}\n▢ YesCopy {{ x: u8 }}\n⊐ Copy for YesCopy {{ }}\n\
                     ⊔ M<T> {{ N, S(T) }}\n⊐ <T: Copy> Copy for M<T> {{ }}\n\
                     □ K1: usize ≔ 1usize;\n□ K3: usize ≔ 3usize;\n\
                     ƒ f() ! ∅ {{\n  μz ≔ 0u8;\n{body}}}\n"
                );
                let (verdict, codes) = check_verdict(&d, &src);
                if *val == 1 || *copy {
                    assert_eq!(verdict, "green", "{codes:?}\n{src}");
                    greens += 1;
                } else {
                    assert_eq!(
                        verdict, "red",
                        "[v; N] không Copy bị chấp nhận!\n{codes:?}\n{src}"
                    );
                    assert_eq!(codes, ["E0309"], "{src}");
                    reds += 1;
                }
                n += 1;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(n, 7 * 11 * 2);
    assert!(greens > 0 && reds > 0, "phủ hai phía: {greens}/{reds}");
}

/// Rà lớp FB-P2-05: E0318 (`Cell`/`Vec`/`Arena::alloc` không chứa được giá trị có glue — `Secret`) phải bắt khi kiểu phần tử được giải MUỘN (`None` rồi mới `Some(Secret)`)
/// hay SỚM; lõi thường (`u8`) luôn xanh. (Các điểm kiểm này chạy ở hậu kỳ sau suy diễn nên không có lỗ như `==`; lưới khoá điều đó.)
#[test]
fn glue_source_restrictions_hold_when_the_element_type_is_resolved_late() {
    let d = std::env::temp_dir().join(format!("gt-sglue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    let mut n = 0usize;
    for shell in ["cell", "vec", "arena"] {
        for (core, ty, bad) in [
            ("5u8", "u8", false),
            ("Secret::new(1u8)", "Secret<u8>", true),
        ] {
            for late in [false, true] {
                let body = match (shell, late) {
                    ("cell", true) => format!("  μc ≔ Cell::new(None);\n  c.set(Some({core}));\n"),
                    ("cell", false) => format!("  c ≔ Cell::new(Some({core}));\n"),
                    ("vec", true) => format!(
                        "  al ≔ Arena::new();\n  μv ≔ Vec::new(&al);\n  v.push(None);\n  v.push(Some({core}));\n"
                    ),
                    ("vec", false) => format!(
                        "  al ≔ Arena::new();\n  μv ≔ Vec::new(&al);\n  v.push(Some({core}));\n"
                    ),
                    (_, true) => "  al ≔ Arena::new();\n  use_it(al.alloc(None));\n".to_string(),
                    (_, false) => {
                        format!("  al ≔ Arena::new();\n  use_it(al.alloc(Some({core})));\n")
                    }
                };
                let src =
                    format!("ƒ use_it(r: &Option<{ty}>) ! ∅ {{ }}\nƒ f() ! {{mem}} {{\n{body}}}\n");
                let (verdict, codes) = check_verdict(&d, &src);
                if bad {
                    assert_eq!(verdict, "red", "Secret trong {shell} bị chấp nhận!\n{src}");
                    assert_eq!(codes, ["E0318"], "{src}");
                } else {
                    assert_eq!(verdict, "green", "{codes:?}\n{src}");
                }
                n += 1;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(n, 12);
}
