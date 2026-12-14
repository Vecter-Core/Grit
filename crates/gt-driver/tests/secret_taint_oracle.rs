//! FB-V4-19 (Gemini V4-19 a, b; V3-30 mở rộng): taint S202 qua THAM CHIẾU đi qua vật mang. Bộ sinh: hai biến `x`, `y`; một tham chiếu `&!P` (P ∈ {x, y}) được cất vào một VẬT MANG
//! (trực tiếp, tuple, struct, `Some`, kết quả hàm `id`, `id(id(·))`, tuple lồng, tái mượn `&!*p`), lấy ra, rồi `*r ← s.declassify()`; cuối cùng `log(Q)` với Q ∈ {x, y}.
//! Mô hình ĐỘC LẬP (không chạy checker): giá trị nhạy cảm được ghi vào P, nên S202 phải xuất hiện ⇔ Q = P; Q ≠ P ⇒ KHÔNG S202 (độ chính xác: tập trỏ-tới không nhiễm
//! biến khác). S201 (`declassify`) luôn có; không bao giờ có mã lỗi E. Trước sửa: mọi vật mang ngoài "trực tiếp"/tái mượn đều thiếu S202 (Aggregate và kết quả `Call` không mang tập trỏ-tới).
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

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

const CARRIERS: [&str; 8] = [
    "direct",
    "reborrow",
    "tuple",
    "nested_tuple",
    "struct",
    "option",
    "fn_result",
    "fn_result_twice",
];

/// (các câu lệnh tạo `r: &!u32` trỏ vào `p`)
fn carrier(kind: usize, p: &str) -> String {
    match kind {
        0 => format!("  r ≔ &!{p};\n"),
        1 => format!("  q ≔ &!{p};\n  r ≔ &!*q;\n"),
        2 => format!("  t ≔ (&!{p}, 0u32);\n  r ≔ t.0;\n"),
        3 => format!("  t ≔ (0u32, (&!{p}, 1u32));\n  r ≔ t.1.0;\n"),
        4 => format!("  w ≔ W {{ r: &!{p} }};\n  r ≔ w.r;\n"),
        5 => format!(
            "  o ≔ Some(&!{p});\n  ⌥ o {{\n    Some(rr) ↦ {{ *rr ← s.declassify(); }},\n    None ↦ {{ }},\n  }}\n"
        ),
        6 => format!("  r ≔ id(&!{p});\n"),
        _ => format!("  r ≔ id(id(&!{p}));\n"),
    }
}

#[test]
fn declassified_value_written_through_a_carried_reference_taints_exactly_its_target_fb_v4_19() {
    let mut r = Rng(0x5EED_0019_7A1D);
    let mut tally = [0u32; 8];
    let (mut hit, mut miss) = (0u32, 0u32);
    for case in 0..160 {
        let kind = case % CARRIERS.len();
        let p = if r.below(2) == 0 { "x" } else { "y" };
        let q = if r.below(2) == 0 { "x" } else { "y" };
        let mut body = String::new();
        body.push_str("  μ x: u32 ≔ 0u32;\n  μ y: u32 ≔ 0u32;\n");
        body.push_str(&carrier(kind, p));
        // vật mang `option` đã ghi trong nhánh mẫu; các vật mang khác ghi qua `r`
        if kind != 5 {
            body.push_str("  *r ← s.declassify();\n");
        }
        body.push_str(&format!("  log({q});\n"));
        let src = format!(
            "▢ W<'a> {{ r: &!'a u32 }}\nƒ log(v: u32) ! {{io}} {{ }}\nƒ id(r: &!u32) → &!u32 ! ∅ {{ r }}\nƒ f(s: Secret<u32>) ! {{io}} {{\n{body}}}\n"
        );
        let res = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                text: src.clone(),
            }],
            &Options::default(),
        )
        .expect("đầu vào hợp lệ");
        let codes: Vec<String> = res
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str().to_string())
            .filter(|c| c.starts_with('E') || c.starts_with('S'))
            .collect();
        assert!(
            !codes.iter().any(|c| c.starts_with('E')),
            "#{case} ({}): mẫu sinh ra không hợp lệ {codes:?}\n{src}",
            CARRIERS[kind]
        );
        assert!(
            codes.iter().any(|c| c == "S201"),
            "#{case}: thiếu S201 {codes:?}\n{src}"
        );
        let want = p == q;
        let got = codes.iter().any(|c| c == "S202");
        assert_eq!(
            got,
            want,
            "#{case} ({}, trỏ {p}, ghi log({q})): S202 {} (mô hình {})\n{src}",
            CARRIERS[kind],
            if got { "có" } else { "không có" },
            if want { "có" } else { "không có" }
        );
        tally[kind] += 1;
        if want {
            hit += 1;
        } else {
            miss += 1;
        }
    }
    assert!(tally.iter().all(|n| *n >= 15), "bộ sinh lệch: {tally:?}");
    assert!(hit >= 40 && miss >= 40, "thiếu ca dương/âm: {hit}/{miss}");
}

