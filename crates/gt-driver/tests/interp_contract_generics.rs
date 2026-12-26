//! Hợp đồng `⊳`/`⊲` của hàm generic chạy trên trình thông dịch: kiểm lúc chạy được chèn thành lời gọi tới THÂN HỢP ĐỒNG (nút riêng), mà tham số
//! kiểu trong thân đó thuộc về HÀM (`sig_node`). Trước khi sửa, thông dịch tra tham số theo nút hợp đồng nên không thế được `T` và ICE E9901 khi
//! hợp đồng gọi phương thức trait trên `T`, trong khi LLVM chạy đúng. Mọi ca chạy hai backend và phải giống nhau.
#![cfg(feature = "llvm")]
#[path = "support/test_dir.rs"]
mod test_dir;
use test_dir::TestDir;

use gt_driver::native::{build_exe_profile, run_exe_timeout};
use gt_driver::pipeline::{attestation, mir_dump};
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use std::time::Duration;

/// Edition 2 (phương thức mặc định, ADR-P2-19). `S::ok` có hai impl trả lời khác nhau, `small` là phương thức mặc định (W dùng mặc định, V ghi đè).
const TRAITS: &str = "\
⊏ S { ƒ ok(&self) → bool ! ∅; ƒ small(&self) → bool ! ∅ { self.ok() } }
▢ W { v: u32 }
▢ V { v: u32 }
⊐ S for W { ƒ ok(&self) → bool ! ∅ { self.v < 3u32 } }
⊐ S for V { ƒ ok(&self) → bool ! ∅ { self.v > 5u32 } ƒ small(&self) → bool ! ∅ { self.v < 9u32 } }
▢ B<T> { x: T }
⊐<T: S> S for B<T> { ƒ ok(&self) → bool ! ∅ { self.x.ok() } }
";

/// `true` ⇒ chạy xong trả 1; `false` ⇒ abort. Kiểm cả hai backend.
fn expect(body: &str, passes: bool) {
    let text = format!("{TRAITS}{body}");
    let inputs = [SourceInput {
        name: "main.gt".to_string(),
        text,
    }];
    let mut res = check(
        &inputs,
        &Options {
            edition: 2,
            ..Options::default()
        },
    )
    .expect("check");
    assert!(res.verdict.allows_output(), "{body}: {:?}", res.report);
    let dir = TestDir::new("gt-icg");
    let exe = dir.join("p.exe");
    {
        let art = res.open_gate().expect("cổng");
        let att = attestation(&res, &mir_dump(art));
        build_exe_profile(art, &exe, true, &att, gt_codegen_llvm::Opt::Dev).expect("dựng exe");
    }
    let llvm = run_exe_timeout(&exe, Some(Duration::from_secs(20)));
    let interp = run_main(res.take_gated().expect("sản phẩm"));
    assert_eq!(interp.end, llvm.end, "{body}: {interp:?} {llvm:?}");
    if passes {
        assert_eq!(interp.end, RunEnd::Normal, "{body}");
        assert!(
            interp
                .value
                .as_deref()
                .is_some_and(|v| v.starts_with("Int(1,")),
            "{body}: {interp:?}"
        );
    } else {
        assert!(
            matches!(interp.end, RunEnd::Aborted(_)),
            "{body}: {interp:?}"
        );
    }
}

fn main_call(e: &str) -> String {
    format!("ƒ main() → u32 ! ∅ {{ {e} }}\n")
}

#[test]
fn a_precondition_may_call_a_trait_method_on_a_type_parameter() {
    let f = "ƒ need<T: S>(e: &T) → u32 ! ∅ ⊳ e.ok() { 1u32 }\n";
    for (arg, passes) in [
        ("W { v: 0u32 }", true),
        ("W { v: 7u32 }", false),
        ("V { v: 7u32 }", true),
        ("V { v: 0u32 }", false),
        ("B { x: W { v: 0u32 } }", true),
        ("B { x: B { x: V { v: 0u32 } } }", false),
    ] {
        expect(
            &format!("{f}{}", main_call(&format!("a ≔ {arg}; need(&a)"))),
            passes,
        );
    }
}

#[test]
fn a_postcondition_may_call_a_trait_method_on_a_type_parameter() {
    let f = "ƒ pick<T: S>(e: &T) → u32 ! ∅ ⊲ e.small() ∧ result == 1u32 { 1u32 }\n";
    for (arg, passes) in [
        ("W { v: 0u32 }", true),
        ("W { v: 7u32 }", false),
        // `V` ghi đè phương thức mặc định
        ("V { v: 7u32 }", true),
        ("V { v: 9u32 }", false),
    ] {
        expect(
            &format!("{f}{}", main_call(&format!("a ≔ {arg}; pick(&a)"))),
            passes,
        );
    }
}

