//! Golden GLIR toàn corpus (GLIR_DIEU_KIEN_I §5 mục 1; ROADMAP 0d #13): với MỌI `tests/pass/*.gt` qua cổng, hạ MIR→GLIR (`gt_glirgen::lower_module`),
//! in (`gt_glir::print`) và khoá TỪNG BYTE bằng SHA-256 vào `tests/golden_glir/manifest.txt` (một dòng/tệp: tên, số byte, số hàm hạ được, số instance KHÔNG
//! hạ được, sha256 của văn bản in). Khác đi một byte ⇒ ĐỎ, kể cả khi hành vi chạy vẫn đúng: người đổi bộ hạ phải CHỦ ĐỘNG tái sinh golden
//! (`GT_GLIR_GOLDEN_UPDATE=1`) và xem diff của manifest trong commit. Thêm: hạ hai lần cho cùng văn bản (tính xác định), module hạ được phải qua verifier,
//! và văn bản in phải đọc lại được rồi in lại y hệt (in-đọc-in ổn định). Tệp không qua cổng: dòng `—` (khoá cả việc đó).
use gt_driver::{Options, check, sha256::sha256_hex};
use gt_resolve::SourceInput;

mod support;

fn manifest_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_glir/manifest.txt")
}

#[test]
fn glir_of_every_corpus_program_is_locked_byte_for_byte() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/pass");
    let mut files: Vec<_> = std::fs::read_dir(&root)
        .expect("tests/pass")
        .map(|e| e.expect("mục").path())
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        .collect();
    files.sort();
    let mut lines: Vec<String> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    let (mut with_glir, mut funcs_total, mut bad_total) = (0usize, 0usize, 0usize);
    for p in &files {
        let name = p.file_name().expect("tên").to_string_lossy().into_owned();
        let src = std::fs::read_to_string(p).expect("đọc");
        let Ok(res) = check(
            &[SourceInput {
                name: "main.gt".to_string(),
                text: src,
            }],
            &Options::default(),
        ) else {
            lines.push(format!("{name}\t—\tcheck lỗi"));
            continue;
        };
        let Some(art) = res.open_gate() else {
            lines.push(format!("{name}\t—\tcổng đóng"));
            continue;
        };
        let mir = support::glir_input_mir(art);
        let lo = gt_glirgen::lower_module(&art.types, &mir);
        let text = gt_glir::print(&lo.module);
        if text != gt_glir::print(&gt_glirgen::lower_module(&art.types, &mir).module) {
            problems.push(format!("{name}: hạ hai lần cho văn bản khác nhau"));
        }
        let errs = gt_glir::verify(&lo.module);
        if !errs.is_empty() {
            problems.push(format!("{name}: module GLIR không qua verifier: {errs:?}"));
        }
        match gt_glir::parse(&text) {
            Ok(m) if gt_glir::print(&m) == text => {}
            Ok(_) => problems.push(format!("{name}: in-đọc-in không ổn định")),
            Err(e) => problems.push(format!("{name}: văn bản GLIR không đọc lại được: {e}")),
        }
        if !lo.module.funcs.is_empty() {
            with_glir += 1;
        }
        funcs_total += lo.module.funcs.len();
        bad_total += lo.bad.len();
        lines.push(format!(
            "{name}\t{}\t{}\t{}\t{}",
            text.len(),
            lo.module.funcs.len(),
            lo.bad.len(),
            sha256_hex(text.as_bytes())
        ));
    }
    let got = lines.join("\n") + "\n";
    println!(
        "golden GLIR: {} tệp; {with_glir} có hàm GLIR; {funcs_total} hàm; {bad_total} instance không hạ được",
        files.len()
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if std::env::var_os("GT_GLIR_GOLDEN_UPDATE").is_some() {
        std::fs::create_dir_all(manifest_path().parent().expect("cha")).expect("thư mục");
        std::fs::write(manifest_path(), &got).expect("ghi manifest");
        return;
    }
    let want = std::fs::read_to_string(manifest_path()).unwrap_or_default();
    if want != got {
        let w: Vec<&str> = want.lines().collect();
        let g: Vec<&str> = got.lines().collect();
        let diff: Vec<String> = (0..w.len().max(g.len()))
            .filter(|&i| w.get(i) != g.get(i))
            .take(20)
            .map(|i| {
                format!(
                    "  dòng {}: golden `{:?}` ≠ hiện tại `{:?}`",
                    i + 1,
                    w.get(i),
                    g.get(i)
                )
            })
            .collect();
        panic!(
            "golden GLIR lệch (golden {} dòng, hiện tại {} dòng); tái sinh có chủ ý bằng GT_GLIR_GOLDEN_UPDATE=1 rồi xem diff manifest:\n{}",
            w.len(),
            g.len(),
            diff.join("\n")
        );
    }
}
