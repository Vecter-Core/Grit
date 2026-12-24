#![cfg(feature = "llvm")]
#[path = "support/libo.rs"]
mod libo;
#[test]
fn table_matches_rust() {
    let mut input = String::new();
    let mut expected = String::new();
    for s in ["", "a", "đ", "🙂", "é", "longer"] {
        for n in [i64::MIN, -1, 0, 12345, i64::MAX] {
            input += &format!("{s} {n}\n");
            let w = s.chars().count().max(2);
            let k = n.to_string().len().max(2);
            for sep in [" | ", ""] {
                expected += &format!("{s:w$}{sep}{n:>k$}\n{:w$}{sep}{:>k$}\n", "Hà", 42);
            }
        }
    }
    let got = libo::run(
        "table",
        r#"
ƒ row(a:&Arena,out:&Cap<Out>,s:&str,b:&str) ! {io,mem,div} {
 n ≔ ⌥ b.parse_i64() { Ok(v) ↦ v, Err(_) ↦ core::abort("int") };
 cols ≔ [false,true]; μt ≔ table::new(a,&cols); μbuf_ ≔ Vec::new(a);
 ⎇ ¬table::text(&!t,s) ∨ ¬table::integer(&!t,n) ∨ ¬table::text(&!t,"Hà") ∨ ¬table::integer(&!t,42i64) { core::abort("add") } ⇝ {}
 ⎇ ¬table::render_into(&t," | ",&!buf_) ∨ ¬table::render_into(&t,"",&!buf_) { core::abort("render") } ⇝ {}
 out.write_bytes(buf_.as_slice());
}
"#,
        &input,
    );
    assert_eq!(got, expected.as_bytes());
}
