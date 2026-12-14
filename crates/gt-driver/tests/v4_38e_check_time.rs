//! V4-38e bước 1 (ADR §24.4): front-end KHÔNG được bậc 2 theo số toán hạng. `gritc check` (chỉ front-end, không LLVM) trên literal LIỆT KÊ 65 536 phần tử
//! (`seq_operands` → `stabilize` → `is_read_only` lặp trên phần `later` ⇒ n²/2 trước khi sửa: 18 s đo ở bản debug) và trên literal mảng nhiều toán hạng
//! KHÔNG phải hằng (biến chỉ-đọc) phải xong ≤ 2 s (bản debug; biên an toàn ×9 so với số đo cũ; sau sửa là tuyến tính).
//! Đồng hồ thật + `kill` khi quá 30 s (không treo cổng). Chỉ Unix không cần: không dùng `ulimit`.
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn check_secs(tag: &str, src: &str) -> (Option<i32>, f64, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("v4_38e")
        .join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tạo thư mục");
    let p = dir.join("main.gt");
    std::fs::write(&p, src).expect("ghi");
    let mut child = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("check")
        .arg(&p)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("chạy gritc");
    let t0 = Instant::now();
    loop {
        if let Some(st) = child.try_wait().expect("chờ") {
            return (st.code(), t0.elapsed().as_secs_f64(), String::new());
        }
        if t0.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            let _ = child.wait();
            return (None, t0.elapsed().as_secs_f64(), "quá 30 s".to_string());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

const LIMIT_SECS: f64 = 2.0;

/// `■ T: [u8; 65536] ≔ [1u8, 2u8, …]` — mọi phần tử là literal.
#[test]
fn check_static_list_65536_is_linear_v4_38e() {
    let n = 65536u64;
    let list = (0..n)
        .map(|i| format!("{}u8", i % 251 + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "■ T: [u8; {n}] ≔ [{list}];\nƒ main() → u64 ! ∅ {{\n  (T[0] as u64) + (T[{l}] as u64)\n}}\n",
        l = n - 1
    );
    let (code, secs, why) = check_secs("static_list_65536", &src);
    println!("MEAS static_list_65536 check {secs:.2}s");
    assert_eq!(code, Some(0), "check phải exit 0 {why}");
    assert!(secs <= LIMIT_SECS, "{secs:.2} s > {LIMIT_SECS} s (bậc 2?)");
}

/// literal mảng 32 768 toán hạng là PHÉP ĐỌC biến cục bộ (không phải hằng): đường `stabilize` với `later` toàn chỗ chỉ-đọc.
#[test]
fn check_array_of_places_32768_is_linear_v4_38e() {
    let n = 32768u64;
    let list = vec!["x"; n as usize].join(", ");
    let src = format!(
        "ƒ main() → u64 ! ∅ {{\n  x ≔ 3u8;\n  a ≔ [{list}];\n  (a[0] as u64) + (a[{l}] as u64)\n}}\n",
        l = n - 1
    );
    let (code, secs, why) = check_secs("array_places_32768", &src);
    println!("MEAS array_places_32768 check {secs:.2}s");
    assert_eq!(code, Some(0), "check phải exit 0 {why}");
    assert!(secs <= LIMIT_SECS, "{secs:.2} s > {LIMIT_SECS} s (bậc 2?)");
}
