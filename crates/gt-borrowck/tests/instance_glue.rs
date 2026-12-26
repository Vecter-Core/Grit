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

/// Kết quả hỏng cũng được nhớ theo kiểu: 200 thân drop cùng một kiểu quá trần chỉ dựng glue một lần (không nhớ: hơn 20 s ở bản release).
#[test]
fn many_bodies_over_the_cap_are_each_refused_without_rebuilding_the_glue() {
    let p = |t: &str| format!("{}{t}{}", "P<".repeat(9), ">".repeat(9));
    let mut s = "▢ D { v: u32 }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { } }\n▢ P<T> { a: T, b: T }\n"
        .to_string();
    let mut calls = String::new();
    for i in 0..200 {
        s += &format!(
            "ƒ g{i}<T>(m: &Option<T>) ! ∅ {{ y: Option<{}> ≔ None; }}\n",
            p("T")
        );
        calls += &format!("g{i}(&x); ");
    }
    s += &format!("ƒ main() ! ∅ {{ x: Option<{}> ≔ None; {calls}}}\n", p("D"));
    let start = std::time::Instant::now();
    assert_eq!(bc_codes(&bc(&s)), vec!["E0318"; 200]);
    assert!(start.elapsed().as_secs() < 60, "{:?}", start.elapsed());
}

/// Lời khuyên thu nhỏ kiểu chỉ đúng khi lỗi là do kích thước.
#[test]
fn the_smaller_type_hint_is_only_given_for_size_errors() {
    const HINT: &str = "dùng kiểu nhỏ hơn";
    let big = bc(&src(9));
    assert!(big.bc.diagnostics[0].message.contains(HINT));
    let cell = bc(
        "▢ D { v: u32 }\n⊐ Drop for D { ƒ drop(&!self) ! ∅ { } }\nƒ inner<T>(m: &Option<T>) ! ∅ { y: Option<Cell<T>> ≔ None; }\nƒ main() ! ∅ { x: Option<D> ≔ None; inner(&x); }\n",
    );
    assert_eq!(bc_codes(&cell), ["E0318"]);
    assert!(
        !cell.bc.diagnostics[0].message.contains(HINT),
        "{}",
        cell.bc.diagnostics[0].message
    );
}
