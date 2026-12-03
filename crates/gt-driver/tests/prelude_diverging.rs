//! ADR-P2-13 S2 (báo cáo): `gt-glirgen` (`body.rs`, nhánh `target: None` của lời gọi tới hàm KHÔNG thân MIR) và thông dịch MIR chỉ biết hai hàm
//! prelude phân kỳ không thân: `core::abort` và `core::exit`; mọi hàm không thân khác rơi vào `Unsupported("Call không trở về")` (fail-closed ở
//! glirgen) hoặc `Bug` (thông dịch MIR). Test này CANH tập đó: thêm hàm thứ ba `◈ ƒ … → !` vào `lib/core/prelude.gt` mà chưa xử lý ở glirgen
//! (nhánh `if !key.ends_with("core::abort")`, hiện là chốt duy nhất của mutant sống `if false` trong `docs/MUT_GLIR_EXIT.jsonl`) và thông dịch
//! MIR thì test ĐỎ — người thêm phải xử lý cả hai chỗ, thêm mẫu `tests/pass` cho hàm mới rồi mới sửa danh sách dưới đây.

/// các hàm `◈` (không thân) có kiểu trả về `!` trong `core`, đã được xử lý ở glirgen + thông dịch MIR
const HANDLED: &[&str] = &["abort", "exit"];

#[test]
fn the_set_of_bodyless_diverging_prelude_functions_is_the_handled_set() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join("lib/core/prelude.gt")).expect("đọc prelude");
    let mut found: Vec<String> = Vec::new();
    for line in text.lines() {
        let l = line.trim_start();
        let Some(rest) = l.strip_prefix("◈ ƒ ") else {
            continue;
        };
        let Some((name, after)) = rest.split_once('(') else {
            continue;
        };
        // kiểu trả về nằm sau `)` khớp đầu tiên của danh sách tham số (tham số không chứa `)` ở prelude; nếu có, `→ !` vẫn đứng sau `)` cuối)
        let ret = after.rsplit_once(')').map_or("", |(_, r)| r.trim_start());
        if ret.starts_with("→ !") && !ret.starts_with("→ !=") {
            found.push(name.trim().to_string());
        }
    }
    found.sort();
    let mut want: Vec<String> = HANDLED.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(
        found, want,
        "tập hàm prelude `◈ ƒ … → !` đã đổi: xử lý hàm mới trong crates/gt-glirgen/src/body.rs (nhánh `target: None`) và crates/gt-mir/src/interp.rs, \
         thêm mẫu tests/pass, rồi mới sửa HANDLED"
    );
}
