//! Chạy bộ soát động của borrowck (ADR-024, `gt-borrowck/tests/support/oracle.rs`) trên chương trình ĐƯỢC NHẬN đã qua cả pipeline thật.
#[path = "../../gt-borrowck/tests/support/oracle.rs"]
mod oracle;
use gt_driver::pipeline::{Options, check};
use gt_resolve::SourceInput;
use oracle::{Oracle, Outcome};

#[test]
fn accepted_programs_run_clean_under_the_borrow_monitor() {
    let Ok(list) = std::env::var("GT_MONITOR_FILES") else {
        return;
    };
    for path in std::fs::read_to_string(list).expect("danh sách").lines() {
        // thư mục: một gói, mọi tệp `.gt` trong đó là một đầu vào
        let p = std::path::Path::new(path);
        let mut files = vec![p.to_path_buf()];
        if p.is_dir() {
            files = std::fs::read_dir(p)
                .expect("thư mục")
                .map(|e| e.expect("e").path())
                .filter(|f| f.extension().is_some_and(|x| x == "gt"))
                .collect();
            files.sort();
        }
        let inputs: Vec<SourceInput> = files
            .iter()
            .map(|f| SourceInput {
                name: {
                    // như corpus_e2e: tên bắt đầu bằng chữ số không làm tên module được
                    let n = f.file_name().expect("tên").to_string_lossy().to_string();
                    if n.starts_with(|c: char| c.is_ascii_digit()) {
                        format!("m_{n}")
                    } else {
                        n
                    }
                },
                text: std::fs::read_to_string(f).expect("đọc"),
            })
            .collect();
        // edition mặc định trước; không qua thì thử edition 2
        let ed2 = Options {
            edition: 2,
            ..Options::default()
        };
        let checked = [Options::default(), ed2]
            .iter()
            .filter_map(|o| check(&inputs, o).ok())
            .find(|r| r.open_gate().is_some());
        let Some(mut res) = checked else {
            println!("{path}\tbị-từ-chối");
            continue;
        };
        let Some(art) = res.take_gated() else {
            continue;
        };
        let mut mir = art.mir;
        mir.bodies = art.obl.bodies;
        let Some(main) = mir.bodies.iter().find(|b| b.key.ends_with("::main")) else {
            continue;
        };
        if main.arg_count != 0 {
            println!("{path}\tbỏ-qua main có tham số");
            continue;
        }
        let key = main.key.clone();
        let line = match Oracle::new(&mir, 100_000)
            .with_types(&art.types)
            .call_key(&key, Vec::new())
        {
            Outcome::Value(v) => format!("sạch {v:?}"),
            Outcome::Abort(k) => format!("abort {k}"),
            Outcome::Violation(v) => format!("VIPHAM {} {}", v.kind.code(), v.msg),
            Outcome::Bug(m) => format!("ngoài-phạm-vi {m}"),
            Outcome::OutOfFuel => "hết-nhiên-liệu".to_string(),
        };
        println!("{path}\t{line}");
    }
}
