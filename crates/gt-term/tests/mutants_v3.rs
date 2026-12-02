//! Kiểm kê V3 (đột biến tự động `tools/mut.py`, sổ `docs/MUT_GT_TERM_V3*.jsonl`): V3-12b — đệ quy QUA THÂN `⊳`/`⊲` qua phương thức trait.
//! Mã `E0703` đơn thuần không đủ phân biệt (pass biến thể cũng báo E0703 cho phương thức trait), nên các ca dưới đây khẳng định THÔNG ĐIỆP
//! "thân hợp đồng" của `const_cycles` đặt đúng trên hàm sở hữu hợp đồng — giết đột biến bỏ/thêm cạnh hợp đồng ở nhánh phương thức trait.
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
use gt_oblig::driver::build_prog_info;
use gt_oblig::prover::ZoneProver;
use gt_term::check_termination;

fn messages(src: &str) -> Vec<String> {
    let (t, m) = common::mir(src);
    assert!(
        m.report.diagnostics.is_empty(),
        "{:?}\n{src}",
        common::mir_codes(&m)
    );
    let info = build_prog_info(&t, &m);
    let o = check_termination(&t, &m, &info, &mut ZoneProver::new(24));
    o.report
        .diagnostics
        .iter()
        .map(|d| d.message.clone())
        .collect()
}

fn via_contract(src: &str) -> Vec<String> {
    messages(src)
        .into_iter()
        .filter(|m| m.contains("thân hợp đồng"))
        .collect()
}

const MAIN: &str = "ƒ main() → u32 ! ∅ { x ≔ X { }; ⎇ boom(&x, 1u64) { 1u32 } ⇝ { 0u32 } }\n";

/// phương thức trait CỤ THỂ gọi trong `⊳` (đường `resolve_trait_method`) quay lại hàm sở hữu ⇒ đúng một lỗi "thân hợp đồng" trên `boom`
#[test]
fn contract_trait_call_resolved_cycle_names_the_owner() {
    let src = format!(
        "⊏ A {{ ƒ a(&self, n: u64) → bool ! ∅; }}\n▢ X {{ }}\n⊐ A for X {{ ƒ a(&self, n: u64) → bool ! ∅ {{ boom(&X {{ }}, n) }} }}\nƒ boom(x: &X, n: u64) → bool ! ∅ ⊳ x.a(n) ↓ n {{ true }}\n{MAIN}"
    );
    let v = via_contract(&src);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("boom"), "{v:?}");
}

/// kiểu receiver là THAM SỐ kiểu (đường tên-theo-impl): cạnh tới MỌI impl cùng tên; impl `X::a` gọi lại `boom`
#[test]
fn contract_trait_call_generic_cycle_names_the_owner() {
    let src = format!(
        "⊏ A {{ ƒ a(&self, n: u64) → bool ! ∅; }}\n▢ X {{ }}\n⊐ A for X {{ ƒ a(&self, n: u64) → bool ! ∅ {{ boom(self, n) }} }}\nƒ boom<T: A>(x: &T, n: u64) → bool ! ∅ ⊳ x.a(n) ↓ n {{ true }}\n{MAIN}"
    );
    let v = via_contract(&src);
    assert_eq!(v.len(), 1, "{v:?}");
    assert!(v[0].contains("boom"), "{v:?}");
}

/// cạnh `⊳` tới `X::a` KHÔNG có chu trình dù `Y::a` (impl khác cùng tên) gọi `boom` ⇒ không lỗi "thân hợp đồng" (đối chứng của ca cụ thể)
#[test]
fn contract_trait_call_other_impl_is_not_a_cycle() {
    let src = format!(
        "⊏ A {{ ƒ a(&self, n: u64) → bool ! ∅; }}\n▢ X {{ }}\n▢ Y {{ }}\n⊐ A for X {{ ƒ a(&self, n: u64) → bool ! ∅ {{ true }} }}\n⊐ A for Y {{ ƒ a(&self, n: u64) → bool ! ∅ {{ boom(&X {{ }}, n) }} }}\nƒ boom(x: &X, n: u64) → bool ! ∅ ⊳ x.a(n) ↓ n {{ true }}\n{MAIN}"
    );
    assert!(via_contract(&src).is_empty());
}

/// vòng qua phương thức trait NGOÀI hợp đồng không bị gán nhầm là "thân hợp đồng" (cạnh thân hàm: `si == 0`)
#[test]
fn trait_cycle_outside_contract_is_not_labelled_contract() {
    let src = format!(
        "⊏ A {{ ƒ a(&self, n: u64) → u64 ! ∅; }}\n▢ X {{ }}\n⊐ A for X {{ ƒ a(&self, n: u64) → u64 ! ∅ {{ boom(&X {{ }}, n) }} }}\nƒ boom(x: &X, n: u64) → u64 ! ∅ ↓ n {{ x.a(n) }}\nƒ main() → u32 ! ∅ {{ x ≔ X {{ }}; r ≔ boom(&x, 1u64); 0u32 }}\n"
    );
    let v = via_contract(&src);
    assert!(v.is_empty(), "{v:?}");
}

/// `□ A ≔ A + 1`: tự đọc chính nó (cạnh tự-vòng, `self_loop`) ⇒ lỗi "chu trình khởi tạo/đọc" trên chính `A`
#[test]
fn const_reading_itself_is_an_init_cycle() {
    let m = messages("□ A: u32 ≔ A + 1u32;\nƒ main() → u32 ! ∅ { A }\n");
    assert!(m.iter().any(|x| x.contains("chu trình khởi tạo")), "{m:?}");
}

/// hàm trong chu trình hàm↔hàm CÓ biến thể `↓` và có `⊳` gọi hàm phụ ngoài chu trình ⇒ không bị coi là "đệ quy qua thân hợp đồng"
#[test]
fn contract_calling_outside_helper_is_not_contract_recursion() {
    let v = via_contract(
        "ƒ chk(n: u64) → bool ! ∅ { true }\nƒ f(n: u64) → u64 ! ∅ ⊳ chk(n) ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { g(n - 1u64) } }\nƒ g(n: u64) → u64 ! ∅ ↓ n { ⎇ n == 0u64 { 0u64 } ⇝ { f(n - 1u64) } }\nƒ main() → u32 ! ∅ { r ≔ f(3u64); 0u32 }\n",
    );
    assert!(v.is_empty(), "{v:?}");
}
