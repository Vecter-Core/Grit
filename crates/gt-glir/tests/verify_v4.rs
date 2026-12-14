//! L17-D2 (ADR §28.3; V4-07, V4-40..43): siết verifier GLIR (GL1..GL8). Mọi test ở đây là **phòng thủ — không tới được từ nguồn Grit**
//! (`gritc` không có đầu vào GLIR văn bản; `gt-glirgen` không phát các cấu trúc này — đo D0 ở `docs/V4_TRIAGE.md`): GLIR văn bản/`Module`
//! DỰNG TAY. Mỗi luật có (i) phản ví dụ phải bị từ chối với ĐÚNG mã, (ii) ca dương sát biên phải được nhận.
use gt_glir::verify::verify;

fn parse(src: &str) -> gt_glir::Module {
    gt_glir::parse(src).unwrap_or_else(|e| panic!("đọc: {e}\n{src}"))
}

fn errs(src: &str) -> Vec<String> {
    verify(&parse(src))
}

/// có ĐÚNG `n` lỗi mang mã `code`
fn count(e: &[String], code: &str) -> usize {
    e.iter().filter(|x| x.starts_with(code)).count()
}

fn assert_clean(src: &str) {
    let e = errs(src);
    assert!(e.is_empty(), "kỳ vọng hợp lệ, có {e:?}\n{src}");
}

// ───────────────────────── GL1 (V4-07): hai chiều của `gritrt_spawn` ─────────────────────────

fn spawn_mod(call: &str) -> String {
    format!(
        "glir 1
declare @gritrt_spawn(ptr, ptr) -> void
global @g = 00
fn @gt.tramp.0(%b: ptr) -> void {{
entry:
  ret void
}}
fn @main(%b: ptr) -> void {{
slot $s: ptr
entry:
  {call}
  ret void
}}
"
    )
}

/// GL1: `call @gritrt_spawn` mà đối số 0 KHÔNG là `fn @…` ⇒ G0113 (chiều ngược; chiều thuận đã có).
#[test]
fn spawn_arg0_must_be_a_function_constant_v4_07() {
    for call in [
        "call void @gritrt_spawn(null, %b)",
        "%p = load ptr $s\n  call void @gritrt_spawn(%p, %b)",
        "call void @gritrt_spawn(@g, %b)",
        "call void @gritrt_spawn($s, %b)",
    ] {
        let e = errs(&spawn_mod(call));
        assert_eq!(count(&e, "G0113"), 1, "{call}: {e:?}");
    }
    // đảo đối số: đối số 0 không phải `fn` (G0113) VÀ `fn` ở đối số 1 (G0113) — hai lần
    let e = errs(&spawn_mod("call void @gritrt_spawn(%b, fn @gt.tramp.0)"));
    assert_eq!(count(&e, "G0113"), 2, "{e:?}");
}

/// GL1 không phụ thuộc `@gritrt_spawn` có phải `declare` runtime hay không: `fn @gritrt_spawn` có thân vẫn bị bắt.
#[test]
fn spawn_arg0_rule_applies_even_when_spawn_is_a_function_with_a_body_v4_07() {
    let e = errs(
        "glir 1
fn @gritrt_spawn(%a: ptr, %b: ptr) -> void {
entry:
  ret void
}
fn @main(%b: ptr) -> void {
entry:
  call void @gritrt_spawn(null, %b)
  ret void
}
",
    );
    assert_eq!(count(&e, "G0113"), 1, "{e:?}");
}

/// GL1 ca dương: `fn @gt.tramp.0` ở đối số 0 vẫn được nhận.
#[test]
fn spawn_with_a_trampoline_is_still_accepted_v4_07() {
    assert_clean(&spawn_mod("call void @gritrt_spawn(fn @gt.tramp.0, %b)"));
}

// ───────────────────────── GL2 (V4-40): `condbr %c, X, X` ─────────────────────────

