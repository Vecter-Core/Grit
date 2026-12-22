//! V4-01 (FB-V4-01, 2026-12-07): chữ ký REGION của impl không được hứa ít hơn trait (ADR-023 §4, tinh chỉnh ADR §17.3: R1 + R2).
//! Bộ sinh cặp trait/impl: trait `⊏ T { ƒ m… → R(r) }` và impl cho `Hold<'s> { p: &'s str }` với `R(r')`, `R` ∈ {`&'r str` (hiệp biến),
//! `Option<&'r str>` (hiệp biến), `Cell<&'r str>` (BẤT BIẾN)}. Hai họ:
//!  F1 `self` theo giá trị + hai đầu vào `x: &'a str, y: &'b str`; r, r' ∈ {a, b, 'static, 's}.
//!  F2 `&self` (không đầu vào tham chiếu khác ⇒ elision gắn với khoản mượn `&self`); r ∈ {mượn-self, 'static}, r' ∈ {mượn-self, 'static, 's}.
//! Thân hàm luôn `core::exit(0u32)` (hiệu ứng `div` ở cả trait lẫn impl) để chỉ kiểm chữ ký region, không phụ thuộc M6 thân.
//! Mô hình ĐỘC LẬP (ngữ nghĩa, không phải mã): một region impl r' thay cho trait r an toàn ⇔ r' = r, hoặc (r' = 'static ∧ r ≠ 'static ∧ vị trí hiệp biến),
//! hoặc (r' = 's ∧ họ F2 ∧ r = mượn-self ∧ hiệp biến) — vì `'s: 'mượn` nhưng `'s` KHÔNG sống lâu hơn một đầu vào độc lập hay `Self` theo giá trị.
//! Không an toàn ⇔ `gritc check` ĐỎ chỉ E0311; an toàn ⇔ xanh. Trước sửa: `'s` rò (F1, `rel` rỗng đúng tầm thường) và vị trí bất biến bị nới `'static`.
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Debug)]
enum R {
    A,
    B,
    Static,
    SelfRegion,
    Elided,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Ref,
    Opt,
    Cell,
}

fn region_txt(r: R) -> &'static str {
    match r {
        R::A => "'a ",
        R::B => "'b ",
        R::Static => "'static ",
        R::SelfRegion => "'s ",
        R::Elided => "",
    }
}

fn shape_txt(s: Shape, r: R) -> String {
    let inner = format!("&{}str", region_txt(r));
    match s {
        Shape::Ref => inner,
        Shape::Opt => format!("Option<{inner}>"),
        Shape::Cell => format!("Cell<{inner}>"),
    }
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
}

