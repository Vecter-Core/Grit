//! L17-C (Gemini V4-08, V4-25, V4-32, V4-39 — DoS trình biên dịch/công cụ/std): mỗi mẫu chạy `gritc` THẬT ở tiến trình con có TRẦN BỘ NHỚ (`ulimit -v`) và đồng hồ;
//! yêu cầu: kết thúc (không abort/OOM, không treo) với chẩn đoán ĐỎ có mã. Trước sửa: V4-08 và V4-09 SIGABRT (exit 134) dưới 1,5 GB; V4-39 vượt đồng hồ.
//! Chỉ Unix (`ulimit` qua `sh`): trên Windows không chạy (CHƯA KIỂM ở đó).
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use std::io::Write;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(unix)]
use std::process::{Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
struct Run {
    code: Option<i32>,
    out: String,
    timed_out: bool,
}

/// `gritc check --json [--edition=N]` trên `src`, trần bộ nhớ `mem_kb` (KiB), đồng hồ `secs`.
#[cfg(unix)]
fn gritc_check(tag: &str, src: &str, edition: u32, mem_kb: u64, secs: u64) -> Run {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("dos_limits")
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let p = dir.join("main.gt");
    std::fs::write(&p, src).expect("ghi");
    let outp = dir.join("out.json");
    let out_file = std::fs::File::create(&outp).expect("tạo tệp ra");
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "ulimit -v {mem_kb}; exec \"$0\" check --json --edition={edition} \"$1\""
        ))
        .arg(env!("CARGO_BIN_EXE_gritc"))
        .arg(&p)
        .stdin(Stdio::null())
        .stdout(out_file)
        .stderr(Stdio::null())
        .spawn()
        .expect("chạy gritc");
    let t0 = Instant::now();
    let (mut timed_out, mut code) = (false, None);
    loop {
        if let Some(st) = child.try_wait().expect("chờ") {
            code = st.code();
            break;
        }
        if t0.elapsed() > Duration::from_secs(secs) {
            let _ = child.kill();
            let _ = child.wait();
            timed_out = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Run {
        code,
        out: std::fs::read_to_string(&outp).unwrap_or_default(),
        timed_out,
    }
}

#[cfg(unix)]
fn assert_red_with(r: &Run, want_code: &str, what: &str) {
    assert!(!r.timed_out, "{what}: quá đồng hồ (treo)");
    assert_eq!(
        r.code,
        Some(1),
        "{what}: gritc không thoát ĐỎ (mã 1; 134 = abort/OOM, 2 = ICE): {:?}",
        r.code
    );
    assert!(
        r.out.contains(&format!("\"{want_code}\"")),
        "{what}: thiếu mã {want_code}: {}",
        r.out.chars().take(400).collect::<String>()
    );
}

/// V4-08: hàm generic đệ quy đa hình CHƯA gọi — đồ thị instance không được nở vô hạn tới 20 000 mức kiểu.
#[cfg(unix)]
#[test]
fn polymorphic_recursion_in_uncalled_generic_does_not_blow_up_fb_v4_08() {
    let src = "ƒ f<T>(x: T) ! ∅ { f(Option::Some(x)) }\nƒ main() → u32 ! ∅ { 0u32 }\n";
    let r = gritc_check("v408", src, 1, 1_572_864, 60);
    assert_red_with(&r, "E0703", "V4-08");
    // hai tham số kiểu, chỉ một nở: cắt theo BẤT KỲ đối số nào quá sâu (không phải tất cả)
    let src2 = "ƒ g<T, U>(x: T, y: U) ! ∅ { g(Option::Some(x), y) }\nƒ main() → u32 ! ∅ { 0u32 }\n";
    let r2 = gritc_check("v408b", src2, 1, 1_572_864, 60);
    assert_red_with(&r2, "E0703", "V4-08 (hai tham số)");
}

/// V4-09: `missing()` gom MỌI hàng khai triển or-pattern (`R·A` hàng, mỗi hàng nhân bản các alternative cột sau) TRƯỚC khi so ngân sách ⇒ 3 cột × 300 alternative
/// (~2,7 KB mã) hết bộ nhớ dưới 1,5 GiB (abort, mã 134). Sau sửa: đếm trước khi cấp phát ⇒ E0305 (vượt giới hạn khai triển).
#[cfg(unix)]
#[test]
fn or_pattern_expansion_is_counted_before_it_is_allocated_fb_v4_09() {
    let alt = vec!["()"; 300].join("|");
    let src = format!(
        "ƒ main() → u32 ! ∅ {{\n  x ≔ ((), (), ());\n  ⌥ x {{ ({alt}, {alt}, {alt}) ↦ 0u32 }}\n}}\n"
    );
    let r = gritc_check("v409", &src, 2, 1_572_864, 60);
    assert_red_with(&r, "E0305", "V4-09");
}

/// V4-09 (biên dưới): khai triển vừa phải (2 cột × 220 alternative = 48 400 hàng ≤ ngân sách) vẫn được chấp nhận; chỉ vượt ngân sách mới E0305.
#[cfg(unix)]
#[test]
fn moderate_or_pattern_expansion_still_passes_fb_v4_09() {
    let alt = vec!["()"; 220].join("|");
    let src =
        format!("ƒ main() → u32 ! ∅ {{\n  x ≔ ((), ());\n  ⌥ x {{ ({alt}, {alt}) ↦ 0u32 }}\n}}\n");
    let r = gritc_check("v409ok", &src, 2, 1_572_864, 60);
    assert!(!r.timed_out, "V4-09 (biên): quá đồng hồ");
    assert_eq!(
        r.code,
        Some(0),
        "V4-09 (biên): khai triển vừa phải phải xanh: {}",
        r.out.chars().take(300).collect::<String>()
    );
}

/// V4-39: `layout_of` và `lower_ty` không nhớ kết quả ⇒ kiểu "cây" (`L(n) = {a: L(n-1), b: L(n-1)}`, n = 24 ⇒ 2^24 lá) mất O(2^n): `gritc build` bản debug
/// 37,7 s (đo 2026-12-08). Sau sửa (nhớ theo kiểu) ⇒ tuyến tính theo số kiểu phân biệt; đòi xong < 10 s, thoát 0.
#[cfg(unix)]
#[test]
fn deep_type_tree_layout_is_linear_not_exponential_fb_v4_39() {
    let n = 24;
    let mut defs = String::from("▢ L1 { a: u8, b: u8 }\n");
    for i in 2..=n {
        defs.push_str(&format!("▢ L{i} {{ a: L{}, b: L{} }}\n", i - 1, i - 1));
    }
    // (1) tham số kiểu cây (hàm không được gọi): đo `needs_drop` ở M5 (check cũng chậm)
    let src1 = format!("{defs}ƒ g(x: L{n}) → u32 ! ∅ {{ 1u32 }}\nƒ main() → u32 ! ∅ {{ 0u32 }}\n");
    // (2) local kiểu cây ĐƯỢC hạ ở backend: đo `layout_of` + `lower_ty` (debug > 100 s trước sửa phần backend)
    let src2 =
        format!("{defs}ƒ main() → u32 ! ∅ {{\n  x: Option<L{n}> ≔ Option::None;\n  0u32\n}}\n");
    for (tag, src) in [("v439a", src1), ("v439b", src2)] {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("dos_limits")
            .join(tag);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("tạo thư mục");
        let p = dir.join("main.gt");
        std::fs::write(&p, &src).expect("ghi");
        let mut child = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .arg("build")
            .arg("--json")
            .arg(&p)
            .arg("-o")
            .arg(dir.join("out"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("chạy gritc");
        let t0 = Instant::now();
        let code = loop {
            if let Some(st) = child.try_wait().expect("chờ") {
                break Some(st.code());
            }
            if t0.elapsed() > Duration::from_secs(10) {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!(
            code,
            Some(Some(0)),
            "V4-39 ({tag}): `build` kiểu cây {n} bậc phải xong < 10 s (None = quá đồng hồ)"
        );
    }
}

/// V4-39c: `Env::missing` (exhaust.rs) đệ quy một khung cho MỖI cột đặc hoá: `Option<L16>` (L16 = cây 2^16 lá `u8`) với `Some(_)` ⇒ ~2^17 khung lồng (ngân sách chỉ chặn ở 50 000)
/// ⇒ tràn ngăn xếp 64 MiB của luồng `gt-big-stack` (SIGABRT, mã 134) ở `gritc check`. Sau sửa: trần độ sâu ⇒ E0305 sẵn có ("vượt giới hạn khai triển").
/// LƯU Ý: §20.2 giả định `ulimit -s 1024` (ngăn xếp luồng chính) làm tràn; thực tế `check` chạy trong luồng riêng 64 MiB cố định (`gt-stack`) nên `ulimit -s`
/// không ảnh hưởng — tràn tất định ở MỌI môi trường (kể cả CI `ulimit -s unlimited`), nên test không cần `ulimit -s`.
#[cfg(unix)]
#[test]
fn deep_ctor_expansion_is_bounded_v4_39c() {
    let n = 16;
    let mut defs = String::from("▢ L1 { a: u8, b: u8 }\n");
    for i in 2..=n {
        defs.push_str(&format!("▢ L{i} {{ a: L{}, b: L{} }}\n", i - 1, i - 1));
    }
    // Mẫu lồng tới đúng lá cuối: không hàng nào toàn `_` nên vẫn phải tách mọi cột đứng trước, sâu ~2^16.
    let pat = |last: &str| {
        let mut p = format!("L1 {{ a: _, b: {last} }}");
        for i in 2..=n {
            p = format!("L{i} {{ a: _, b: {p} }}");
        }
        p
    };
    let src = format!(
        "{defs}ƒ main() → u32 ! ∅ {{\n  x: Option<L{n}> ≔ Option::None;\n  ⌥ x {{\n    Option::Some({}) ↦ 1u32,\n    Option::Some({}) ↦ 2u32,\n    Option::None ↦ 0u32,\n  }}\n}}\n",
        pat("0u8..=127u8"),
        pat("128u8..=255u8"),
    );
    let r = gritc_check("v439c", &src, 1, 4_194_304, 30);
    assert_red_with(&r, "E0305", "V4-39c");
}

/// FB-WILD-1: hai chương trình từng chạm trần nhưng có hàng toàn `_` nên phủ hết: phải XANH, không tách cột.
#[cfg(unix)]
#[test]
fn a_catch_all_over_huge_types_is_accepted_quickly() {
    for (tag, src) in [
        (
            "v439c_wild",
            include_str!("../../../tests/limits/wildcard_arm_over_deep_type_v4_39c.gt"),
        ),
        (
            "v328_wild",
            include_str!("../../../tests/limits/wide_bool_tuple_with_catch_all_v3_28.gt"),
        ),
    ] {
        let r = gritc_check(tag, src, 1, 4_194_304, 30);
        assert!(!r.timed_out, "{tag}: quá đồng hồ");
        assert_eq!(
            r.code,
            Some(0),
            "{tag}: phải xanh: {}",
            r.out.chars().take(300).collect::<String>()
        );
    }
}

/// `Option<S>` với `S` phẳng có `m` trường (m − 1 trường kiểu `ty` rồi một `bool`), hai nhánh `Some` chỉ khác ở trường `bool` nên mọi cột trước đó phải được xét: độ sâu (tham số `depth`)
/// sâu nhất = `m + 1`; trần `depth > 1000`. `ty = u8` đi qua nhánh ĐẶC HOÁ ctor (miền hữu hạn theo khoảng), `ty = u128` đi qua nhánh `default` (miền vô hạn).
#[cfg(unix)]
fn flat_struct_match_src(m: usize, ty: &str) -> String {
    let n = m - 1;
    let fields: Vec<String> = (0..n).map(|i| format!("f{i}: {ty}")).collect();
    let wild: Vec<String> = (0..n).map(|i| format!("f{i}: _")).collect();
    let wild = wild.join(", ");
    format!(
        "▢ S {{ {}, last: bool }}\nƒ main() → u32 ! ∅ {{\n  x: Option<S> ≔ Option::None;\n  ⌥ x {{\n    Option::Some(S {{ {wild}, last: true }}) ↦ 1u32,\n    Option::Some(S {{ {wild}, last: false }}) ↦ 2u32,\n    Option::None ↦ 0u32,\n  }}\n}}\n",
        fields.join(", ")
    )
}

/// Tuple `m` cột (`u8`, cột cuối `bool`), hàng đầu có or-pattern ở cột 0: khai triển or thêm đúng MỘT mức ⇒ độ sâu sâu nhất vẫn `m + 1` (Edition 2: or-pattern).
#[cfg(unix)]
fn or_tuple_match_src(m: usize) -> String {
    let mut ty = vec!["u8"; m - 1];
    ty.push("bool");
    let mut val = vec!["0u8"; m - 1];
    val.push("false");
    let mut first = vec!["_"; m];
    first[0] = "0u8 | 1u8";
    first[m - 1] = "true";
    let mut yes = vec!["_"; m];
    yes[m - 1] = "true";
    let mut no = vec!["_"; m];
    no[m - 1] = "false";
    format!(
        "ƒ main() → u32 ! ∅ {{\n  x: ({}) ≔ ({});\n  ⌥ x {{\n    ({}) ↦ 1u32,\n    ({}) ↦ 2u32,\n    ({}) ↦ 0u32,\n  }}\n}}\n",
        ty.join(", "),
        val.join(", "),
        first.join(", "),
        yes.join(", "),
        no.join(", ")
    )
}

/// V4-39c (biên): độ sâu đúng bằng trần (`MAX_MATRIX_DEPTH` = 1000 ⇒ m = 999) vẫn XANH; vượt 1 (m = 1000) ⇒ E0305, cho CẢ BA chỗ đệ quy của `missing`
/// (đặc hoá ctor, `default`, khai triển or). Chặn trần ±1, `>` → `>=` và bỏ `depth + 1` ở từng chỗ.
#[cfg(unix)]
#[test]
fn ctor_expansion_depth_cap_boundary_v4_39c() {
    type Gen = Box<dyn Fn(usize) -> String>;
    let cases: [(&str, u32, Gen); 3] = [
        (
            "ctor",
            1,
            Box::new(|m: usize| flat_struct_match_src(m, "u8")),
        ),
        (
            "default",
            1,
            Box::new(|m: usize| flat_struct_match_src(m, "u128")),
        ),
        ("or", 2, Box::new(or_tuple_match_src)),
    ];
    for (name, edition, src) in cases {
        let ok = gritc_check(
            &format!("v439c_ok_{name}"),
            &src(999),
            edition,
            4_194_304,
            30,
        );
        assert!(!ok.timed_out, "V4-39c (biên dưới, {name}): quá đồng hồ");
        assert_eq!(
            ok.code,
            Some(0),
            "V4-39c (biên dưới, {name}): độ sâu đúng trần phải xanh: {}",
            ok.out.chars().take(300).collect::<String>()
        );
        let over = gritc_check(
            &format!("v439c_over_{name}"),
            &src(1000),
            edition,
            4_194_304,
            30,
        );
        assert_red_with(&over, "E0305", &format!("V4-39c (biên trên, {name})"));
    }
}

const STD: &str = include_str!("../../../lib/std/src/std.gt");
const STD_ORD: &str = include_str!("../../../lib/std/src/std_ord.gt");
const STD_ORD_INT: &str = include_str!("../../../lib/std/src/std_ord_int.gt");

/// V4-25: `bn_mul_pow2`/`bn_mul_pow10` lặp O(n/31) dù kết quả mod 2^1280 là 0 từ n ≥ 1280 (10^n chia hết cho 2^n). Thông dịch có nhiên liệu: trước sửa `n = 10^10` ⇒ `Limit`;
/// sau sửa ⇒ `Normal` ngay. Biên: n = 1279 vẫn cho bit 1279 (word 39 = 2^31), n = 1280 cho 0.
#[test]
fn bn_mul_pow_with_huge_shift_terminates_and_is_zero_mod_2_1280_fb_v4_25() {
    let main = "ƒ main() → u64 ! ∅ {
  μa ≔ [0u32; 40];
  a[0usize] ← 1u32;
  std::bn_mul_pow2(&!a, 1279usize);
  r1 ≔ a[39usize] as u64;
  a[39usize] ← 0u32;
  a[0usize] ← 7u32;
  std::bn_mul_pow2(&!a, 1280usize);
  μs ≔ 0u64;
  μi ≔ 0usize;
  ⟳ i < 40usize ↓ 40usize - i { s ← s +% (a[i] as u64); i ← i + 1usize; }
  a[0usize] ← 7u32;
  std::bn_mul_pow2(&!a, 10000000000usize);
  i ← 0usize;
  ⟳ i < 40usize ↓ 40usize - i { s ← s +% (a[i] as u64) *% 3u64; i ← i + 1usize; }
  a[0usize] ← 7u32;
  std::bn_mul_pow10(&!a, 10000000000usize);
  i ← 0usize;
  ⟳ i < 40usize ↓ 40usize - i { s ← s +% (a[i] as u64) *% 5u64; i ← i + 1usize; }
  r1 +% s
}
";
    let inputs: Vec<SourceInput> = [
        ("std.gt", STD),
        ("std_ord.gt", STD_ORD),
        ("std_ord_int.gt", STD_ORD_INT),
        ("main.gt", main),
    ]
    .iter()
    .map(|(n, t)| SourceInput {
        name: (*n).to_string(),
        text: (*t).to_string(),
    })
    .collect();
    let mut res = check(&inputs, &Options::default()).expect("đầu vào hợp lệ");
    assert!(res.verdict.allows_output(), "check đỏ");
    let rep = run_main(res.take_gated().expect("sản phẩm"));
    assert!(
        matches!(rep.end, RunEnd::Normal),
        "bn_mul_pow* không kết thúc trong nhiên liệu: {:?}",
        rep.end
    );
    let v = rep.value.expect("giá trị");
    let v = v
        .strip_prefix("Int(")
        .and_then(|i| i.split(',').next())
        .unwrap_or(&v);
    assert_eq!(v, "2147483648");
}

/// V4-32: số dòng tiêu đề LSP không giới hạn ⇒ máy khách (hoặc dòng vô hạn) giữ máy chủ đọc mãi. Gửi 5000 dòng tiêu đề không có dòng trống: máy chủ phải đóng
/// với mã 1 (lỗi khung) trong vài giây; trước sửa nó vẫn chờ (bị giết sau 10 s ⇒ test ĐỎ).
#[test]
fn lsp_header_line_count_is_bounded_fb_v4_32() {
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("lsp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("chạy gritc lsp");
    {
        let w = child.stdin.as_mut().expect("stdin");
        let mut hdr = String::new();
        for i in 0..5000 {
            hdr.push_str(&format!("X-Pad-{i}: 1\r\n"));
        }
        let _ = w.write_all(hdr.as_bytes());
        let _ = w.flush();
    }
    let t0 = std::time::Instant::now();
    let code = loop {
        if let Some(st) = child.try_wait().expect("chờ") {
            break Some(st.code());
        }
        if t0.elapsed() > std::time::Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(
        code,
        Some(Some(1)),
        "máy chủ LSP phải đóng với mã 1 khi quá nhiều dòng tiêu đề (None = vẫn chờ sau 10 s)"
    );
}

/// V4-32 (biên): đúng 64 dòng tiêu đề (63 dòng + dòng trống) vẫn được nhận: yêu cầu `initialize` được trả lời (trần là `>`, không phải `>=`).
#[test]
fn lsp_header_exactly_at_the_line_cap_is_accepted_fb_v4_32() {
    use std::io::Read;
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("lsp")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("chạy gritc lsp");
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    {
        let mut w = child.stdin.take().expect("stdin");
        let mut hdr = format!("Content-Length: {}\r\n", body.len());
        for i in 0..62 {
            hdr.push_str(&format!("X-Pad-{i}: 1\r\n"));
        }
        hdr.push_str("\r\n");
        hdr.push_str(body);
        let _ = w.write_all(hdr.as_bytes());
        // `w` bị thả ở cuối khối ⇒ EOF
    }
    let mut out = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut out)
        .expect("đọc");
    let _ = child.wait();
    assert!(
        out.contains("capabilities"),
        "64 dòng tiêu đề (đúng trần) phải được nhận; đầu ra: {out:?}"
    );
}

/// Hết ngân sách ở TẦNG TRONG: thông báo phải nói chưa kiểm được, không khẳng định thiếu một giá trị (các nhánh này thật ra phủ đủ).
#[cfg(unix)]
#[test]
fn an_exploration_limit_below_the_top_level_is_not_reported_as_a_missing_value() {
    let alt = vec!["()"; 300].join("|");
    let src = format!(
        "ƒ main() → u32 ! ∅ {{\n  x ≔ Option::Some(((), (), ()));\n  ⌥ x {{ Option::Some(({alt}, {alt}, {alt})) ↦ 0u32, Option::None ↦ 1u32 }}\n}}\n"
    );
    let r = gritc_check("limit_msg", &src, 2, 1_572_864, 60);
    assert_red_with(&r, "E0305", "trần dưới tầng ngoài");
    assert!(r.out.contains("vượt giới hạn"), "{}", r.out);
    assert!(!r.out.contains("chưa phủ"), "{}", r.out);
}

/// Ngân sách chỉ đếm NÚT: ma trận rộng và nhiều hàng được nhân bản ở mỗi tầng ⇒ hàng GiB trước khi hết nút (6 000 nhánh × 200 cột abort dưới 1,5 GB).
#[cfg(unix)]
#[test]
fn a_wide_match_matrix_is_bounded_in_memory() {
    let (cols, arms) = (200usize, 6000usize);
    let mut seed = 2u64;
    let mut next = |m: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) % m
    };
    let rows: Vec<String> = (0..arms)
        .map(|_| {
            let mut row = vec!["_"; cols];
            for _ in 0..3 {
                row[next(cols as u64) as usize] = if next(2) == 0 { "true" } else { "false" };
            }
            format!("({}) ↦ 0u32", row.join(","))
        })
        .collect();
    let src = format!(
        "ƒ f(v: ({})) → u32 ! ∅ {{ ⌥ v {{ {} }} }}\nƒ main() ! ∅ {{ }}\n",
        vec!["bool"; cols].join(","),
        rows.join(",")
    );
    let r = gritc_check("wide_matrix", &src, 2, 1_572_864, 60);
    assert_red_with(&r, "E0305", "ma trận rộng");
}

/// FB-QUAD-1: mỗi phép gán duyệt lại mọi định nghĩa làm `check` bậc hai theo số câu (8.000 câu mất hơn 60 s ở release).
#[cfg(unix)]
#[test]
fn a_function_with_thousands_of_statements_is_checked_quickly_fb_quad_1() {
    let stmts: String = (0..8000).map(|i| format!("a{i} ≔ x;\n")).collect();
    let src = format!("ƒ f(x: u64) ! ∅ {{\n{stmts}}}\nƒ main() ! ∅ {{ }}\n");
    let r = gritc_check("quad1", &src, 2, 4_194_304, 30);
    assert!(!r.timed_out, "quá đồng hồ");
    assert_eq!(
        r.code,
        Some(0),
        "{}",
        r.out.chars().take(300).collect::<String>()
    );
}
