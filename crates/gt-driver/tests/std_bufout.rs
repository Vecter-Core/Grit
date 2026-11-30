//! Kiểm kê GĐ1 (ROADMAP 1.2, 2026-11-30): bộ ghi đệm opt-in `Vec<u8>::flush_to(&Cap<Out>)` của std (stdout của gt-rt VẪN không đệm, Q75).
//! 24 chương trình sinh ngẫu nhiên (hạt giống cố định): dãy `push_u64`/`push_i64`/`push_str`/`push` + `flush_to` ở điểm ngẫu nhiên (có lúc
//! không flush giữa chừng, có lúc flush bộ đệm rỗng), so stdout của exe LLVM (dev và release-o2) với mô hình Rust độc lập TỪNG BYTE; thêm ca
//! "byte chưa flush KHÔNG được ghi" (đúng như hợp đồng: không tự ghi khi kết thúc).
#![cfg(feature = "llvm")]
use std::path::Path;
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

fn run_stdout(main: &str, profile: &str, tag: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let d = std::env::temp_dir().join(format!("gt-bufout-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tạo thư mục tạm");
    for f in ["std.gt", "std_ord.gt", "std_ord_int.gt"] {
        std::fs::copy(root.join("lib/std/src").join(f), d.join(f)).expect("chép std");
    }
    std::fs::write(d.join("main.gt"), main).expect("ghi");
    let exe = d.join("prog.exe");
    let o = Command::new(env!("CARGO_BIN_EXE_gritc"))
        .args(["build", &format!("--profile={profile}"), "-o"])
        .arg(&exe)
        .arg(&d)
        .output()
        .expect("chạy gritc");
    assert_eq!(
        o.status.code(),
        Some(0),
        "{profile}: {}\n{}\n{main}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    let r = Command::new(&exe).output().expect("chạy exe");
    assert_eq!(r.status.code(), Some(0), "{profile}: exe thoát lạ\n{main}");
    let _ = std::fs::remove_dir_all(&d);
    r.stdout
}

#[test]
fn buffered_writer_output_matches_the_model_byte_for_byte() {
    let mut rng = Rng(0xB0F0_0E70);
    for case in 0..24 {
        let mut body = String::from(
            "ƒ main() → u32 ! {io, mem} {\n  o ≔ root_out();\n  a ≔ Arena::new();\n  μb ≔ Vec::new(&a);\n",
        );
        let (mut model, mut pending): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
        for _ in 0..(5 + rng.below(30)) {
            match rng.below(6) {
                0 => {
                    let v = rng.next() >> rng.below(64);
                    body.push_str(&format!("  b.push_u64({v}u64);\n"));
                    pending.extend_from_slice(v.to_string().as_bytes());
                }
                1 => {
                    let v = (rng.next() as i64) >> rng.below(63);
                    let lit = if v == i64::MIN {
                        "0i64 - 9223372036854775807i64 - 1i64".to_string()
                    } else if v < 0 {
                        format!("0i64 - {}i64", -v)
                    } else {
                        format!("{v}i64")
                    };
                    body.push_str(&format!("  b.push_i64({lit});\n"));
                    pending.extend_from_slice(v.to_string().as_bytes());
                }
                2 => {
                    let s = ["", "x", "hé ", "\\n", "ab,c"][rng.below(5) as usize];
                    body.push_str(&format!("  b.push_str(\"{s}\");\n"));
                    pending.extend_from_slice(s.replace("\\n", "\n").as_bytes());
                }
                3 => {
                    let c = [10u8, 32, 65, 0xC3][rng.below(4) as usize];
                    // 0xC3 đứng riêng KHÔNG phải UTF-8: bộ ghi byte phải chép nguyên văn
                    body.push_str(&format!("  b.push({c}u8);\n"));
                    pending.push(c);
                }
                _ => {
                    body.push_str("  b.flush_to(&o);\n");
                    model.append(&mut pending);
                }
            }
        }
        // ca cuối: phần còn lại CHỈ được ghi nếu chương trình gọi flush_to (nửa số ca bỏ để kiểm "không tự ghi")
        if rng.below(2) == 0 {
            body.push_str("  b.flush_to(&o);\n");
            model.append(&mut pending);
        }
        body.push_str("  0\n}\n");
        for profile in ["dev", "release-o2"] {
            let got = run_stdout(&body, profile, &format!("{case}-{profile}"));
            assert_eq!(got, model, "ca {case} {profile}:\n{body}");
        }
    }
}
