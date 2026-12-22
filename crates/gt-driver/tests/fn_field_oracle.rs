//! FB-FNFIELD-1 (ADR-023 §14): giá trị struct có trường `ƒ(A) → B` sinh ra trong hàm generic (chưa biết vùng của A, B), rồi nơi gọi gán lại trường
//! bằng `id`. Vùng của A phải chảy sang B ở mọi dạng chứa. Oracle: `x` chết trước lần đọc cuối ⇒ phải có E0404; `x` sống đủ ⇒ phải xanh.
use gt_driver::{Options, check};
use gt_resolve::SourceInput;

/// (tên, khai báo kiểu `W<A, B>`, biểu thức dựng `W` từ `die`, đường tới trường hàm)
const SHAPES: [(&str, &str, &str, &str); 6] = [
    (
        "thẳng",
        "▢ W<A, B> { f: ƒ(A) → B ! {div} }",
        "W { f: die }",
        ".f",
    ),
    (
        "lồng",
        "▢ P<A, B> { f: ƒ(A) → B ! {div} }\n▢ W<A, B> { n: i32, p: P<A, B> }",
        "W { n: 0, p: P { f: die } }",
        ".p.f",
    ),
    (
        "đảo tham số",
        "▢ P<X, Y> { f: ƒ(Y) → X ! {div} }\n▢ W<A, B> { p: P<B, A> }",
        "W { p: P { f: die } }",
        ".p.f",
    ),
    (
        "tuple",
        "▢ W<A, B> { t: (i32, ƒ(A) → B ! {div}) }",
        "W { t: (0, die) }",
        ".t.1",
    ),
    (
        "mảng",
        "▢ W<A, B> { t: [ƒ(A) → B ! {div}; 2] }",
        "W { t: [die, die] }",
        ".t[0]",
    ),
    (
        "ba tầng",
        "▢ P<A, B> { f: ƒ(A) → B ! {div} }\n▢ Q<T> { v: T }\n▢ W<A, B> { q: Q<P<A, B>> }",
        "W { q: Q { v: P { f: die } } }",
        ".q.v.f",
    ),
];

fn codes(text: String) -> Vec<String> {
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
fn regions_flow_through_a_reassigned_function_field() {
    let mut bad = Vec::new();
    for (name, decl, build, path) in SHAPES {
        for by_ref in [false, true] {
            for short in [false, true] {
                let (param, arg) = if by_ref {
                    ("&W<A, B>", "&w")
                } else {
                    ("W<A, B>", "w")
                };
                let body = if short {
                    format!("r: &i32 ≔ {{ x ≔ 42; run({arg}, &x) }}; *r")
                } else {
                    format!("x ≔ 42; r: &i32 ≔ run({arg}, &x); *r")
                };
                let main = if short {
                    format!("μw: W<&i32, &i32> ≔ make(); w{path} ← id; {body}")
                } else {
                    let (x, rest) = body.split_once(' ').expect("có x");
                    let (v, rest) = rest.split_once("; ").expect("có ;");
                    format!("{x} {v}; μw: W<&i32, &i32> ≔ make(); w{path} ← id; {rest}")
                };
                let src = format!(
                    "{decl}\nƒ die<A, B>(x: A) → B ! {{div}} {{ core::abort(\"x\") }}\nƒ make<A, B>() → W<A, B> ! {{div}} {{ {build} }}\nƒ id<'a>(x: &'a i32) → &'a i32 ! {{div}} {{ x }}\nƒ run<A, B>(w: {param}, a: A) → B ! {{div}} {{ h ≔ w{path}; h(a) }}\nƒ main() → i32 ! {{div}} {{ {main} }}\n"
                );
                let c = codes(src.clone());
                let ok = if short {
                    c.iter().any(|c| c == "E0404")
                } else {
                    c.is_empty()
                };
                if !ok {
                    bad.push(format!(
                        "{name} by_ref={by_ref} short={short}: {c:?}\n{src}"
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} ca sai:\n{}", bad.len(), bad.join("\n"));
}
