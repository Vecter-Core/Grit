//! V3-27 (Gemini V3): gt-fmt phải (1) không ICE trên `& !`, (2) không báo E1301 oan khi ngoặc nguồn bị bỏ làm hai comment cuối dòng cùng gắn một token,
//! (3) không phá mã hợp lệ: đầu ra phải còn parse được (`{ 1 } + 2` làm cận cuối range trong đầu `⟳`; `(_) ≔ …` ở edition 2).
mod common;
use common::*;
use gt_fmt::format_with_edition;

fn parses(src: &str, edition: u32) -> bool {
    gt_parser::parse_file_with_edition(gt_span::FileId::new(0), "t.gt", src, edition)
        .report
        .diagnostics
        .is_empty()
}

#[test]
fn ref_to_never_type_is_formatted_with_a_space_not_an_ice() {
    let out = fmt_ok("≡ T ≔ & !;\n");
    assert!(out.contains("& !") && parses(&out, 1), "{out}");
    // `&!` (mutable) giữ nguyên
    let out = fmt_ok("≡ U ≔ &! i32;\n");
    assert!(out.contains("&! i32") || out.contains("&!i32"), "{out}");
}

#[test]
fn two_trailing_comments_on_one_token_are_both_kept() {
    let out = fmt_ok("ƒ f() → i32 ! ∅ { ( 1 // c1\n ) // c2\n}\n");
    assert!(out.contains("// c1") && out.contains("// c2"), "{out}");
    assert!(parses(&out, 1), "{out}");
}

#[test]
fn formatted_output_still_parses_for_block_as_range_end_and_edition2_wildcard_let() {
    let src = "ƒ f() ! ∅ { ⟳ i in 0..({ 1 } + 2) { } }\n";
    assert!(parses(src, 1));
    let out = fmt_ok(src);
    assert!(parses(&out, 1), "sau fmt không còn parse được:\n{out}");
    let src2 = "ƒ f() ! ∅ { (_) ≔ 1u32; }\n";
    assert!(parses(src2, 2));
    let out2 = format_with_edition("t.gt", src2, 2).expect("fmt ed2");
    assert!(parses(&out2, 2), "sau fmt ed2 không còn parse được:\n{out2}");
}
