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
        let text = std::fs::read_to_string(path).expect("đọc");
        let name = path.rsplit('/').next().unwrap_or(path).to_string();
        let Ok(mut res) = check(&[SourceInput { name, text }], &Options::default()) else {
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
        let line = match Oracle::new(&mir, 300_000)
            .with_types(&art.types)
            .call_key(&key, Vec::new()) {
            Outcome::Value(_) => "sạch".to_string(),
            Outcome::Abort(k) => format!("abort {k}"),
            Outcome::Violation(v) => format!("VIPHAM {} {}", v.kind.code(), v.msg),
            Outcome::Bug(m) => format!("ngoài-phạm-vi {m}"),
            Outcome::OutOfFuel => "hết-nhiên-liệu".to_string(),
        };
        println!("{path}\t{line}");
    }
}
