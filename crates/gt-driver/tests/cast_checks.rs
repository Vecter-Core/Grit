//! Kiểm tra `cast_lossy` ở biên trên CẢ hai backend. Đột biến từng sống sót: bỏ kiểm `char` → số 16 bit (M5), bỏ kiểm
//! `char` → số ở thông dịch, nới trần `u64`/`i64` → `f64` bỏ hẳn kiểm đó ở LLVM,
//! hoặc so sánh mất dấu ở LLVM khi ép giữa hai kiểu cùng bề rộng (`-1i64 as u64` chạy tiếp).
use std::process::Command;

fn run(name: &str, src: &str, backend: &str) -> (Option<i32>, String) {
    let dir = std::env::temp_dir().join(format!("gt-cast-{}-{name}-{backend}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("chuong_trinh.gt");
    std::fs::write(&file, src).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .arg("run")
        .arg(&file)
        .arg(format!("--backend={backend}"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code(), all)
}

#[test]
fn lossy_casts_abort_and_exact_ones_do_not_on_both_backends() {
    let cases = [
        ("char_u16", "char", "'😀'", "u16", true),
        ("char_i16", "char", "'😀'", "i16", true),
        ("char_i8", "char", "'é'", "i8", true),
        ("char_u8", "char", "'é'", "u8", false),
        ("u64_tren_tran", "u64", "9007199254740993u64", "f64", true),
        ("u64_dung_tran", "u64", "9007199254740992u64", "f64", false),
        ("i64_tren_tran", "i64", "9007199254740993i64", "f64", true),
        (
            "i64_duoi_tran",
            "i64",
            "0i64 - 9007199254740993i64",
            "f64",
            true,
        ),
        (
            "i64_dung_san",
            "i64",
            "0i64 - 9007199254740992i64",
            "f64",
            false,
        ),
        ("i64_am_u64", "i64", "0i64 - 1i64", "u64", true),
        ("u64_lon_i64", "u64", "18446744073709551615u64", "i64", true),
        ("u32_lon_i32", "u32", "3000000000u32", "i32", true),
        ("i32_am_u32", "i32", "0i32 - 1i32", "u32", true),
        ("i32_am_u64", "i32", "0i32 - 1i32", "u64", true),
        ("i128_am_u128", "i128", "0i128 - 1i128", "u128", true),
        ("i64_vua_u8", "i64", "200i64", "u8", false),
    ];
    for (name, from, value, to, lossy) in cases {
        let src = format!(
            "ƒ id(x: {from}) → {from} ! ∅ {{ x }}\nƒ main() ! ∅ {{ y ≔ id({value}) as {to}; }}\n"
        );
        for backend in ["interpreter", "llvm"] {
            // CI `linux-nollvm` dựng gritc không có backend này
            if backend == "llvm" && !cfg!(feature = "llvm") {
                continue;
            }
            let (code, out) = run(name, &src, backend);
            let want = if lossy { Some(70) } else { Some(0) };
            assert_eq!(code, want, "{name} {backend}\n{out}");
            assert_eq!(out.contains("cast_lossy"), lossy, "{name} {backend}\n{out}");
        }
    }
}