/// GL2: `condbr` có hai đích TRÙNG ⇒ G0108 (dùng `br`) — kể cả khi không có phi, kể cả phi 1 mục (hôm nay được nhận, LLVM bác) và phi 2 mục
/// (hôm nay G0401, LLVM nhận): không dạng nào của `condbr X, X` được nhận.
#[test]
fn condbr_with_identical_targets_is_refused_v4_40() {
    let tail = |phi: &str| {
        format!(
            "glir 1
fn @f(%c: i1) -> i64 {{
entry:
  condbr %c, j, j
j:
{phi}  ret i64 i64 0
}}
"
        )
    };
    for phi in [
        "",
        "  %x = phi i64 [i64 0, entry]\n",
        "  %x = phi i64 [i64 0, entry], [i64 1, entry]\n",
    ] {
        let e = errs(&tail(phi));
        assert_eq!(count(&e, "G0108"), 1, "phi={phi:?}: {e:?}");
    }
}

/// GL2 ca dương: hai đích KHÁC nhau, phi hai mục ở khối nối.
#[test]
fn condbr_with_distinct_targets_and_a_two_entry_phi_is_accepted_v4_40() {
    assert_clean(
        "glir 1
fn @f(%c: i1) -> i64 {
entry:
  condbr %c, a, b
a:
  br j
b:
  br j
j:
  %x = phi i64 [i64 1, a], [i64 2, b]
  ret i64 %x
}
",
    );
}

// ───────────────────────── GL3 (V4-41): so sánh con trỏ ─────────────────────────

fn cmp_ptr(pred: &str) -> String {
    format!(
        "glir 1
fn @f(%a: ptr, %b: ptr) -> i1 {{
entry:
  %r = icmp {pred} ptr %a, %b
  ret i1 %r
}}
"
    )
}

/// GL3: `icmp` thứ tự trên `ptr` ⇒ G0304 (thông dịch chỉ `eq`/`ne`, còn lại `Ub`): cả 8 vị từ thứ tự.
#[test]
fn ordered_icmp_on_pointers_is_refused_v4_41() {
    for pred in ["slt", "sle", "sgt", "sge", "ult", "ule", "ugt", "uge"] {
        let e = errs(&cmp_ptr(pred));
        assert_eq!(count(&e, "G0304"), 1, "{pred}: {e:?}");
    }
}

/// GL3 ca dương: `eq`/`ne` trên `ptr`, và so thứ tự trên số nguyên.
#[test]
fn equality_on_pointers_and_ordering_on_integers_are_accepted_v4_41() {
    assert_clean(&cmp_ptr("eq"));
    assert_clean(&cmp_ptr("ne"));
    assert_clean(
        "glir 1
fn @f(%a: i64, %b: i64) -> i1 {
entry:
  %r = icmp ult i64 %a, %b
  ret i1 %r
}
",
    );
}

// ───────────────────────── GL4 (V4-42a): loại abort ─────────────────────────

fn abort_mod(kind: &str) -> gt_glir::Module {
    use gt_glir::{Block, Func, Module, Term, Ty};
    Module {
        funcs: vec![Func {
            name: "f".into(),
            params: vec![],
            ret: Ty::Void,
            slots: vec![],
            blocks: vec![Block {
                name: "entry".into(),
                insts: vec![],
                term: Term::Abort(kind.into()),
            }],
        }],
        ..Module::default()
    }
}

/// GL4: `abort` với loại ngoài bảng `ABORT_KINDS` ⇒ G0115 (bộ hạ vốn đã bác; thông dịch nhận mọi chuỗi): lạ, sai hoa/thường, rỗng, có khoảng trắng.
#[test]
fn abort_with_an_unknown_kind_is_refused_v4_42a() {
    for k in [
        "bogus",
        "Bounds",
        "",
        "overflow ",
        "OVERFLOW",
        "index_out_of_bounds\n",
    ] {
        let e = verify(&abort_mod(k));
        assert_eq!(count(&e, "G0115"), 1, "{k:?}: {e:?}");
    }
    // đường văn bản: cùng kết quả
    assert_eq!(
        count(
            &errs("glir 1\nfn @f() -> void {\nentry:\n  abort bogus\n}\n"),
            "G0115"
        ),
        1
    );
}

