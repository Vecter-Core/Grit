//! Trần nút của drop glue áp lên kiểu CỤ THỂ của từng instance ngay ở `check` (E0318), không để tới `run`/`build`.
mod common;
use common::*;

/// `inner<T>` chỉ cụ thể ở instance `T = P^n<D>` và dựng `Option<P^n<T>>` = `P^2n<D>`.
fn src(n: usize) -> String {
    let p = |t: &str| format!("{}{t}{}", "P<".repeat(n), ">".repeat(n));
    format!(
        "▢ D {{ v: u32 }}\n⊐ Drop for D {{ ƒ drop(&!self) ! ∅ {{ }} }}\n▢ P<T> {{ a: T, b: T }}\nƒ inner<T>(m: &Option<T>) ! ∅ {{ y: Option<{}> ≔ None; }}\nƒ main() ! ∅ {{ x: Option<{}> ≔ None; inner(&x); }}\n",
        p("T"),
        p("D")
    )
}

#[test]
fn a_generic_instance_over_the_glue_cap_is_refused_at_check() {
    assert_eq!(bc_codes(&bc(&src(9))), ["E0318"]);
}

#[test]
fn a_generic_instance_under_the_glue_cap_is_accepted() {
    good(&src(8));
}
