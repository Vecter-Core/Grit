//! Lõi parser: con trỏ token, báo lỗi, khôi phục lỗi, giới hạn độ sâu, và các item.
use crate::convert::describe;
use gt_ast::*;

/// Gợi ý kèm mọi lỗi E0102.
const NO_IF_LET: &str = r"không có `if let`: viết `⌥ x { Some(v) ↦ { … }, _ ↦ { } }` (`\match`)";
const NO_WHILE_LET: &str = r"không có `while let`: viết `⟳ { ⌥ x { Some(v) ↦ { … }, _ ↦ { ⊠; } } }` và khai `! {div}` (`\loop`, `\match`)";
const PRINTLN_HINT: &str =
    r#"thay `println!` bằng `out.write_str("x\n");` với quyền Out và hiệu ứng io"#;
const ELSE_HINT: &str = r"nhánh ngược lại viết `⇝` (`\else`): `⎇ a { … } ⇝ { … }`";

const DEPTH_HINT: &str =
    "hãy tách biểu thức con ra biến phụ bằng `≔` (hoặc chia nhỏ khối/kiểu/pattern)";
use gt_diag::{Applicability, Code, Diagnostic, Edit, Suggestion};
use gt_lexer::{Token, TokenKind};
use gt_span::Span;

/// Lỗi đã được báo (hoặc cố ý im lặng vì lexer đã báo); chỉ dùng để dừng production hiện tại.
#[derive(Debug)]
pub(crate) struct Abort;

/// Điểm quay lui (xem `Parser::snapshot`).
pub(crate) struct Snapshot {
    pos: usize,
    diags: usize,
}

pub(crate) type PResult<T> = Result<T, Abort>;

static EOF_KIND: TokenKind = TokenKind::Eof;

pub(crate) struct Parser {
    pub file: String,
    pub src_len: u32,
    tokens: Vec<Token>,
    pub pos: usize,
    pub ids: NodeIdGen,
    pub diags: Vec<Diagnostic>,
    pub depth: u32,
    pub no_struct: bool,
    pub in_assoc: bool,
    pub fatal: bool,
    pub work: usize,
    /// Độ sâu lớn nhất đã chạm (kiểm chứng luật độ sâu: semantics §26).
    pub max_depth: u32,
    /// V3-16: chiều cao (có trọng số: mỗi `enter` + mỗi mắt xích chuỗi) của cây con vừa phân tích, trong phạm vi hiện tại.
    pub hw: u32,
    hw_stack: Vec<u32>,
    last_error_pos: Option<usize>,
    prev_end: u32,
    /// edition của ngôn ngữ (ADR-P2-01): quyết định các cú pháp chỉ có từ edition ≥ 2 (đặt sau `new`)
    pub edition: u32,
    /// Ký tự đầu tiên khác khoảng trắng của mỗi dòng: `(vị trí byte, cột)` (đặt sau `new`; rỗng thì không đoán `}` thiếu).
    pub line_heads: Vec<(u32, u32)>,
    /// Thụt lề của dòng mở khối đang phân tích.
    pub block_indent: Option<u32>,
}

const SELF_OUTSIDE_IMPL: &str = "`self` chỉ được làm tham số đầu của hàm trong `⊏`/`⊐`";

impl Parser {
    pub fn new(file_id: gt_span::FileId, file: &str, src_len: usize, tokens: Vec<Token>) -> Parser {
        Parser {
            file: file.to_string(),
            src_len: u32::try_from(src_len).unwrap_or(u32::MAX),
            tokens,
            pos: 0,
            ids: NodeIdGen::new(file_id),
            diags: Vec::new(),
            depth: 0,
            no_struct: false,
            in_assoc: false,
            fatal: false,
            work: 0,
            max_depth: 0,
            hw: 0,
            hw_stack: Vec::new(),
            last_error_pos: None,
            line_heads: Vec::new(),
            block_indent: None,
            prev_end: 0,
            edition: 1,
        }
    }

    // ---------- con trỏ token ----------

    pub fn tok(&self) -> &TokenKind {
        if self.fatal {
            return &EOF_KIND;
        }
        self.tokens.get(self.pos).map_or(&EOF_KIND, |t| &t.kind)
    }

    pub fn peek_kind(&self, n: usize) -> &TokenKind {
        if self.fatal {
            return &EOF_KIND;
        }
        self.tokens.get(self.pos + n).map_or(&EOF_KIND, |t| &t.kind)
    }

    pub fn at(&self, k: &TokenKind) -> bool {
        std::mem::discriminant(self.tok()) == std::mem::discriminant(k)
    }

    pub fn peek_is(&self, n: usize, k: &TokenKind) -> bool {
        std::mem::discriminant(self.peek_kind(n)) == std::mem::discriminant(k)
    }

    pub fn at_eof(&self) -> bool {
        matches!(self.tok(), TokenKind::Eof)
    }

    /// Span của token hiện tại (rỗng ở cuối tệp).
    pub fn span_here(&self) -> Span {
        if self.fatal {
            return Span::new(self.src_len, self.src_len);
        }
        self.tokens
            .get(self.pos)
            .map_or(Span::new(self.src_len, self.src_len), |t| t.span)
    }

    pub fn start(&self) -> u32 {
        self.span_here().start
    }

    pub fn span_from(&self, start: u32) -> Span {
        Span::new(start, self.prev_end.max(start))
    }

    /// Tiêu thụ token hiện tại, trả về span của nó. Không đi quá `Eof`.
    pub fn bump(&mut self) -> Span {
        self.work += 1;
        let span = self.span_here();
        if !self.fatal
            && !matches!(
                self.tokens.get(self.pos).map(|t| &t.kind),
                Some(TokenKind::Eof) | None
            )
        {
            self.pos += 1;
            self.prev_end = span.end;
        }
        span
    }

    pub fn eat(&mut self, k: &TokenKind) -> bool {
        if self.at(k) {
            self.bump();
            true
        } else {
            false
        }
    }

    pub fn expect(&mut self, k: &TokenKind, what: &str) -> PResult<Span> {
        if self.at(k) {
            Ok(self.bump())
        } else {
            Err(self.expected(what))
        }
    }

    // ---------- NodeId ----------

    pub fn id(&mut self) -> NodeId {
        match self.ids.next_id() {
            Some(id) => id,
            None => {
                self.depth_error("cây AST quá lớn (hết NodeId)");
                NodeId::new(self.ids.file(), u32::MAX)
            }
        }
    }

    // ---------- lỗi ----------

    fn push_diag(&mut self, code: &str, span: Span, msg: String) {
        let c = Code::parse_or_internal(code);
        self.diags.push(Diagnostic::new(c, &self.file, span, msg));
    }

    /// Cú pháp chỉ có từ edition 2 gặp ở edition 1: báo đúng lý do rồi ĐỌC TIẾP như edition 2 (không kéo theo lỗi giả; lỗi này đã làm chương trình đỏ).
    pub(crate) fn require_edition_2(&mut self, span: Span, what: &str) {
        if self.edition < 2 {
            let msg = format!(
                "{what} thuộc edition 2; dùng `--edition=2` hoặc đặt `edition = 2` trong `rig.toml`"
            );
            let _ = self.error_at(span, msg);
        }
    }