/// GL4 ca dương: VÒNG qua mọi loại trong bảng ⇒ đều được nhận (bảng là MỘT nguồn: `gt_glir::ABORT_KINDS`, `gt-glirllvm` dùng lại).
#[test]
fn every_kind_in_the_abort_table_is_accepted_v4_42a() {
    assert_eq!(gt_glir::ABORT_KINDS.len(), 22);
    for k in gt_glir::ABORT_KINDS {
        let e = verify(&abort_mod(k));
        assert!(e.is_empty(), "{k}: {e:?}");
    }
}

// ───────────────────────── GL5 (V4-42b): cỡ chỉ số của kiểu ─────────────────────────

/// GL5: mọi `[n x T]` có `n ≤ u32::MAX`, mọi struct có ≤ `u32::MAX` trường ⇒ khác là G0309 (bộ hạ vốn đã bác bằng `u32::try_from`):
/// phần tử cỡ 0 (cỡ tổng 0 ⇒ `size_ok` qua), 4 GiB `i8` (< `isize::MAX` ⇒ qua), và lồng trong struct.
#[test]
fn a_type_with_an_oversized_array_index_is_refused_v4_42b() {
    for ty in [
        "[5000000000 x {}]",
        "[4294967296 x i8]",
        "{[4294967296 x {}]}",
        "{i32, [1 x [4294967296 x {}]]}",
    ] {
        let slot = errs(&format!(
            "glir 1\nfn @f() -> void {{\nslot $s: {ty}\nentry:\n  ret void\n}}\n"
        ));
        assert_eq!(count(&slot, "G0309"), 1, "slot {ty}: {slot:?}");
        let st = errs(&format!(
            "glir 1\nstatic @S = {ty} init @s.init\nfn @s.init() -> {ty} {{\nslot $t: {ty}\nentry:\n  %v = load {ty} $t\n  ret {ty} %v\n}}\n"
        ));
        assert!(count(&st, "G0309") >= 1, "static {ty}: {st:?}");
    }
}

/// GL5 ca dương sát biên: `u32::MAX` phần tử cỡ 0 và mảng thường.
#[test]
fn array_lengths_up_to_u32_max_are_accepted_v4_42b() {
    for ty in ["[4294967295 x {}]", "[1024 x i64]"] {
        assert_clean(&format!(
            "glir 1\nfn @f() -> void {{\nslot $s: {ty}\nentry:\n  ret void\n}}\n"
        ));
    }
}

// ───────────────────────── GL6 (V4-42c): một không gian tên ─────────────────────────

/// GL6: tên của `decls ∪ funcs ∪ globals ∪ statics` đôi một khác nhau (như một module LLVM): trùng giữa họ hàm và họ dữ liệu ⇒ G0107.
#[test]
fn a_name_used_by_both_a_function_and_a_data_item_is_refused_v4_42c() {
    let f = "fn @foo() -> void {\nentry:\n  ret void\n}\n";
    let init = "fn @i.init() -> i32 {\nentry:\n  ret i32 i32 1\n}\n";
    for (what, src) in [
        ("global+fn", format!("glir 1\nglobal @foo = 00\n{f}")),
        (
            "static+declare",
            format!("glir 1\nstatic @foo = i32 init @i.init\ndeclare @foo() -> void\n{init}"),
        ),
        (
            "global+declare",
            "glir 1\nglobal @foo = 00\ndeclare @foo() -> void\nfn @bar() -> void {\nentry:\n  ret void\n}\n".to_string(),
        ),
        (
            "static+fn",
            format!("glir 1\nstatic @foo = i32 init @foo\n{f}"),
        ),
    ] {
        let e = errs(&src);
        assert!(count(&e, "G0107") >= 1, "{what}: {e:?}");
    }
}

/// GL6 ca dương: các tên khác nhau giữa các họ.
#[test]
fn distinct_names_across_function_and_data_families_are_accepted_v4_42c() {
    assert_clean(
        "glir 1
global @g = 00
static @s = i32 init @s.init
declare @d() -> void
fn @s.init() -> i32 {
entry:
  ret i32 i32 1
}
fn @f() -> void {
entry:
  ret void
}
",
    );
}
