//! Đột biến sống sót của `gt-oblig/src/analysis.rs`: mỗi tệp trong `mutant_gaps/` là một chương trình rút gọn mà bản đột biến phán khác bản gốc.
//! Dòng đầu `// codes:` là đúng tập mã (lỗi và note) mà `gritc check` phải in. Ca `bat_bien_vong_lap_cong_don` là ca an toàn:
//! đột biến `same(a, b) && …` thành `||` làm mất cả hai kiểm tra tràn trong khi chương trình abort lúc chạy.
use std::path::Path;
use std::process::Command;

#[test]
fn surviving_mutants_of_the_analysis_change_a_verdict() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mutant_gaps");
    let mut seen = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let want = text.lines().next().unwrap().strip_prefix("// codes:");
        let mut want: Vec<&str> = want
            .expect("thiếu `// codes:`")
            .split_whitespace()
            .collect();
        want.sort_unstable();
        let out = Command::new(env!("CARGO_BIN_EXE_gritc"))
            .arg("check")
            .arg(&path)
            .arg("--edition=2")
            .env("GRIT_NOTES", "1")
            .output()
            .unwrap();
        let all = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        let mut got: Vec<&str> = all
            .lines()
            .filter_map(|l| l.strip_prefix("error[").or_else(|| l.strip_prefix("note[")))
            .filter_map(|l| l.split(']').next())
            .collect();
        got.sort_unstable();
        assert_eq!(got, want, "{}\n{all}", path.display());
        // `gritc` sập không in mã nào: tệp kỳ vọng rỗng phải phân biệt được với sập
        let exit = i32::from(want.iter().any(|c| c.starts_with('E')));
        assert_eq!(out.status.code(), Some(exit), "{}\n{all}", path.display());
        seen += 1;
    }
    assert_eq!(seen, 7);
}