fn check(dir: &std::path::Path, case: &str, src: &str) -> (String, Vec<String>) {
    let f = dir.join(format!("c{case}.gt"));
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
    let verdict = v["verdict"].as_str().unwrap_or("").to_string();
    let codes: Vec<String> = v["diagnostics"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|d| d["level"].as_str() == Some("error"))
                .filter_map(|d| d["code"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    (verdict, codes)
}

#[test]
fn trait_impl_region_signatures_match_an_independent_soundness_model() {
    let mut r = Rng(0x01AB_5E77);
    let dir = std::env::temp_dir().join(format!("gt-region-sig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let (mut red, mut green, mut leak_self, mut widen_inv) = (0usize, 0usize, 0usize, 0usize);
    for case in 0..200 {
        let by_ref = case % 2 == 1;
        let shape = [Shape::Ref, Shape::Opt, Shape::Cell][r.below(3) as usize];
        let inv = shape == Shape::Cell;
        let (tr, ir) = if by_ref {
            let tr = [R::Elided, R::Static][r.below(2) as usize];
            let ir = [R::Elided, R::Static, R::SelfRegion][r.below(3) as usize];
            (tr, ir)
        } else {
            let tr = [R::A, R::B, R::Static][r.below(3) as usize];
            let ir = [R::A, R::B, R::Static, R::SelfRegion][r.below(4) as usize];
            (tr, ir)
        };
        let sound = ir == tr
            || (ir == R::Static && tr != R::Static && !inv)
            || (ir == R::SelfRegion && by_ref && tr == R::Elided && !inv);
        let (head, ps) = if by_ref {
            ("ƒ m(&self)", "")
        } else {
            ("ƒ m<'a, 'b>(self", ", x: &'a str, y: &'b str")
        };
        let sig = |s: Shape, rg: R| {
            if by_ref {
                format!("{head} → {} ! {{div}}", shape_txt(s, rg))
            } else {
                format!("{head}{ps}) → {} ! {{div}}", shape_txt(s, rg))
            }
        };
        let impl_head = "⊐ <'s> T for Hold<'s>";
        // thân phân kỳ: không có luồng dữ liệu để M6 phàn nàn — chỉ kiểm CHỮ KÝ (validate), đúng đối tượng của V4-01
        let body = "core::exit(0u32)";
        let src = format!(
            "▢ Hold<'s> {{ p: &'s str }}\n⊏ T {{ {}; }}\n{impl_head} {{ {} {{ {body} }} }}\nƒ main() → i32 ! ∅ {{ 0i32 }}\n",
            sig(shape, tr),
            sig(shape, ir)
        );
        let (verdict, codes) = check(&dir, &case.to_string(), &src);
        if sound {
            assert!(
                verdict == "green" || verdict == "yellow",
                "ca {case}: {codes:?}\n{src}"
            );
            green += 1;
        } else {
            assert_eq!(verdict, "red", "ca {case}: {codes:?}\n{src}");
            assert!(
                !codes.is_empty() && codes.iter().all(|c| c == "E0311"),
                "ca {case}: {codes:?}\n{src}"
            );
            red += 1;
            leak_self += usize::from(ir == R::SelfRegion);
            widen_inv += usize::from(ir == R::Static && inv);
        }
    }
    // F3 (FB-TRAITLT-3): trait hứa `'a`, impl trả `'s`. An toàn ⇔ có một khoản mượn `&'a` BAO NGOÀI `Self` (khi đó `'s: 'a`) và vị trí hiệp biến.
    let params = [
        ("&'a Self", true),
        ("&'a (i32, Self)", true),
        ("&'a [Self]", true),
        ("&'a &'b Self", true),
        ("(&'a i32, Self)", false),
        ("(&'a i32, Option<Self>)", false),
        ("W<'a, Self>", false),
        ("(Self, &'a i32)", false),
        ("&'b (&'a i32, Self)", false),
    ];
    for (k, (param, wraps)) in params.iter().enumerate() {
        for shape in [Shape::Ref, Shape::Opt, Shape::Cell] {
            let sig = |rg: R| {
                format!(
                    "ƒ m<'a, 'b>(&self, p: {param}) → {} ! {{div}}",
                    shape_txt(shape, rg)
                )
            };
            let src = format!(
                "▢ Hold<'s> {{ p: &'s str }}\n▢ W<'a, V> {{ a: &'a i32, v: V }}\n⊏ T {{ {}; }}\n⊐ <'s> T for Hold<'s> {{ {} {{ core::exit(0u32) }} }}\nƒ main() → i32 ! ∅ {{ 0i32 }}\n",
                sig(R::A),
                sig(R::SelfRegion)
            );
            let (verdict, codes) = check(&dir, &format!("w{k}"), &src);
            if *wraps && shape != Shape::Cell {
                assert_eq!(verdict, "green", "{codes:?}\n{src}");
            } else {
                assert_eq!(verdict, "red", "{codes:?}\n{src}");
                assert!(codes.iter().all(|c| c == "E0311"), "{codes:?}\n{src}");
            }
        }
    }
    // F4 (FB-TRAITLT-4): mỗi vị trí là `Self` hoặc `Hold<'a>`; impl được nhận ⇔ viết `Self` ở đúng các vị trí của trait.
    // Mọi tổ hợp cùng một kiểu khi xoá lifetime, nên chỉ phép so vùng phân biệt được.
    // `z` cho `'a` một nguồn ở đầu vào (kết quả mang lifetime không có nguồn bị cấm riêng).
    let word = |b: usize| if b == 1 { "Self" } else { "Hold<'a>" };
    for (t, i) in (0..8usize).flat_map(|t| (0..8usize).map(move |i| (t, i))) {
        let sig = |m: usize| {
            format!(
                "ƒ m<'a>(&self, z: &'a str, x: {}, y: {}) → {} ! {{div}}",
                word(m & 1),
                word(m >> 1 & 1),
                word(m >> 2 & 1)
            )
        };
        let src = format!(
            "▢ Hold<'s> {{ p: &'s str }}\n⊏ T {{ {}; }}\n⊐ <'s> T for Hold<'s> {{ {} {{ core::exit(0u32) }} }}\nƒ main() → i32 ! ∅ {{ 0i32 }}\n",
            sig(t),
            sig(i)
        );
        let (verdict, codes) = check(&dir, &format!("p{t}{i}"), &src);
        if t == i {
            assert_eq!(verdict, "green", "{codes:?}\n{src}");
        } else {
            assert_eq!(verdict, "red", "{codes:?}\n{src}");
            assert!(codes.iter().all(|c| c == "E0311"), "{codes:?}\n{src}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        red >= 40 && green >= 40 && leak_self >= 10 && widen_inv >= 5,
        "red {red} green {green} rò-Self {leak_self} nới-bất-biến {widen_inv}"
    );
}
