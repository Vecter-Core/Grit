//! Adapter `LexError → Diagnostic` (ADR-011: đặt ở gt-parser) và mô tả token cho thông điệp lỗi.
use gt_diag::{Code, Diagnostic};
use gt_lexer::{LexError, TokenKind};

/// Chuyển lỗi lexer thành `Diagnostic` (mã E0101/E12xx đã nằm trong bảng mã).
pub fn lex_error(file: &str, e: &LexError) -> Option<Diagnostic> {
    let code = Code::parse_or_internal(e.code.as_str());
    let mut d = Diagnostic::new(code, file, e.span, e.message.clone());
    d.notes.extend(e.note.clone());
    Some(d)
}

/// Mô tả token cho thông điệp "mong đợi …, gặp …".
pub fn describe(k: &TokenKind) -> String {
    if let Some((symbol, alias)) = k.spellings() {
        return format!("`{symbol}` (`{alias}`)");
    }
    let sym = match k {
        TokenKind::Eof => return "hết tệp".to_string(),
        TokenKind::Unknown => return "ký tự không hợp lệ".to_string(),
        TokenKind::Ident(n) => return format!("`{n}`"),
        TokenKind::IntLit(t) | TokenKind::FloatLit(t) => return format!("số `{t}`"),
        TokenKind::StrLit(_) => return "chuỗi".to_string(),
        TokenKind::CharLit(_) => return "ký tự".to_string(),
        TokenKind::Lifetime(n) => return format!("lifetime `'{n}`"),
        TokenKind::DocComment(_) => return "doc comment".to_string(),
        TokenKind::LParen => "(",
        TokenKind::RParen => ")",
        TokenKind::LBrace => "{",
        TokenKind::RBrace => "}",
        TokenKind::LBracket => "[",
        TokenKind::RBracket => "]",
        TokenKind::Comma => ",",
        TokenKind::Semi => ";",
        TokenKind::Colon => ":",
        TokenKind::ColonColon => "::",
        TokenKind::Dot => ".",
        TokenKind::DotDot => "..",
        TokenKind::DotDotEq => "..=",
        TokenKind::Bang => "!",
        TokenKind::KwExtern => return "`\\extern` (từ khoá dành riêng cho Phase 2)".to_string(),
        TokenKind::KwWhere => return "`\\where` (từ khoá dành riêng cho Phase 2)".to_string(),
        TokenKind::KwSelfKw => return "`self` (từ khoá cứng)".to_string(),
        TokenKind::KwSelfTy => return "`Self` (từ khoá cứng)".to_string(),
        TokenKind::KwIn => return "`in` (từ khoá cứng)".to_string(),
        TokenKind::KwAs => return "`as` (từ khoá cứng)".to_string(),
        TokenKind::KwFor => return "`for` (từ khoá cứng)".to_string(),
        TokenKind::Hash => "#",
        TokenKind::Plus => "+",
        TokenKind::Minus => "-",
        TokenKind::Star => "*",
        TokenKind::Slash => "/",
        TokenKind::Percent => "%",
        TokenKind::PlusWrap => "+%",
        TokenKind::MinusWrap => "-%",
        TokenKind::StarWrap => "*%",
        TokenKind::PlusSat => "+^",
        TokenKind::MinusSat => "-^",
        TokenKind::StarSat => "*^",
        TokenKind::PlusChk => "+?",
        TokenKind::MinusChk => "-?",
        TokenKind::StarChk => "*?",
        TokenKind::Question => "?",
        TokenKind::Pipe => "|",
        TokenKind::EqEq => "==",
        TokenKind::Lt => "<",
        TokenKind::Gt => ">",
        TokenKind::Borrow => "&",
        TokenKind::BorrowMut => "&!",
        TokenKind::KwTrue => "true",
        TokenKind::KwFalse => "false",
        TokenKind::Underscore => "_",
        _ => return "ký hiệu không hợp lệ".into(),
    };
    format!("`{sym}`")
}
