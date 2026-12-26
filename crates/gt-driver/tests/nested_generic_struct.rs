//! FB-BIGTY-1: chuỗi generic không đệ quy với `▢ P<T> { a: T, b: T }` làm kiểu lớn gấp đôi mỗi tầng trong khi cây kiểu (đối số) chỉ tăng một nút.
//! `check` xanh, còn `build` treo: bộ quét Secret bung mọi trường (2^tầng) và IR văn bản in lặp struct vô danh (IR Guard và băm chứng thực đọc nó).
#![cfg(feature = "llvm")]
#[path = "support/test_dir.rs"]
mod test_dir;
use test_dir::TestDir;

use gt_driver::native::build_exe_profile;
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use std::time::{Duration, Instant};

fn chain(n: u32) -> String {
    let mut s = String::from("▢ P<T> { a: T, b: T }\n⊐<T: Copy> Copy for P<T> { }\n");
    for i in 0..n {
        s.push_str(&format!(
            "ƒ f{i}<T: Copy>(x: T) ! ∅ {{ f{}(P {{ a: x, b: x }}); }}\n",
            i + 1
        ));
    }
    s.push_str(&format!(
        "ƒ f{n}<T: Copy>(x: T) ! ∅ {{ }}\nƒ main() ! ∅ {{ f0(1u32); }}\n"
    ));
    s
}

fn build(n: u32) -> Result<(), String> {
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text: chain(n),
    }];
    let mut res = check(&inputs, &Options::default()).expect("check");
    assert!(res.verdict.allows_output(), "{:?}", res.report);
    let dir = TestDir::new("gt-ngs");
    let exe = dir.join("p.exe");
    let art = res.open_gate().expect("cổng");
    let att = attestation(&res, &mir_dump(art));
    build_exe_profile(art, &exe, true, &att, gt_codegen_llvm::Opt::Dev)
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn a_doubling_generic_struct_chain_builds_quickly() {
    let start = Instant::now();
    build(26).expect("dựng");
    // trước khi sửa: hàng chục phút và nhiều GB
    assert!(
        start.elapsed() < Duration::from_secs(120),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_doubling_generic_struct_chain_past_the_object_limit_is_refused_quickly() {
    let start = Instant::now();
    let e = build(31).expect_err("đối tượng 2^31 ô u32 phải bị từ chối");
    assert!(e.contains("kiểu quá lớn"), "{e}");
    assert!(
        start.elapsed() < Duration::from_secs(120),
        "{:?}",
        start.elapsed()
    );
}
