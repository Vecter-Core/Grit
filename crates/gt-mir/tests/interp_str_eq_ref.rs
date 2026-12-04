//! FB-S17a (ADR-P2-13 §13.2 S17; thông dịch MIR NGOÀI TCB): `binop Eq/Ne` so `V::Ref(→ V::Str)` với `V::Str` bằng so sánh CẤU TRÚC của `V` (Ref ≠ Str ⇒ luôn khác),
//! trong khi `&str` là `V::Str` và các phép khác trên `&str` (`len`, `slice`, `str_op`) đi qua tham chiếu. Lộ ra khi `glir_cover` (đầu vào biên) truyền `&str`
//! qua `alloc_ref(V::Str)` cho `ƒ s(t: &str) { ⌥ t { "a" ↦ 1, _ ↦ 0 } }` (45_match_exhaustive_forms.gt) sau khi S17 làm hàm đó hạ được: GLIR 1, MIR 0.
mod common;
use common::*;
use gt_mir::interp::{Interp, Outcome, V};

const SRC: &str = "ƒ eq(t: &str) → bool ! ∅ { t == \"a\" }
ƒ ne(t: &str) → bool ! ∅ { t != \"a\" }
ƒ s(t: &str) → u8 ! ∅ { ⌥ t { \"a\" ↦ 1, _ ↦ 0 } }
ƒ both(t: &str, u: &str) → bool ! ∅ { t == u }";

#[test]
fn a_str_reached_through_a_reference_compares_by_content() {
    let t = one(SRC);
    assert!(t.report.diagnostics.is_empty(), "{:?}", show(&t));
    let m = gt_mir::lower_program(&t);
    assert!(m.report.diagnostics.is_empty(), "{:?}", mir_codes(&m));
    for (arg, eq) in [("a", true), ("b", false), ("", false), ("ab", false)] {
        // `&str` dạng giá trị (đường chương trình thật) và dạng qua tham chiếu (đường đầu vào biên của glir_cover) phải cho CÙNG kết quả
        for via_ref in [false, true] {
            let mut i = Interp::new(&m, 100_000).with_types(&t);
            let mk = |i: &mut Interp<'_>, s: &str| {
                if via_ref {
                    i.alloc_ref(V::Str(s.to_string()))
                } else {
                    V::Str(s.to_string())
                }
            };
            let a = mk(&mut i, arg);
            assert_eq!(
                i.call_key("main::eq", vec![a.clone()]),
                Outcome::Value(V::Bool(eq)),
                "eq {arg:?} ref={via_ref}"
            );
            assert_eq!(
                i.call_key("main::ne", vec![a.clone()]),
                Outcome::Value(V::Bool(!eq)),
                "ne {arg:?} ref={via_ref}"
            );
            assert_eq!(
                i.call_key("main::s", vec![a.clone()]),
                Outcome::Value(V::Int(i128::from(eq), gt_types::IntTy::U8)),
                "s {arg:?} ref={via_ref}"
            );
            let b = mk(&mut i, "a");
            assert_eq!(
                i.call_key("main::both", vec![a, b]),
                Outcome::Value(V::Bool(eq)),
                "both {arg:?} ref={via_ref}"
            );
        }
    }
}
