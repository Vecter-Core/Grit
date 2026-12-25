fn main() {
    let mut args = std::env::args().skip(1);
    let bytes = std::fs::read(args.next().unwrap()).unwrap();
    let error = |s: &str, code: &str| {
        println!(
            "{} {} {}",
            code,
            s.split('\n').count(),
            s.rsplit('\n').next().unwrap().chars().count() + 1
        );
    };
    match std::str::from_utf8(&bytes) {
        Err(e) => error(
            std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap(),
            "E0101",
        ),
        Ok(s) => {
            let out = gt_lexer::lex_with_edition(
                s,
                if args.next().as_deref() == Some("2") {
                    2
                } else {
                    1
                },
            );
            if let Some(e) = out.errors.first() {
                error(&s[..e.span.start as usize], e.code.as_str());
            } else {
                let tokens = gt_lexer::render_tokens(&out);
                if !tokens.is_empty() {
                    println!("{}", tokens.join("\n"));
                }
            }
        }
    }
}
