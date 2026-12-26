//! `Arena::alloc` không chạy destructor: kiểu CÓ chứa `Owned` phải bị bác (E0318), kiểu không chứa phải qua.
mod common;
use common::*;

const P: &str = "▢ P { a: u64 }\n▢ M { a: u64, b: Owned<u64> }\n⊔ V { N, S(u64, Owned<u64>) }\n";

fn alloc(ty: &str) -> String {
    format!("{P}ƒ f<'a>(ar: &'a Arena, v: {ty}) ! {{mem}} {{ x ≔ ar.alloc(v); }}")
}

#[test]
fn a_type_without_a_glue_source_is_allowed_in_an_arena() {
    for ty in [
        "P",
        "(P, P)",
        "[u64; 2]",
        "[M; 0]",
        "([P; 1], [P; 1])",
        "Option<(P, P)>",
    ] {
        ok(&alloc(ty));
    }
}

#[test]
fn a_glue_source_in_any_position_is_refused_in_an_arena() {
    for ty in ["M", "(u64, M)", "V", "[M; 1]", "Option<V>"] {
        err(&alloc(ty), "E0318", 1);
    }
}