    /// Báo lỗi cú pháp E0101 tại `span`. Im lặng nếu: đã dừng vì độ sâu, token hiện tại là `UNKNOWN`
    /// (lexer đã báo), hoặc đã có lỗi tại cùng vị trí token (tránh lỗi dây chuyền).
    pub fn error_at(&mut self, span: Span, msg: String) -> Abort {
        self.work += 1;
        let silent = self.fatal
            || matches!(self.tok(), TokenKind::Unknown)
            // "gặp hết tệp" sau một lỗi khác gần như luôn là hệ quả của việc khôi phục
            || (matches!(self.tok(), TokenKind::Eof) && !self.diags.is_empty())
            || self.last_error_pos == Some(self.pos);
        if !silent {
            self.last_error_pos = Some(self.pos);
            self.push_diag("E0101", span, msg);
        }
        Abort
    }

    /// Trạng thái để quay lui đúng một lần ở chỗ `x as T <` (Q16c).
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            pos: self.pos,
            diags: self.diags.len(),
        }
    }

    /// Sau khi `parse_type` sau `as` thất bại: nếu kiểu là đường dẫn (có thể sau `&`/`&!`) theo sau bởi `<`, thì đây là quy tắc
    /// `x as T < y` (Q16c). Thay các chẩn đoán vừa phát bằng MỘT E0101 trỏ vào `<`, kèm gợi ý machine-applicable bọc
    /// `(x as T)` (hai edit: `(` ở đầu vế trái của phép ép kiểu, `)` ngay sau kiểu). Trả `false` (không đổi gì) nếu không khớp.
    pub fn explain_cast_lt(&mut self, snap: &Snapshot, lhs_start: u32) -> bool {
        if self.fatal {
            return false;
        }
        let mut i = snap.pos;
        while matches!(
            self.tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Borrow | TokenKind::BorrowMut)
        ) {
            i += 1;
        }
        if !matches!(
            self.tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::Ident(_))
        ) {
            return false;
        }
        i += 1;
        while matches!(
            self.tokens.get(i).map(|t| &t.kind),
            Some(TokenKind::ColonColon)
        ) && matches!(
            self.tokens.get(i + 1).map(|t| &t.kind),
            Some(TokenKind::Ident(_))
        ) {
            i += 2;
        }
        let (Some(lt), Some(last)) = (self.tokens.get(i), self.tokens.get(i - 1)) else {
            return false;
        };
        if lt.kind != TokenKind::Lt {
            return false;
        }
        let (lt_span, ty_end) = (lt.span, last.span.end);
        // Thử: gợi ý chỉ "machine-applicable" khi phần sau `<` thật sự parse được thành biểu thức (vế phải của phép so sánh)
        let (err_pos, err_last) = (self.pos, self.last_error_pos);
        let saved = self.diags.split_off(snap.diags);
        self.pos = i + 1;
        self.last_error_pos = None;
        let rhs_ok = self.parse_expr().is_ok() && self.diags.len() == snap.diags && !self.fatal;
        self.diags.truncate(snap.diags);
        self.pos = err_pos;
        if !rhs_ok {
            self.diags.extend(saved);
            self.last_error_pos = err_last;
            return false;
        }
        if let Ok(code) = Code::parse("E0101") {
            self.diags.push(
                Diagnostic::new(
                    code,
                    &self.file,
                    lt_span,
                    "`as T <`: `<` sau kiểu mở danh sách tham số kiểu; bọc phép ép kiểu trong ngoặc: `(x as T) < y`".to_string(),
                )
                .with_span_label("đọc là tham số kiểu của kiểu đứng trước")
                .with_suggestion(Suggestion::new(
                    "bọc phép ép kiểu trong ngoặc",
                    Applicability::MachineApplicable,
                    vec![
                        Edit::new(Span::new(lhs_start, lhs_start), "("),
                        Edit::new(Span::new(ty_end, ty_end), ")"),
                    ],
                )),
            );
        }
        self.last_error_pos = Some(self.pos);
        true
    }

    /// `mut x ≔ …` (kiểu Rust/Swift): `mut` bị đọc thành mẫu, rồi thiếu `≔` ở tên biến.
    pub(crate) fn reject_mut_binding(&mut self) -> PResult<()> {
        if matches!(self.tok(), TokenKind::Ident(_))
            && let Some(Token {
                kind: TokenKind::Ident(word),
                span,
            }) = self.pos.checked_sub(1).and_then(|i| self.tokens.get(i))
            && matches!(word.as_str(), "mut" | "var")
        {
            let (word, span) = (word.clone(), *span);
            return Err(self.error_at(
                span,
                format!(r"gặp `{word}`: biến đổi được viết `μx ≔ e;` (`\mut x := e;`)"),
            ));
        }
        Ok(())
    }

    pub fn expected_stmt_end(&mut self, start: u32) -> Abort {
        use TokenKind::*;
        if let Some(Token {
            kind: Ident(w),
            span,
        }) = self.pos.checked_sub(1).and_then(|i| self.tokens.get(i))
            && span.start == start
        {
            // `let x = …` : lexer đã báo lỗi tại token không hợp lệ.
            if w == "let" && matches!(self.tok(), Ident(_)) && self.peek_is(1, &Unknown) {
                self.bump();
                return Abort;
            }
            let hint = match w.as_str() {
                "let" if matches!(self.tok(), Ident(n) if n == "mut") => {
                    "bỏ `let mut`, viết `μx ≔ e;` (`\\mut x := e;`)"
                }
                "let" => "bỏ `let`, viết `x ≔ e;` (`x := e;`)",
                "var" => "dùng `μx ≔ e;` (`\\mut x := e;`)",
                "if" if matches!(self.tok(), Ident(n) if n == "let") => NO_IF_LET,
                "mut" => r"dùng `μ x ≔ e;` (`\mut x := e;`)",
                "match" => r"dùng `⌥ x { _ ↦ e, }` (`\match`)",
                "return" => r"dùng `⏎ e;` (`\ret`)",
                "while" if matches!(self.tok(), Ident(n) if n == "let") => NO_WHILE_LET,
                "while" => r"dùng `⟳ điều_kiện { … }` (`\loop`)",
                "if" => r"dùng `⎇ a { … } ⇝ { … }` (`\if`, `\else`)",
                "vec" if self.at(&Bang) => "dùng mảng `[a, b]` nếu độ dài cố định",
                "println" if self.at(&Bang) => PRINTLN_HINT,
                _ => return self.expected("`;` hoặc `}`"),
            };
            return self.error_at(*span, format!("gặp `{w}`: {hint}"));
        }
        // token xếp theo vị trí: tìm nhị phân, không quét cả tệp cho mỗi lỗi
        let first = self.tokens.partition_point(|t| t.span.start < start);
        if self.tokens.get(first).is_some_and(|t| t.kind == LBrace) {
            return self.expected("`;` hoặc `}` (khối `{ … }` đứng riêng cũng cần `;` sau `}`)");
        }
        self.expected("`;` hoặc `}`")
    }

    /// Token hiện tại lặp lại token liền trước, không có khoảng trắng giữa (`>>`, `<<`, `++`).
    fn repeats_previous(&self, previous: &[Token]) -> bool {
        match previous.last() {
            Some(last) => last.kind == *self.tok() && last.span.end == self.span_here().start,
            None => false,
        }
    }

    /// `name` viết liền token hiện tại (`assert!`, `b'a'` của Rust); `ƒ assert ! ∅` chỉ là thiếu `()`.
    fn glued(&self, previous: &[Token], name: &str) -> bool {
        match previous.last() {
            Some(Token {
                kind: TokenKind::Ident(w),
                span,
            }) => w == name && span.end == self.span_here().start,
            Some(_) | None => false,
        }
    }

    pub fn expected(&mut self, what: &str) -> Abort {
        use TokenKind::*;
        let found = describe(self.tok());
        let previous = self.tokens.get(..self.pos).unwrap_or_default();
        if let [
            ..,
            Token { kind: Borrow, span },
            Token {
                kind: Ident(word), ..
            },
        ] = previous
            && word == "mut"
            && matches!(self.tok(), Ident(_) | KwSelfKw | KwSelfTy | LBracket)
        {
            return self.error_at(
                self.span_from(span.start),
                "thay `&mut` bằng `&!`, ví dụ `&!T` hoặc `&!x`".into(),
            );
        }
        // cách viết kiểu của Rust: từ khoá đứng ngay trước chỗ lỗi đã được đọc như một tên
        let before = previous.last().map(|t| &t.kind);
        let rust_type = match (before, self.tok()) {
            (Some(Ident(w)), Ident(_)) if w == "dyn" => {
                "không có `dyn`: trait chỉ dùng tĩnh, viết `<T: Trait>`"
            }
            (Some(Ident(w)), Ident(_)) if w == "impl" => {
                "không có `impl Trait`: viết `<T: Trait>` rồi dùng `&T`"
            }
            (Some(Ident(w)), LParen) if w == "fn" => "kiểu hàm viết `ƒ(A) → B ! ∅`",
            (_, Ident(w)) if w == "type" && what.starts_with('`') && what.contains('ƒ') => {
                "không có kiểu kết hợp trong `⊏`/`⊐`"
            }
            _ => "",
        };
        if !rust_type.is_empty() {
            return self.error_at(self.span_here(), format!("gặp {found}: {rust_type}"));
        }
        if what == "`{`"
            && let [
                ..,
                Token {
                    kind: Ident(word),
                    span,
                },
            ] = previous
            && word == "let"
        {
            return self.error_at(*span, NO_IF_LET.into());
        }
        if what == "`{`" && *self.tok() == Walrus {
            // `⎇ Some(x) ≔ o {`: thói quen `if let` / `while let`
            let looped = previous
                .iter()
                .rev()
                .find_map(|t| match &t.kind {
                    KwIf => Some(false),
                    LoopSym => Some(true),
                    _ => None,
                })
                .unwrap_or(false);
            // `mẫu(x) ≔ e` mới chắc là thói quen `if let`; `x ≔ 1` thường là gõ nhầm `==`
            let pattern = matches!(previous.last().map(|t| &t.kind), Some(RParen));
            let hint = if !pattern {
                "so sánh bằng viết `a == b`; muốn khớp mẫu thì viết `⌥ x { … }`"
            } else if looped {
                NO_WHILE_LET
            } else {
                NO_IF_LET
            };
            return self.error_at(self.span_here(), format!("gặp {found}: {hint}"));
        }
        if what == "`{`"
            && *self.tok() == LParen
            && let [
                ..,
                Token { kind: KwStruct, .. },
                Token {
                    kind: Ident(name), ..
                },
            ] = previous
        {
            let hint =
                format!("không có struct kiểu tuple: đặt tên trường, `▢ {name} {{ x: u8 }}`");
            return self.error_at(self.span_here(), format!("gặp {found}: {hint}"));
        }
        let after = |word: &str| matches!(before, Some(Ident(w)) if w == word);
        // `word {` rồi tới chỗ lỗi: ngay sau `{` (chờ tên trường) hay sau một tên (chờ `:`)
        let opened_by = |word: &str| match previous {
            [
                ..,
                Token { kind: Ident(w), .. },
                Token { kind: LBrace, .. },
                Token { kind: Ident(_), .. },
            ] => what == "`:`" && w == word,
            [.., Token { kind: Ident(w), .. }, Token { kind: LBrace, .. }] => {
                what == "tên trường" && w == word
            }
            _ => false,
        };
        let hint = match self.tok() {
            Bang if self.glued(previous, "vec") => {
                "không có `vec!`: dùng mảng `[a, b]` nếu độ dài cố định, hoặc `Vec::new(&ar)` rồi `push`"
            }
            Bang if self.glued(previous, "println") => PRINTLN_HINT,
            Ident(word) if what.starts_with("item") => match word.as_str() {
                "pub" if matches!(self.peek_kind(1),Ident(n) if n=="fn") => {
                    r"dùng `◈ ƒ` (`\pub \fn`)"
                }
                "pub" => r"dùng `◈` (`\pub`)",
                "fn" => r"dùng `ƒ` (`\fn`)",
                "struct" => r"dùng `▢` (`\struct`)",
                "enum" => r"dùng `⊔` (`\enum`)",
                "trait" => r"dùng `⊏` (`\trait`)",
                "impl" => r"dùng `⊐` (`\impl`)",
                "mod" => r"dùng `▦` (`\mod`)",
                "use" => r"dùng `⇲` (`\use`)",
                "type" => r"dùng `≡` (`\type`)",
                "const" => r"dùng `□` (`\const`)",
                "static" => r"dùng `■` (`\static`)",
                _ => "",
            },
            Semi if what.starts_with("item") || what == "biểu thức" => "bỏ `;` thừa",
            Bang if self.glued(previous, "assert") => {
                "không có `assert!`: viết điều kiện vào `⊳`/`⊲` của hàm, hoặc `⎇ ¬c { core::exit(1u32) }` (khai `! {div}`)"
            }
            Bang if self.glued(previous, "format") => {
                r#"không có `format!`: viết từng phần ra bằng `out.write_str("x");` và `out.write_u64(n)`"#
            }
            CharLit(_) if self.glued(previous, "b") => {
                "không có `b'a'`: viết số byte, ví dụ `97u8`"
            }
            Ident(i) if i == "if" && after("else") => {
                r"nhánh ngược lại viết `⇝` (`\else`): `⎇ a { … } ⇝ ⎇ b { … } ⇝ { … }`"
            }
            // `} else { e }`: `else {` đã được đọc như đầu một giá trị struct
            _ if opened_by("else") => ELSE_HINT,
            _ if what == "`:`" && opened_by("loop") => {
                r"vòng không điều kiện viết `⟳ { … }` (`\loop`), không phải `loop`"
            }
            Ident(w) if w == "else" => ELSE_HINT,
            // chỉ trong đầu vòng `⟳`: `⎇ x in xs` là phép thử phần tử, không phải vòng
            KwIn if what == "`{`"
                && matches!(
                    previous
                        .iter()
                        .rev()
                        .find(|t| !matches!(t.kind, Ident(_) | Comma | LParen | RParen | Borrow)),
                    Some(Token { kind: LoopSym, .. })
                ) =>
            {
                r"`⟳` chỉ nhận một tên trước `in`: viết `⟳ i in 0usize..xs.len() { x ≔ xs[i]; … }`"
            }
            LBracket if what == "pattern" => {
                "chưa có mẫu lát: xét `xs.len()` trước rồi đọc `xs[i]`"
            }
            Borrow if what == "pattern" => "mẫu không có `&`: bỏ `&`, đọc giá trị bằng `*x`",
            Comma | RBrace if what == "`:`" && matches!(before, Some(Ident(_))) => {
                "thiếu `:` sau tên: khi khai báo thì viết kiểu `a: u64`, khi dựng giá trị thì viết đủ `a: a`"
            }
            Ident(_) if what == "`:`" && after("pub") => {
                r"trường công khai viết `◈ a: u8` (`\pub`): bỏ `pub`"
            }
            LBracket if matches!(before, Some(Hash)) => {
                "bỏ `#[derive(...)]`, viết phương thức trong `⊐ T { … }`"
            }
            Ident(w) if w == "where" && (what.starts_with("`!`") || what == "`{`") => {
                "đặt ràng buộc ngay trên tham số kiểu `<T: A>`"
            }
            Pre | Post if what.starts_with("`!`") => {
                r"hợp đồng đặt SAU khai báo hiệu ứng: `… ! ∅ ⊳ điều_kiện { … }` (`\pre`, `\post`)"
            }
            LBrace if what.starts_with("`!`") => {
                "thêm `! ∅` nếu hàm thuần hoặc khai báo `! {io}` nếu dùng I/O"
            }
            Bang if what == "biểu thức" => r"phủ định bằng `¬a` (`\neg a`)",
            Gt if what == "biểu thức" && self.repeats_previous(previous) => {
                "không có toán tử `>>`: dịch bit bằng `shr(a, n)` (u32)"
            }
            Lt if what == "biểu thức" && self.repeats_previous(previous) => {
                "không có toán tử `<<`: dịch bit bằng `shl(a, n)` (u32)"
            }
            Plus if what == "biểu thức" && self.repeats_previous(previous) => {
                "không có `++`: viết `x ← x + 1`"
            }
            KwFor if what == "biểu thức" => r"dùng `⟳ x in xs { … }` (`\loop`)",
            Pipe if self.peek_is(1, &Pipe) => r"dùng `a ∨ b` (`\lor`)",
            Pipe if matches!(self.peek_kind(1), Ident(_))
                && (self.peek_is(2, &Pipe) || what == "biểu thức" && self.peek_is(2, &Comma)) =>
            {
                "viết hàm riêng `ƒ f(x: i32) → i32 ! ∅ { x + 1i32 }`"
            }
            Borrow if self.peek_is(1, &Borrow) => r"dùng `a ∧ b` (`\land`)",
            // tới đây `&`/`|` đứng ở chỗ cần dấu kết thúc: hai dạng `&&`, `||` đã xét ở trên
            Borrow if what.starts_with('`') => "không có toán tử bit `&`: viết `band(a, b)` (u32)",
            Pipe if what.starts_with('`') => "không có toán tử bit `|`: viết `bor(a, b)` (u32)",
            ColonColon if self.peek_is(1, &Lt) => {
                "bỏ `::<T>`, chú thích kiểu kết quả để suy luận kiểu; `T` không có trong tham số hay kiểu trả về thì thêm một tham số mẫu `_mau: T` rồi truyền một giá trị kiểu đó"
            }
            Ident(_) if matches!(what, "`)`" | "`}`") && self.peek_is(1, &Colon) => {
                "dùng `,` giữa các phần tử"
            }
            KwTrue | KwFalse if what == "`)`" => "dùng `,` giữa các đối số",
            _ => "",
        };
        if !hint.is_empty() {
            return self.error_at(self.span_here(), format!("gặp {found}: {hint}"));
        }
        let span = self.span_here();
        let reported = self.diags.len();
        let abort = self.error_at(span, format!("mong đợi {what}, gặp {found}"));
        if matches!(self.tok(), TokenKind::Eof) && what.contains("`}`") {
            self.label_unclosed_brace(reported);
        }
        abort
    }

    /// Hết tệp mà còn thiếu `}`: chỉ thêm `{` không có `}` đóng (ghép ngoặc theo thứ tự, nên là `{` ngoài cùng còn lẻ
    /// khi khối bên trong mới là chỗ thiếu).
    fn label_unclosed_brace(&mut self, reported: usize) {
        let mut open = Vec::new();
        for t in &self.tokens {
            match t.kind {
                TokenKind::LBrace => open.push(t.span),
                TokenKind::RBrace => {
                    open.pop();
                }
                _ => {}
            }
        }
        if let Some(span) = open.pop()
            && self.diags.len() > reported
            && let Some(d) = self.diags.pop()
        {
            self.diags.push(d.with_label(
                &self.file,
                span,
                "`{` này chưa có `}` đóng (nếu khối bên trong thiếu `}`, chỗ thiếu nằm sau đây)",
            ));
        }
    }

    /// Lỗi độ sâu: ĐỎ `E0102`, rồi dừng toàn bộ phân tích (mọi token sau đó coi như hết tệp).
    pub fn depth_error(&mut self, msg: &str) {
        if !self.fatal {
            let span = self.span_here();
            self.push_diag("E0102", span, msg.to_string());
            if let Some(d) = self.diags.last_mut() {
                d.notes.push(DEPTH_HINT.to_string());
            }
            self.fatal = true;
        }
    }

    pub fn enter(&mut self) -> PResult<()> {
        self.work += 1;
        self.depth += 1;
        self.max_depth = self.max_depth.max(self.depth);
        if self.depth > MAX_DEPTH {
            self.depth -= 1;
            self.depth_error(&format!("lồng nhau quá sâu (> {MAX_DEPTH} mức)"));
            return Err(Abort);
        }
        self.hw_stack.push(self.hw);
        self.hw = 0;
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        let saved = self.hw_stack.pop().unwrap_or(0);
        self.hw = saved.max(self.hw.saturating_add(1));
    }

    /// V3-16: bắt đầu đo chiều cao một cây con (trả giá trị cũ để khôi phục bằng `max` ở cuối).
    pub fn hw_begin(&mut self) -> u32 {
        std::mem::replace(&mut self.hw, 0)
    }

    /// V3-16: mắt xích thứ `chain` của một chuỗi (lệch trái) có nhánh trái cao `lhs_h`: độ sâu CÂY tại đó là
    /// `depth + lhs_h + chain`. Trước đây chỉ tính `depth + chain` nên chuỗi nằm trong ngoặc lồng nhau cộng dồn
    /// vượt `MAX_DEPTH` (tràn stack ở pass sau).
    /// V3-16: chiều cao cây của một chuỗi lệch trái đã phân tích xong: `chain + max(nhánh trái, argv)` (`argv` = max theo k của `cao(nhánh k) + 1 - k`,
    /// vì nút thứ k của chuỗi cách gốc `chain - k` mức). Vượt `MAX_DEPTH` (cùng `depth` bên trên) ⇒ E0102.
    pub fn chain_height(&mut self, lhs_h: u32, argv: i64, chain: u32) -> PResult<u32> {
        let inner = i64::from(lhs_h).max(argv).max(0);
        let h = u32::try_from(inner)
            .unwrap_or(u32::MAX)
            .saturating_add(chain);
        if chain > 0 {
            self.chain_check(h)?;
        }
        Ok(h)
    }

    pub fn chain_check_h(&mut self, lhs_h: u32, chain: u32) -> PResult<()> {
        self.chain_check(lhs_h.saturating_add(chain))
    }

    /// Chuỗi toán tử/postfix tạo cây lệch trái: độ sâu cây = độ lồng + độ dài chuỗi.
    pub fn chain_check(&mut self, chain: u32) -> PResult<()> {
        let total = self.depth.saturating_add(chain);
        if total <= MAX_DEPTH {
            self.max_depth = self.max_depth.max(total);
        }
        if total > MAX_DEPTH {
            self.depth_error(&format!(
                "chuỗi toán tử/postfix quá dài (> {MAX_DEPTH} mức)"
            ));
            return Err(Abort);
        }
        Ok(())
    }

    // ---------- khôi phục lỗi ----------

    /// Bỏ qua token tới ranh giới câu lệnh: tiêu thụ `;`, hoặc dừng TRƯỚC `}` đóng khối. `from` là vị trí token đầu của câu
    /// lệnh hỏng: dấu mở đã đọc mà chưa đóng được tính, để `}` của một literal trong câu lệnh không bị coi là `}` của khối.
    /// Luôn tiêu thụ ít nhất một token trừ khi gặp `}`/hết tệp ngay lập tức (người gọi bảo đảm tiến lên).
    pub fn recover_stmt(&mut self, from: usize) {
        let mut open: Vec<TokenKind> = Vec::new();
        let mut braces = 0usize;
        for i in from..self.pos {
            self.work += 1;
            if let Some(t) = self.tokens.get(i) {
                Self::track_delimiter(&t.kind, &mut open, &mut braces);
            }
        }
        loop {
            self.work += 1;
            if braces == 0 && self.at_dedented_item() {
                return;
            }
            match self.tok() {
                TokenKind::Eof => return,
                // `;` trong `( … ` không có `{` nào bên trong: dấu đóng bị thiếu, câu lệnh hết ở đây
                TokenKind::Semi if braces == 0 => {
                    self.bump();
                    return;
                }
                TokenKind::RBrace if braces == 0 => return,
                k => Self::track_delimiter(k, &mut open, &mut braces),
            }
            self.bump();
        }
    }

    /// Cập nhật chồng dấu mở. `}` đóng luôn mọi `(`/`[` còn mở bên trong `{` của nó; `)`/`]` lạc thì bỏ qua.
    fn track_delimiter(k: &TokenKind, open: &mut Vec<TokenKind>, braces: &mut usize) {
        match k {
            TokenKind::LBrace => {
                open.push(TokenKind::LBrace);
                *braces += 1;
            }
            TokenKind::LParen | TokenKind::LBracket => open.push(k.clone()),
            TokenKind::RBrace if *braces > 0 => {
                while let Some(top) = open.pop() {
                    if top == TokenKind::LBrace {
                        break;
                    }
                }
                *braces -= 1;
            }
            TokenKind::RParen if open.last() == Some(&TokenKind::LParen) => {
                open.pop();
            }
            TokenKind::RBracket if open.last() == Some(&TokenKind::LBracket) => {
                open.pop();
            }
            _ => {}
        }
    }

    /// Thụt lề của dòng chứa vị trí `at`.
    pub fn indent_of(&self, at: u32) -> Option<u32> {
        let i = self.line_heads.partition_point(|&(p, _)| p <= at);
        self.line_heads.get(i.checked_sub(1)?).map(|&(_, c)| c)
    }

    /// Token hiện tại mở một khai báo, đứng đầu dòng và không thụt sâu hơn dòng mở khối đang phân tích: khối đó thiếu `}`
    /// (khai báo không đứng được trong khối).
    pub fn at_dedented_item(&self) -> bool {
        let Some(indent) = self.block_indent else {
            return false;
        };
        if !matches!(
            self.tok(),
            TokenKind::KwFn
                | TokenKind::KwStruct
                | TokenKind::KwEnum
                | TokenKind::KwTrait
                | TokenKind::KwImpl
                | TokenKind::KwPub
                | TokenKind::KwConst
                | TokenKind::KwStatic
        ) {
            return false;
        }
        let at = self.start();
        self.line_heads
            .binary_search_by_key(&at, |&(p, _)| p)
            .is_ok_and(|i| self.line_heads[i].1 <= indent)
    }

    /// Bỏ qua tới dấu `,` (tiêu thụ) hoặc `}` (dừng trước) ở độ sâu 0 — dùng cho nhánh `match`.
    pub fn recover_arm(&mut self) {
        let mut depth: i32 = 0;
        loop {
            self.work += 1;
            match self.tok() {
                TokenKind::Eof => return,
                TokenKind::Comma if depth == 0 => {
                    self.bump();
                    return;
                }
                TokenKind::RBrace if depth == 0 => return,
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket => depth += 1,
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => {
                    depth = (depth - 1).max(0)
                }
                _ => {}
            }
            self.bump();
        }
    }

    fn is_item_start(k: &TokenKind) -> bool {
        matches!(
            k,
            TokenKind::KwFn
                | TokenKind::KwStruct
                | TokenKind::KwEnum
                | TokenKind::KwTrait
                | TokenKind::KwImpl
                | TokenKind::KwMod
                | TokenKind::KwUse
                | TokenKind::KwPub
                | TokenKind::KwType
                | TokenKind::KwConst
                | TokenKind::KwStatic
                | TokenKind::Hash
                | TokenKind::DocComment(_)
        )
    }

    /// Bỏ qua tới ranh giới item: sau khi đóng hết `{…}` của item hỏng, sau `;` ở độ sâu 0, hoặc trước từ khoá mở item kế tiếp.
    /// Luôn tiêu thụ ít nhất một token (trừ hết tệp).
    pub fn recover_item(&mut self) {
        let mut depth: i32 = 0;
        let mut first = true;
        loop {
            self.work += 1;
            let k = self.tok();
            if matches!(k, TokenKind::Eof) {
                return;
            }
            if depth == 0 && !first && Self::is_item_start(k) {
                return;
            }
            let is_open = matches!(
                k,
                TokenKind::LBrace | TokenKind::LParen | TokenKind::LBracket
            );
            let is_close = matches!(
                k,
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket
            );
            let is_rbrace = matches!(k, TokenKind::RBrace);
            let is_semi = matches!(k, TokenKind::Semi);
            if is_open {
                depth += 1;
            } else if is_close {
                depth = (depth - 1).max(0);
            }
            self.bump();
            first = false;
            if depth == 0 && (is_rbrace || is_semi) {
                return;
            }
        }
    }

    // ---------- chương trình & item ----------

    pub fn parse_program(&mut self) -> Program {
        let mut items = Vec::new();
        self.parse_items_until(&mut items, false);
        let id = self.id();
        Program {
            id,
            span: Span::new(0, self.src_len),
            items,
        }
    }

    /// Vòng lặp item dùng chung cho tệp và `▦ { … }`. `in_mod`: dừng ở `}` đóng.
    fn parse_items_until(&mut self, items: &mut Vec<Item>, in_mod: bool) {
        // Sau một item hỏng, phần còn lại của thân nó không phải item: bỏ qua lặng cho tới từ khoá mở item,
        // không báo "mong đợi item" cho từng câu lệnh. Chỉ bỏ bớt lỗi dây chuyền: lỗi gốc đã được báo.
        let mut broken = false;
        loop {
            self.work += 1;
            if self.at_eof() || (in_mod && matches!(self.tok(), TokenKind::RBrace)) {
                return;
            }
            let before = self.pos;
            if broken && !Self::is_item_start(self.tok()) {
                self.recover_item();
            } else {
                let reported = self.diags.len();
                match self.parse_item() {
                    Ok(i) => items.push(i),
                    Err(_) => {
                        // phương thức của `⊏`/`⊐` vừa hỏng lộ ra ngoài thành `ƒ` rời: `self` ở đó là hệ quả
                        if broken
                            && self.diags[reported..]
                                .iter()
                                .all(|d| d.message == SELF_OUTSIDE_IMPL)
                        {
                            self.diags.truncate(reported);
                        }
                        broken = true;
                        self.recover_item();
                    }
                }
            }
            if self.pos == before {
                self.bump();
            }
        }
    }

    pub fn parse_ident(&mut self, what: &str) -> PResult<Ident> {
        if let TokenKind::Ident(name) = self.tok() {
            let name = name.clone();
            let span = self.bump();
            let id = self.id();
            Ok(Ident { id, span, name })
        } else {
            Err(self.expected(what))
        }
    }

    fn parse_docs(&mut self) -> Vec<DocComment> {
        let mut docs = Vec::new();
        while let TokenKind::DocComment(text) = self.tok() {
            let text = text.clone();
            let span = self.bump();
            let id = self.id();
            docs.push(DocComment { id, span, text });
        }
        docs
    }

    fn parse_attribute(&mut self) -> PResult<Attribute> {
        let start = self.start();
        self.expect(&TokenKind::Hash, "`#`")?;
        let name = self.parse_ident("tên thuộc tính")?;
        let mut args = Vec::new();
        if self.eat(&TokenKind::LParen) {
            loop {
                if self.at(&TokenKind::RParen) {
                    break;
                }
                let astart = self.start();
                let kind = match self.tok() {
                    TokenKind::Ident(s) => AttrArgKind::Ident(s.clone()),
                    TokenKind::StrLit(s) => AttrArgKind::Str(s.clone()),
                    _ => return Err(self.expected("đối số thuộc tính (tên hoặc chuỗi)")),
                };
                self.bump();
                let id = self.id();
                args.push(AttrArg {
                    id,
                    span: self.span_from(astart),
                    kind,
                });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, "`)`")?;
        }
        let id = self.id();
        Ok(Attribute {
            id,
            span: self.span_from(start),
            name,
            args,
        })
    }

    pub fn parse_item(&mut self) -> PResult<Item> {
        let start = self.start();
        let docs = self.parse_docs();
        let mut attrs = Vec::new();
        while self.at(&TokenKind::Hash) {
            attrs.push(self.parse_attribute()?);
        }
        let vis = if self.eat(&TokenKind::KwPub) {
            Visibility::Public
        } else {
            Visibility::Private
        };
        let kind = match self.tok() {
            TokenKind::KwFn => {
                let sig = self.parse_fn_sig()?;
                let body = self.parse_block()?;
                ItemKind::Fn(FnItem { sig, body })
            }
            TokenKind::KwStruct => self.parse_struct()?,
            TokenKind::KwEnum => self.parse_enum()?,
            TokenKind::KwTrait => self.parse_trait()?,
            TokenKind::KwImpl => self.parse_impl()?,
            TokenKind::KwMod => self.parse_mod()?,
            TokenKind::KwUse => self.parse_use()?,
            TokenKind::KwType => self.parse_type_alias()?,
            TokenKind::KwConst => {
                let (name, ty, value) = self.parse_const_like("`□`")?;
                ItemKind::Const(ConstItem { name, ty, value })
            }
            TokenKind::KwStatic => {
                let (name, ty, value) = self.parse_const_like("`■`")?;
                ItemKind::Static(StaticItem { name, ty, value })
            }
            _ => {
                let what = if docs.is_empty() && attrs.is_empty() && vis == Visibility::Private {
                    "item (`ƒ`, `▢`, `⊔`, `⊏`, `⊐`, `▦`, `⇲`, `≡`, `□`, `■`)"
                } else {
                    "item sau doc comment/thuộc tính/`◈`"
                };
                return Err(self.expected(what));
            }
        };
        let id = self.id();
        Ok(Item {
            id,
            span: self.span_from(start),
            docs,
            attrs,
            vis,
            kind,
        })
    }

    fn parse_generics_opt(&mut self) -> PResult<Option<Generics>> {
        if !self.at(&TokenKind::Lt) {
            return Ok(None);
        }
        let start = self.start();
        self.bump();
        let mut params = Vec::new();
        loop {
            if self.at(&TokenKind::Gt) {
                break;
            }
            let pstart = self.start();
            let kind = if let TokenKind::Lifetime(name) = self.tok() {
                let name = name.clone();
                let span = self.bump();
                let id = self.id();
                GenericParamKind::Lifetime(Lifetime { id, span, name })
            } else {
                let name = self.parse_ident("tên tham số kiểu")?;
                let mut bounds = Vec::new();
                if self.eat(&TokenKind::Colon) {
                    bounds.push(self.parse_path(false)?);
                    while self.eat(&TokenKind::Plus) {
                        bounds.push(self.parse_path(false)?);
                    }
                }
                GenericParamKind::Type { name, bounds }
            };
            let id = self.id();
            params.push(GenericParam {
                id,
                span: self.span_from(pstart),
                kind,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Gt, "`>`")?;
        let id = self.id();
        Ok(Some(Generics {
            id,
            span: self.span_from(start),
            params,
        }))
    }

    pub fn parse_effects(&mut self) -> PResult<Effects> {
        let start = self.start();
        self.expect(&TokenKind::Bang, "`!` (khai báo hiệu ứng là bắt buộc)")?;
        let kind = if self.eat(&TokenKind::EmptySet) {
            EffectsKind::Pure
        } else if self.eat(&TokenKind::LBrace) {
            let mut effects = Vec::new();
            loop {
                if self.at(&TokenKind::RBrace) {
                    break;
                }
                let estart = self.start();
                let name = self.parse_ident("tên hiệu ứng")?;
                let arg = if self.eat(&TokenKind::LParen) {
                    let mut a = self.parse_ident("tham số hiệu ứng")?;
                    if self.at(&TokenKind::ColonColon)
                        && matches!(self.peek_kind(1), TokenKind::Ident(_))
                    {
                        let span = self.span_here();
                        let mut path = a.name.clone();
                        while self.at(&TokenKind::ColonColon)
                            && matches!(self.peek_kind(1), TokenKind::Ident(_))
                        {
                            self.bump();
                            a = self.parse_ident("tên")?;
                            path.push_str("::");
                            path.push_str(&a.name);
                        }
                        self.push_diag(
                            "E0101",
                            span,
                            format!(
                                "tham số hiệu ứng phải là tên đơn; dùng `⇲ {path}` rồi `{}({})`",
                                name.name, a.name
                            ),
                        );
                    }
                    self.expect(&TokenKind::RParen, "`)`")?;
                    Some(a)
                } else {
                    None
                };
                let id = self.id();
                effects.push(Effect {
                    id,
                    span: self.span_from(estart),
                    name,
                    arg,
                });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RBrace, "`}`")?;
            EffectsKind::Set(effects)
        } else {
            return Err(self.expected("`∅` hoặc `{hiệu ứng, …}`"));
        };
        let id = self.id();
        Ok(Effects {
            id,
            span: self.span_from(start),
            kind,
        })
    }

    fn parse_param(&mut self, first: bool) -> PResult<Param> {
        let start = self.start();
        let self_kind = match (self.tok(), self.peek_kind(1)) {
            (TokenKind::KwSelfKw, _) => Some((SelfKind::Value, 1)),
            (TokenKind::Borrow, TokenKind::KwSelfKw) => Some((SelfKind::Ref, 2)),
            (TokenKind::BorrowMut, TokenKind::KwSelfKw) => Some((SelfKind::RefMut, 2)),
            _ => None,
        };
        let kind = if let Some((sk, n)) = self_kind {
            if !(first && self.in_assoc) {
                let span = self.span_here();
                return Err(self.error_at(span, SELF_OUTSIDE_IMPL.to_string()));
            }
            for _ in 0..n {
                self.bump();
            }
            ParamKind::SelfParam(sk)
        } else {
            let mutable = self.eat(&TokenKind::KwMut);
            if mutable && first && self.in_assoc && self.at(&TokenKind::KwSelfKw) {
                let span = self.span_here();
                return Err(self.error_at(
                    span,
                    "`μself` không viết được: khai `self` rồi trong thân gán `μb ≔ self;` và sửa `b`"
                        .to_string(),
                ));
            }
            let name = self.parse_ident("tên tham số")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            ParamKind::Named { mutable, name, ty }
        };
        let id = self.id();
        Ok(Param {
            id,
            span: self.span_from(start),
            kind,
        })
    }

    // Phục hồi trong danh sách, giữ lỗi đầu tiên kể cả khi mọi dấu phân cách đều sai.
    fn list_separator(&mut self, reported: &mut bool) -> bool {
        if !self.at(&TokenKind::Semi) {
            return self.eat(&TokenKind::Comma);
        }
        if !*reported {
            self.error_at(
                self.span_here(),
                "gặp `;`: dùng `,` để phân cách các phần tử".into(),
            );
            *reported = true;
        }
        self.bump();
        true
    }

    /// `ƒ tên<…>(tham số) → kiểu ! hiệu_ứng ⊳ … ⊲ …` (không gồm thân hay `;`).
    fn parse_fn_sig(&mut self) -> PResult<FnSig> {
        if self.in_assoc && self.at(&TokenKind::KwPub) && self.peek_is(1, &TokenKind::KwFn) {
            self.error_at(
                self.span_here(),
                format!(
                    "bỏ {} trước phương thức, viết `ƒ f(&self) ! ∅`",
                    describe(self.tok())
                ),
            );
            self.bump();
        }
        self.expect(&TokenKind::KwFn, "`ƒ`")?;
        let name = self.parse_ident("tên hàm")?;
        let generics = self.parse_generics_opt()?;
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut reported = false;
        let mut params = Vec::new();
        loop {
            if self.at(&TokenKind::RParen) {
                break;
            }
            let first = params.is_empty();
            params.push(self.parse_param(first)?);
            if !self.list_separator(&mut reported) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        let ret = if self.eat(&TokenKind::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        let effects = self.parse_effects()?;
        let mut contracts = Vec::new();
        while matches!(
            self.tok(),
            TokenKind::Pre | TokenKind::Post | TokenKind::Dec
        ) {
            let cstart = self.start();
            let ckind = match self.tok() {
                TokenKind::Pre => ContractKind::Pre,
                TokenKind::Post => ContractKind::Post,
                _ => ContractKind::Variant,
            };
            self.bump();
            let expr = self.parse_expr_ns()?;
            let id = self.id();
            contracts.push(Contract {
                id,
                span: self.span_from(cstart),
                kind: ckind,
                expr,
            });
        }
        Ok(FnSig {
            name,
            generics,
            params,
            ret,
            effects,
            contracts,
        })
    }

    fn parse_struct(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.parse_ident("tên struct")?;
        let generics = self.parse_generics_opt()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut reported = false;
        let mut fields = Vec::new();
        loop {
            if self.at(&TokenKind::RBrace) {
                break;
            }
            let fstart = self.start();
            let docs = self.parse_docs();
            let vis = if self.eat(&TokenKind::KwPub) {
                Visibility::Public
            } else {
                Visibility::Private
            };
            let fname = self.parse_ident("tên trường")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type()?;
            let id = self.id();
            fields.push(FieldDef {
                id,
                span: self.span_from(fstart),
                docs,
                vis,
                name: fname,
                ty,
            });
            if !self.list_separator(&mut reported) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ItemKind::Struct(StructItem {
            name,
            generics,
            fields,
        }))
    }

    fn parse_enum(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.parse_ident("tên enum")?;
        let generics = self.parse_generics_opt()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let mut reported = false;
        let mut variants = Vec::new();
        loop {
            if self.at(&TokenKind::RBrace) {
                break;
            }
            let vstart = self.start();
            let docs = self.parse_docs();
            let vname = self.parse_ident("tên biến thể")?;
            let mut fields = Vec::new();
            if self.at(&TokenKind::LBrace) {
                self.named_variant_fields();
            } else if self.eat(&TokenKind::LParen) {
                loop {
                    if self.at(&TokenKind::RParen) {
                        break;
                    }
                    fields.push(self.parse_type()?);
                    if !self.list_separator(&mut reported) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "`)`")?;
            }
            let id = self.id();
            variants.push(Variant {
                id,
                span: self.span_from(vstart),
                docs,
                name: vname,
                fields,
            });
            if !self.list_separator(&mut reported) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ItemKind::Enum(EnumItem {
            name,
            generics,
            variants,
        }))
    }

    /// `V { a: T }`: chưa có trong ngôn ngữ. Báo MỘT lỗi kèm cách viết, rồi bỏ qua cả nhóm ngoặc để không sinh lỗi dây chuyền.
    fn named_variant_fields(&mut self) {
        let span = self.span_here();
        self.error_at(
            span,
            "biến thể có trường đặt tên chưa có: viết `V(T1, T2)`, hoặc khai `▢ S { … }` rồi `V(S)`"
                .into(),
        );
        let mut depth = 0usize;
        loop {
            if self.at(&TokenKind::LBrace) {
                depth += 1;
            } else if self.at(&TokenKind::RBrace) {
                depth = depth.saturating_sub(1);
            }
            self.bump();
            if depth == 0 || self.at(&TokenKind::Eof) {
                break;
            }
        }
    }

    fn parse_trait(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.parse_ident("tên trait")?;
        let generics = self.parse_generics_opt()?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let saved = std::mem::replace(&mut self.in_assoc, true);
        let mut members = Vec::new();
        let r = (|| -> PResult<()> {
            loop {
                if self.at(&TokenKind::RBrace) {
                    break;
                }
                let mstart = self.start();
                let docs = self.parse_docs();
                let sig = self.parse_fn_sig()?;
                let body = if self.at(&TokenKind::LBrace) {
                    self.require_edition_2(self.span_here(), "thân mặc định của phương thức trait");
                    Some(self.parse_block()?)
                } else {
                    self.expect(&TokenKind::Semi, "`;` sau chữ ký trong trait")?;
                    None
                };
                let default = body.map(|body| {
                    Box::new(FnItem {
                        sig: sig.clone(),
                        body,
                    })
                });
                let id = self.id();
                members.push(TraitMember {
                    id,
                    span: self.span_from(mstart),
                    docs,
                    sig,
                    default,
                });
            }
            Ok(())
        })();
        self.in_assoc = saved;
        r?;
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ItemKind::Trait(TraitItem {
            name,
            generics,
            members,
        }))
    }

    fn parse_impl(&mut self) -> PResult<ItemKind> {
        self.bump();
        let generics = self.parse_generics_opt()?;
        let first_start = self.start();
        let first = self.parse_type()?;
        let (trait_path, self_ty) = if self.eat(&TokenKind::KwFor) {
            let trait_path = match first.kind {
                TypeKind::Path {
                    path,
                    lifetimes,
                    args,
                } if args.is_empty() && lifetimes.is_empty() => path,
                kind => {
                    let span = self.span_from(first_start);
                    let msg = if matches!(kind, TypeKind::Path { .. }) {
                        "trước `for` phải là đường dẫn trait không kèm tham số (`⊐ Tr<…> for X` chưa hỗ trợ)"
                    } else {
                        "trước `for` phải là đường dẫn trait"
                    };
                    return Err(self.error_at(span, msg.to_string()));
                }
            };
            (Some(trait_path), self.parse_type()?)
        } else {
            (None, first)
        };
        self.expect(&TokenKind::LBrace, "`{`")?;
        let saved = std::mem::replace(&mut self.in_assoc, true);
        let mut members = Vec::new();
        let r = (|| -> PResult<()> {
            loop {
                if self.at(&TokenKind::RBrace) {
                    break;
                }
                let mstart = self.start();
                let docs = self.parse_docs();
                let sig = self.parse_fn_sig()?;
                let body = self.parse_block()?;
                let id = self.id();
                members.push(ImplMember {
                    id,
                    span: self.span_from(mstart),
                    docs,
                    func: FnItem { sig, body },
                });
            }
            Ok(())
        })();
        self.in_assoc = saved;
        r?;
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ItemKind::Impl(ImplItem {
            generics,
            trait_path,
            self_ty,
            members,
        }))
    }

    fn parse_mod(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.parse_ident("tên module")?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        self.enter()?;
        let mut items = Vec::new();
        self.parse_items_until(&mut items, true);
        self.leave();
        self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ItemKind::Mod(ModItem { name, items }))
    }

    fn parse_use(&mut self) -> PResult<ItemKind> {
        self.bump();
        let path = self.parse_path_for_use()?;
        let mut names = Vec::new();
        if self.at(&TokenKind::ColonColon) && self.peek_is(1, &TokenKind::LBrace) {
            self.bump();
            self.bump();
            loop {
                names.push(self.parse_ident("tên")?);
                if !self.eat(&TokenKind::Comma) || self.at(&TokenKind::RBrace) {
                    break;
                }
            }
            self.expect(&TokenKind::RBrace, "`}`")?;
        }
        self.expect(&TokenKind::Semi, "`;`")?;
        Ok(ItemKind::Use(UseItem { path, names }))
    }

    fn parse_type_alias(&mut self) -> PResult<ItemKind> {
        self.bump();
        let name = self.parse_ident("tên bí danh kiểu")?;
        let generics = self.parse_generics_opt()?;
        self.expect(&TokenKind::Walrus, "`≔`")?;
        let ty = self.parse_type()?;
        self.expect(&TokenKind::Semi, "`;`")?;
        Ok(ItemKind::TypeAlias(TypeAliasItem { name, generics, ty }))
    }

    fn parse_const_like(&mut self, _what: &str) -> PResult<(Ident, Type, Expr)> {
        self.bump();
        let name = self.parse_ident("tên")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let ty = self.parse_type()?;
        self.expect(&TokenKind::Walrus, "`≔`")?;
        let value = self.parse_expr()?;
        self.expect(&TokenKind::Semi, "`;`")?;
        Ok((name, ty, value))
    }

    // ---------- đường dẫn ----------

    /// `Ident(::Ident)*`, hoặc bắt đầu bằng `Self` (kiểu) / `self` (giá trị, khi `allow_self_value`).
    pub fn parse_path(&mut self, allow_self_value: bool) -> PResult<Path> {
        let start = self.start();
        let mut segments = Vec::new();
        loop {
            let sstart = self.start();
            let kind = match self.tok() {
                TokenKind::Ident(n) => SegmentKind::Name(n.clone()),
                TokenKind::KwSelfTy if segments.is_empty() => SegmentKind::SelfType,
                TokenKind::KwSelfKw if segments.is_empty() && allow_self_value => {
                    SegmentKind::SelfValue
                }
                _ => return Err(self.expected("tên")),
            };
            self.bump();
            let id = self.id();
            segments.push(PathSegment {
                id,
                span: self.span_from(sstart),
                kind,
            });
            if self.at(&TokenKind::ColonColon) && matches!(self.peek_kind(1), TokenKind::Ident(_)) {
                self.bump();
            } else {
                break;
            }
        }
        let id = self.id();
        Ok(Path {
            id,
            span: self.span_from(start),
            segments,
        })
    }

    fn parse_path_for_use(&mut self) -> PResult<Path> {
        // như parse_path nhưng dừng trước `::{`
        self.parse_path(false)
    }
}

#[cfg(test)]
mod push_diag_tests {
    use super::*;

    /// FAIL_OPEN_AUDIT S-C: `push_diag` với mã sai định dạng không được bỏ chẩn đoán.
    #[test]
    fn push_diag_with_a_malformed_code_still_records_a_diagnostic() {
        let mut p = Parser::new(gt_span::FileId::new(0), "t.gt", 0, Vec::new());
        p.push_diag("E01", Span::new(0, 0), "thử".to_string());
        assert_eq!(p.diags.len(), 1, "chẩn đoán bị nuốt");
        assert_eq!(p.diags[0].code.as_str(), "E9901");
    }
}
