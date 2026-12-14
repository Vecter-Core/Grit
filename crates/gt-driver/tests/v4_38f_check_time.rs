//! V4-38f bước 4 (ADR §27.1(2)(a), §27.4(4)): front-end KHÔNG được bậc 2 theo số phần tử của literal liệt kê TUPLE/STRUCT. `gritc check` (chỉ front-end, không LLVM)
//! trên `■ [(u32,u32); N]` / `■ [P{a,b}; N]` (mỗi phần tử là một local tạm trong thân MIR ⇒ move path/dataflow/borrowck) ở N = 16 384 phải xong ≤ 6 s (bản debug).
//! Trước sửa (E1, HEAD `95ea3f8`): 32,4 s tuple / 32,8 s struct (gấp đôi N ⇒ ×4, `MovePaths::subtree`/`find` quét toàn bộ nút; `BitSet::iter` quét toàn bộ bit).
//! Đồng hồ thật + `kill` khi quá 60 s (không treo cổng).
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn check_secs(tag: &str, src: &str) -> (Option<i32>, f64, String) {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("v4_38f_ct")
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
        if t0.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            let _ = child.wait();
            return (None, t0.elapsed().as_secs_f64(), "quá 60 s".to_string());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

const LIMIT_SECS: f64 = 6.0;
const N: usize = 16384;

#[test]
fn check_static_tuple_list_is_not_quadratic_v4_38f() {
    let list = (0..N)
        .map(|i| format!("({}u32, {}u32)", i % 200, (i + 1) % 200))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "■ T: [(u32, u32); {N}] ≔ [{list}];\nƒ main() → u64 ! ∅ {{ (T[5usize].0 as u64) + (T[{l}usize].1 as u64) }}\n",
        l = N - 1
    );
    let (code, secs, why) = check_secs("tuple_16384", &src);
    println!("MEAS tuple_16384 check {secs:.2}s");
    assert_eq!(code, Some(0), "check phải exit 0 {why}");
    assert!(secs <= LIMIT_SECS, "{secs:.2} s > {LIMIT_SECS} s (bậc 2?)");
}

#[test]
fn check_static_struct_list_is_not_quadratic_v4_38f() {
    let list = (0..N)
        .map(|i| format!("P {{ a: {}u32, b: {}u32 }}", i % 200, (i + 1) % 200))
        .collect::<Vec<_>>()
        .join(", ");
    let src = format!(
        "▢ P {{ a: u32, b: u32 }}\n⊐ Copy for P {{ }}\n■ T: [P; {N}] ≔ [{list}];\nƒ main() → u64 ! ∅ {{ (T[5usize].a as u64) + (T[{l}usize].b as u64) }}\n",
        l = N - 1
    );
    let (code, secs, why) = check_secs("struct_16384", &src);
    println!("MEAS struct_16384 check {secs:.2}s");
    assert_eq!(code, Some(0), "check phải exit 0 {why}");
    assert!(secs <= LIMIT_SECS, "{secs:.2} s > {LIMIT_SECS} s (bậc 2?)");
}