#[test]
fn contracts_inside_nested_generic_calls_and_generic_impls_see_the_right_impl() {
    // generic gọi generic, hai lần cụ thể hoá khác nhau trong một chương trình
    let f = "ƒ need<T: S>(e: &T) → u32 ! ∅ ⊳ e.small() { 1u32 }\n\
             ƒ via<U: S>(e: &U) → u32 ! ∅ { b ≔ 1u32; need(e) * b }\n";
    for (v, passes) in [(7u32, true), (9u32, false)] {
        let call = format!("a ≔ W {{ v: 0u32 }}; c ≔ V {{ v: {v}u32 }}; x ≔ via(&a); via(&c) * x");
        expect(&format!("{f}{}", main_call(&call)), passes);
    }
    // hợp đồng gọi hàm generic phụ
    let f = "ƒ good<T: S>(e: &T) → bool ! ∅ { e.ok() }\n\
             ƒ need<U: S>(e: &U) → u32 ! ∅ ⊳ good(e) { 1u32 }\n";
    for (v, passes) in [(0u32, true), (7u32, false)] {
        expect(
            &format!(
                "{f}{}",
                main_call(&format!("a ≔ W {{ v: {v}u32 }}; need(&a)"))
            ),
            passes,
        );
    }
    // hợp đồng trên phương thức của impl generic
    let f = "▢ H<T> { x: T }\n⊐<T: S> H<T> { ƒ get(&self) → u32 ! ∅ ⊳ self.x.ok() { 1u32 } }\n";
    for (v, passes) in [(0u32, true), (7u32, false)] {
        let call = format!("h ≔ H {{ x: W {{ v: {v}u32 }} }}; h.get()");
        expect(&format!("{f}{}", main_call(&call)), passes);
    }
}

#[test]
fn a_contract_declared_on_a_trait_method_may_use_the_impl_type_parameter() {
    // thành viên có hợp đồng chỉ gọi được trên kiểu cụ thể (qua tham số kiểu bị E0901)
    let f = "⊏ Tr { ƒ f(&self) → u32 ! ∅ ⊳ self.ready(); ƒ g(&self) → u32 ! ∅ ⊲ self.ready(); ƒ ready(&self) → bool ! ∅; }\n\
             ▢ H<T> { x: T }\n\
             ⊐<T: S> Tr for H<T> { ƒ f(&self) → u32 ! ∅ ⊳ self.ready() { 1u32 } ƒ g(&self) → u32 ! ∅ ⊲ self.ready() { 1u32 } ƒ ready(&self) → bool ! ∅ { self.x.ok() } }\n";
    for (v, passes) in [(0u32, true), (7u32, false)] {
        for use_it in ["h.f()", "h.g()"] {
            let call = format!("h ≔ H {{ x: W {{ v: {v}u32 }} }}; {use_it}");
            expect(&format!("{f}{}", main_call(&call)), passes);
        }
    }
}

#[test]
fn a_postcondition_on_a_method_of_a_generic_impl_builds_and_is_checked() {
    let f = "▢ H<T> { x: T }\n⊐<T> H<T> { ƒ k(&self, n: u32) → u32 ! ∅ ⊲ result < 3u32 { n } ƒ m<U: Copy>(&self, n: u32, u: U) → u32 ! ∅ ⊲ result < 3u32 { n } }\n";
    for (n, passes) in [(1u32, true), (7u32, false)] {
        for use_it in [format!("h.k({n}u32)"), format!("h.m({n}u32, true)")] {
            let call = format!("h ≔ H {{ x: 0u32 }}; {use_it}");
            expect(&format!("{f}{}", main_call(&call)), passes);
        }
    }
}

#[test]
fn a_contract_may_drop_a_value_whose_type_holds_a_type_parameter() {
    // Bộ (D, T, u64) tạo trong hợp đồng phải được huỷ với `T` đã thế
    let f = "▢ D { v: u64 }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { } }\n\
             ƒ pre<T: Copy>(t: T, n: u64) → u32 ! ∅ ⊳ (D { v: 1u64 }, t, n).2 > 0u64 { 1u32 }\n\
             ƒ post<T: Copy>(t: T, n: u64) → u32 ! ∅ ⊲ (D { v: 1u64 }, t, n).2 > 0u64 { 1u32 }\n";
    for name in ["pre", "post"] {
        expect(
            &format!("{f}{}", main_call(&format!("{name}(true, 2u64)"))),
            true,
        );
    }
}
