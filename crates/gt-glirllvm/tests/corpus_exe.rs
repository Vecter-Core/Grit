//! ADR-P2-02 điều kiện (i), mức chứng minh đo được (quyết định Opus B 2026-11-30): với MỌI mẫu `tests/pass` mà `main` hạ được sang GLIR,
//! dựng HAI exe từ CÙNG sản phẩm qua cổng — MIR→LLVM (gt-codegen-llvm, hồ sơ dev) và MIR→GLIR→LLVM (gt-glirllvm) — chạy và đòi CÙNG kết thúc
//! (bình thường + giá trị `main` / abort cùng loại); đối chiếu thêm thông dịch GLIR (ba đường). Module GLIR→LLVM phải qua IR Guard đầy đủ
//! (`gt_guard::check_module`) và chốt (d)-tương đương (`check_abort_cover`). Đo (in bằng `--nocapture`, KHÔNG khẳng định): số hàm có IR TRÙNG
//! sau chuẩn hoá giữa hai đường.
mod support;
use gt_driver::{Options, check};
use gt_resolve::SourceInput;
use support::{Built, build_both, glir_interp, normalized_functions, run, same};

#[test]
fn corpus_programs_behave_the_same_through_glir_and_directly() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pass");
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .expect("tests/pass")
        .map(|e| e.expect("mục").path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        // chẩn đoán: GT_GLIRLLVM_ONLY=<chuỗi con của tên tệp> (ngưỡng độ phủ khi đó không áp)
        .filter(|p| match std::env::var("GT_GLIRLLVM_ONLY") {
            Ok(f) => p.to_string_lossy().contains(&f),
            Err(_) => true,
        })
        .collect();
    files.sort();
    let dir = std::env::temp_dir().join(format!("gt-glirllvm-corpus-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("thư mục tạm");
    let (mut compared, mut aborts, mut interp_eq) = (0usize, 0usize, 0usize);
    let (mut fns_both, mut fns_equal) = (0usize, 0usize);
    let mut skipped: std::collections::BTreeMap<String, usize> = Default::default();
    let mut bad: Vec<String> = Vec::new();
    for (k, p) in files.iter().enumerate() {
        if std::env::var_os("GT_GLIRLLVM_TRACE").is_some() {
            eprintln!("[{k}] {}", p.display());
        }
        let src = std::fs::read_to_string(p).expect("đọc");
        let Ok(res) = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                text: src,
            }],
            &Options::default(),
        ) else {
            *skipped.entry("check lỗi".into()).or_default() += 1;
            continue;
        };
        let Some(art) = res.open_gate() else {
            *skipped.entry("cổng đóng".into()).or_default() += 1;
            continue;
        };
        let stem = format!("c{k}");
        let both = match build_both(&res, art, &dir, &stem) {
            Built::Ok(b) => b,
            Built::Skip(why) => {
                let key: String = why.chars().take(60).collect();
                *skipped.entry(key).or_default() += 1;
                continue;
            }
            Built::Bad(e) => {
                bad.push(format!("{}: {e}", p.display()));
                continue;
            }
        };
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        if !both.guard.is_empty() {
            bad.push(format!(
                "{name:?}: Guard/chốt (d) từ chối IR GLIR→LLVM: {:?}",
                both.guard
            ));
        }
        let d = run(&dir, &stem, "d");
        let g = run(&dir, &stem, "g");
        if !same(&d, &g) {
            bad.push(format!("{name:?}: trực tiếp {d:?} ≠ qua GLIR {g:?}"));
            continue;
        }
        compared += 1;
        if matches!(d.end, gt_driver::RunEnd::Aborted(_)) {
            aborts += 1;
        }
        let signed = gt_driver::runner::find_main(&art.obl.bodies)
            .ok()
            .and_then(|b| match b.return_ty() {
                gt_types::Ty::Int(it) => Some(it.signed()),
                gt_types::Ty::Bool => Some(false),
                _ => None,
            });
        if let Some(i) = glir_interp(&both, signed) {
            if same(&i, &g) {
                interp_eq += 1;
            } else {
                bad.push(format!(
                    "{name:?}: thông dịch GLIR {i:?} ≠ exe qua GLIR {g:?}"
                ));
            }
        }
        let a = normalized_functions(&both.direct_ir);
        let b = normalized_functions(&both.glir_ir);
        for s in both.syms.values() {
            if let (Some(x), Some(y)) = (a.get(s), b.get(s)) {
                fns_both += 1;
                if x == y {
                    fns_equal += 1;
                } else if std::env::var("GT_GLIRLLVM_SHOW").is_ok_and(|v| v == *s || v == "*") {
                    eprintln!("== trực tiếp {s}\n{x}\n== qua GLIR {s}\n{y}");
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    println!(
        "GLIR→LLVM corpus: {} tệp; so được {compared} (abort {aborts}); thông dịch GLIR ≡ exe {interp_eq}; bỏ qua {skipped:?}",
        files.len()
    );
    println!("IR trùng sau chuẩn hoá: {fns_equal}/{fns_both} hàm có ở cả hai đường");
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi:\n{}",
        bad.len(),
        bad.join("\n")
    );
    // độ phủ chỉ được tăng (ngưỡng = số đo 2026-11-30: 67 chương trình, nâng dần)
    if std::env::var_os("GT_GLIRLLVM_ONLY").is_none() {
        assert!(compared >= 67, "độ phủ giảm: {compared} chương trình");
    }
}
