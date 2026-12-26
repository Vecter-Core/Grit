//! Ca dựng từ đột biến còn sống của `src/lib.rs` (2026-12-26): mỗi test đỏ trên ít nhất một bản đột biến mà `guard.rs` cho qua.
use gt_guard::{ATTEST_KEY, GuardInput, check_module};
use gt_llvm::inkwell::context::Context;
use gt_llvm::inkwell::memory_buffer::MemoryBuffer;

const HDR: &str =
    "declare void @gritrt_abort(i32) noreturn\ndeclare void @gritrt_exit(i32) noreturn\n";

/// Vi phạm của IR dạng chữ. Module tối giản nên luôn có vài vi phạm về instance; test chỉ hỏi về thông điệp của luật đang xét.
fn violations(ir: &str) -> Vec<String> {
    let ctx = Context::create();
    let m = ctx
        .create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(
            format!("{HDR}{ir}").as_bytes(),
            "t",
        ))
        .unwrap_or_else(|e| panic!("IR không phân tích được: {e}\n{ir}"));
    let node = ctx.metadata_node(&[ctx.metadata_string("a").into()]);
    m.add_global_metadata(ATTEST_KEY, &node).expect("metadata");
    check_module(
        &m,
        &GuardInput {
            attestation: "a",
            instances: &["f".to_string(), "g".to_string()],
        },
    )
}

fn count(v: &[String], needle: &str) -> usize {
    v.iter().filter(|s| s.contains(needle)).count()
}

/// `section` bị bắt bởi CẢ luật đọc API lẫn lưới văn bản, ở global, hàm định nghĩa và hàm khai báo: bỏ một lớp thì test đỏ.
#[test]
fn a_section_is_reported_by_both_the_api_rule_and_the_text_net() {
    for ir in [
        "@static.x = global i64 1, section \".init_array\"\ndefine void @f() {\nbb0:\n  ret void\n}\n",
        "define void @f() section \".init\" {\nbb0:\n  ret void\n}\n",
        "declare void @gritrt_x() section \".x\"\ndefine void @f() {\nbb0:\n  ret void\n}\n",
    ] {
        let v = violations(ir);
        assert_eq!(count(&v, "G14 section"), 2, "{ir}: {v:?}");
        assert_eq!(count(&v, "lưới văn bản"), 1, "{ir}: {v:?}");
    }
}

/// Tên trong ngoặc kép chứa chữ của cờ poison hay `section` không phải từ khoá.
#[test]
fn flag_words_inside_quoted_names_are_not_reported() {
    let v = violations(
        "@\"static.in section\" = global i64 0\ndefine i64 @f(i64 %\"a nuw samesign\") {\nbb0:\n  %\"b nsw\" = add i64 %\"a nuw samesign\", 1\n  ret i64 %\"b nsw\"\n}\n",
    );
    assert_eq!(count(&v, "poison"), 0, "{v:?}");
    assert_eq!(count(&v, "G14"), 0, "{v:?}");
}

/// Văn bản lệnh phải thuộc ĐÚNG hàm: khai báo đứng trước không được ăn mất thân của hàm kế, kể cả khi các hàm cùng số lệnh.
/// `samesign` chỉ thấy được qua văn bản (không có API), nên đọc nhầm thân là lọt. `HDR` có hai khai báo, nên cần ít nhất ba hàm.
#[test]
fn a_flag_seen_only_in_text_is_reported_for_the_function_that_has_it() {
    let plain = |name: &str| {
        format!("define i1 @{name}(i64 %x) {{\nbb0:\n  %c = icmp ult i64 %x, 1\n  ret i1 %c\n}}\n")
    };
    let flagged =
        "define i1 @f(i64 %x) {\nbb0:\n  %c = icmp samesign ult i64 %x, 1\n  ret i1 %c\n}\n";
    let v = violations(&format!(
        "{flagged}{}{}{}",
        plain("g"),
        plain("h"),
        plain("k")
    ));
    assert_eq!(count(&v, "f/bb0: cờ sinh poison/UB `samesign`"), 1, "{v:?}");
    assert_eq!(count(&v, "cờ sinh poison"), 1, "{v:?}");
}

/// G10: `probe-stack` mang giá trị khác `inline-asm` (vd tên một hàm thăm dò) ⇒ từ chối, không chỉ khi THIẾU thuộc tính.
#[test]
fn a_probe_stack_attribute_with_another_value_is_rejected_g10() {
    let v = violations("define void @f() \"probe-stack\"=\"__chkstk\" {\nbb0:\n  ret void\n}\n");
    assert_eq!(count(&v, "`probe-stack`=`__chkstk`"), 1, "{v:?}");
}