/// FB-V4-19 (d): taint qua vật `■` TĨNH dùng chung (Mutex::with, Atomic::store/load). Hai vật tĩnh cùng loại `A`, `B`; ghi giá trị nhạy cảm vào P ∈ {A, B}, đọc lại từ Q ∈ {A, B},
/// rồi `log` kết quả. Mô hình độc lập: S202 ⇔ P = Q (vật tĩnh khác nhau không nhiễm lẫn nhau). Trước sửa: mọi ca thiếu S202 (mỗi lần dùng `■` là một bản sao tạm riêng).
#[test]
fn declassified_value_written_into_a_static_cell_taints_exactly_that_static_fb_v4_19d() {
    let mut r = Rng(0x5EED_0019_D00D);
    let (mut hit, mut miss, mut mx, mut at) = (0u32, 0u32, 0u32, 0u32);
    for case in 0..80 {
        let mutex = case % 2 == 0;
        let p = if r.below(2) == 0 { "A" } else { "B" };
        let q = if r.below(2) == 0 { "A" } else { "B" };
        let (decls, write, read) = if mutex {
            (
                "#level(\"1\")\n▢ Lo { }\n■ A: Mutex<u32, Lo> ≔ Mutex::new(0u32);\n■ B: Mutex<u32, Lo> ≔ Mutex::new(0u32);\nƒ set(v: &!u32, n: u32) → u32 ! ∅ { *v ← n; n }\nƒ rd(v: &!u32, n: u32) → u32 ! ∅ { *v }\n",
                format!("  {p}.with(set, s.declassify());\n"),
                format!("  r ≔ {q}.with(rd, 0u32);\n"),
            )
        } else {
            (
                "■ A: Atomic<u32> ≔ Atomic::new(0u32);\n■ B: Atomic<u32> ≔ Atomic::new(0u32);\n",
                format!("  {p}.store(s.declassify(), AtomicOrdering::Relaxed);\n"),
                format!("  r ≔ {q}.load(AtomicOrdering::Relaxed);\n"),
            )
        };
        let effects = if mutex { "{io, lock(Lo)}" } else { "{io}" };
        let src = format!(
            "{decls}ƒ log(v: u32) ! {{io}} {{ }}\nƒ f(s: Secret<u32>) ! {effects} {{\n{write}{read}  log(r);\n}}\n"
        );
        let res = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                text: src.clone(),
            }],
            &Options::default(),
        )
        .expect("đầu vào hợp lệ");
        let codes: Vec<String> = res
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str().to_string())
            .filter(|c| c.starts_with('E') || c.starts_with('S'))
            .collect();
        assert!(
            !codes.iter().any(|c| c.starts_with('E')),
            "#{case}: mẫu sinh ra không hợp lệ {codes:?}\n{src}"
        );
        let want = p == q;
        let got = codes.iter().any(|c| c == "S202");
        assert_eq!(
            got, want,
            "#{case} (mutex={mutex}, ghi {p}, đọc {q}): S202 {got} (mô hình {want})\n{src}"
        );
        if want {
            hit += 1;
        } else {
            miss += 1;
        }
        if mutex {
            mx += 1;
        } else {
            at += 1;
        }
    }
    assert!(
        hit >= 20 && miss >= 20 && mx >= 30 && at >= 30,
        "bộ sinh lệch: {hit}/{miss}/{mx}/{at}"
    );
}
