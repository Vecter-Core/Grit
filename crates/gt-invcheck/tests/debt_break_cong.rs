//! Mã sản phẩm của bộ kiểm không được đọc `GT_BREAK_CONG` (lỗi cố ý để đối chứng bộ đo chỉ thuộc test/ví dụ nghiên cứu).
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_invcheck::{Options, check_body, cong};
use gt_oblig::ir::Term;

#[test]
fn environment_cannot_break_the_congruence_check() {
    if std::env::var_os("GT_BREAK_CONG").is_none() {
        // chạy lại chính test này trong tiến trình con có biến môi trường
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "environment_cannot_break_the_congruence_check"])
            .env("GT_BREAK_CONG", "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && text.contains("1 passed"), "{text}");
    }
    // x = 2 khi vào vòng nên `x ≡ 0 (mod 3)` sai; bản cố ý hỏng chỉ loại số dư 1 rồi nhận nó
    let src = "ƒ f() → i32 ! ∅ { μx ≔ 2; μi ≔ 0u8; ⟳ i < 1u8 { i ← i + 1u8; } x }";
    let (_, mir) = common::mir(src);
    let b = mir.body("main::f").unwrap();
    let cands = vec![vec![cong(Term::Var(1), 3, 0)]; b.blocks.len()];
    let opts = Options {
        int_cuts: true,
        ..Options::default()
    };
    let out = check_body(b, &cands, &opts);
    assert!(out.gave_up.is_none());
    assert_eq!(out.kept, 0, "ứng viên đồng dư sai được giữ");
}
