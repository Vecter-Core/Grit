#![cfg(feature = "llvm")]
#[path = "support/libo.rs"]
mod libo;
fn reference(p: &[&str], s: &[u8]) -> bool {
    let Some((&t, tail)) = p.split_first() else {
        return s.is_empty();
    };
    if t == "*" {
        return (0..=s.len()).any(|i| reference(tail, &s[i..]));
    }
    let Some((&c, rest)) = s.split_first() else {
        return false;
    };
    let hit = match t {
        "?" => true,
        "[a-b]" => matches!(c, b'a' | b'b'),
        "[!a]" => c != b'a',
        r"\*" => c == b'*',
        _ => t.as_bytes()[0] == c,
    };
    hit && reference(tail, rest)
}
fn words<'a>(alphabet: &[&'a str], n: usize) -> Vec<Vec<&'a str>> {
    let mut v = vec![vec![]];
    if n > 0 {
        for w in words(alphabet, n - 1) {
            for t in alphabet {
                let mut x = w.clone();
                x.push(*t);
                v.push(x)
            }
        }
    }
    v
}
#[test]
fn glob_matches_recursive() {
    let mut input = String::new();
    let mut expected = vec![];
    let names = words(&["a", "b", "*"], 3);
    for p in words(&["a", "b", "*", "?", "[a-b]", "[!a]", r"\*"], 3) {
        for w in &names {
            let s = w.concat();
            input += &format!("{} {s}\n", p.concat());
            expected.push(if reference(&p, s.as_bytes()) {
                b'1'
            } else {
                b'0'
            });
        }
    }
    let got = libo::run(
        "glob",
        r#"
ƒ row(a:&Arena,out:&Cap<Out>,p:&str,s:&str) ! {io,mem,div} {
 ⌥ glob::matches(p,s) { Ok(true) ↦ out.write_str("1"), Ok(false) ↦ out.write_str("0"), Err(_) ↦ core::abort("pattern") }
}
"#,
        &input,
    );
    assert_eq!(got.len(), expected.len());
    for (i, (x, y)) in got.iter().zip(expected).enumerate() {
        assert_eq!(*x, y, "{}", input.lines().nth(i).unwrap());
    }
}
