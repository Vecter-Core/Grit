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
