//! FB-SLICE-1: cùng một phần tử viết theo nhiều đường (`x[0]`, `x[0..2][0]`, `x[0..2][0..1][0]`) phải được M6 coi là cùng chỗ.
//! Oracle: hai đường trường `p`, `q` CHỒNG nhau khi và chỉ khi một đường là tiền tố của đường kia; hai `&!` chồng nhau ⇒ phải đỏ.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

const PATHS: [&str; 7] = ["", ".0", ".1", ".0.0", ".0.1", ".1.0", ".1.1"];
const ROOTS: [&str; 4] = ["x[0]", "x[0..2][0]", "x[0..2][0..1][0]", "x[1..2][0]"];

fn codes(body: &str) -> Vec<String> {
    codes_of(format!(
        "ƒ main() → i32 ! ∅ {{\n  μx ≔ [((1, 2), (3, 4)), ((5, 6), (7, 8))];\n  {body}\n  0\n}}\nƒ use2<A, B>(a: &!A, b: &!B) ! ∅ {{ }}\n"
    ))
}

fn codes_of(text: String) -> Vec<String> {
    let inp = vec![SourceInput {
        name: "main.gt".to_string(),
        text,
    }];
    let res = check(&inp, &Options::default()).expect("đầu vào hợp lệ");
    res.report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E'))
        .collect()
}

#[test]
fn same_element_through_slices_is_the_same_place() {
    let (mut accepted, mut disjoint_ok, mut total) = (Vec::new(), 0, 0);
    for r1 in ROOTS {
        for r2 in ROOTS {
            for p in PATHS {
                for q in PATHS {
                    let overlap = p.starts_with(q) || q.starts_with(p);
                    let body = format!("a ≔ &!{r1}{p}; b ≔ &!{r2}{q}; use2(a, b);");
                    let c = codes(&body);
                    total += 1;
                    if overlap && c.is_empty() {
                        accepted.push(body);
                    } else if !overlap && c.is_empty() {
                        disjoint_ok += 1;
                    }
                    assert!(
                        c.iter().all(|c| c.starts_with("E04")),
                        "mã lạ {c:?}: {r1}{p} / {r2}{q}"
                    );
                }
            }
        }
    }
    assert!(
        accepted.is_empty(),
        "{} / {total} cặp chồng nhau được nhận: {:#?}",
        accepted.len(),
        &accepted[..accepted.len().min(6)]
    );
    assert!(
        disjoint_ok >= 60,
        "bản sửa quá tay: chỉ {disjoint_ok} cặp rời được nhận"
    );
}

/// Gán đè giải phóng khối heap mà `r` còn trỏ tới: trước FB-SLICE-1 chương trình được nhận và in 55 (khối cấp sau).
#[test]
fn owned_freed_while_borrowed_through_a_slice_is_rejected() {
    let c = codes_of(
        r#"
▢ I { u: Owned<i32>, v: Owned<i32> }
▢ O { a: I, b: I }
ƒ mk(a: &Cap<Alloc>, n: i32) → O ! {mem} {
  O { a: I { u: Owned::new(a, n), v: Owned::new(a, n) }, b: I { u: Owned::new(a, n), v: Owned::new(a, n) } }
}
ƒ main() → i32 ! {mem} {
  c ≔ root_alloc();
  μx ≔ [mk(&c, 1), mk(&c, 2)];
  q ≔ &x[0..2][0].a.v;
  r: &i32 ≔ Owned::get(q);
  x[0].a.v ← Owned::new(&c, 77);
  z ≔ Owned::new(&c, 55);
  v ≔ *r;
  v
}
"#
        .to_string(),
    );
    assert!(c.iter().any(|c| c == "E0406"), "{c:?}");
}
