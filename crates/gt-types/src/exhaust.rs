//! Vét cạn `⌥` (D6, E0305) — thuật toán ma trận pattern (Maranget) trên IR pattern đã kiểm kiểu.
//! Số nguyên và `char` dùng phân tách khoảng (nên `..0 ↦`, `0..=9 ↦`, `10.. ↦` phủ hết `i32`); `str`, số thực và mọi miền vô hạn
//! khác cần nhánh `_`/tên (ADR-018 §5). Literal không đóng góp vào vét cạn trừ khi lấp đủ miền.
use crate::collect::{AdtKind, Env};
use crate::ty::{IntTy, Ty};

#[derive(Clone, Debug)]
pub enum Pat {
    Wild,
    /// Biến thể của enum: (chỉ số biến thể, các trường con).
    Variant(usize, Vec<Pat>),
    Bool(bool),
    /// Tuple hoặc struct: một hàm tạo duy nhất, các thành phần theo thứ tự.
    Single(Vec<Pat>),
    /// `p | q | …` (edition 2, ADR-P2-11): khai triển thành mỗi alternative một hàng ở `missing` trước khi xét ctor.
    Or(Vec<Pat>),
    /// Khoảng kín `[lo, hi]` trên số nguyên hoặc điểm mã của `char`.
    Range(i128, i128),
    /// Literal thuộc miền vô hạn (`str`, số thực): không bao giờ vét cạn.
    Opaque,
}

#[derive(Clone, Debug, PartialEq)]
enum Ctor {
    Variant(usize),
    Bool(bool),
    Single,
    Range(i128, i128),
}

fn int_domain(ty: &Ty) -> Option<(i128, i128)> {
    match ty {
        Ty::Int(it) => Some((it.min_val(), clamp_u128(it.max_val()))),
        Ty::Char => Some((0, 0x10FFFF)),
        _ => None,
    }
}

fn clamp_u128(v: u128) -> i128 {
    i128::try_from(v).unwrap_or(i128::MAX)
}

/// V4-39c: trần độ sâu đệ quy của `Env::missing` (đo 2026-12-08: corpus/apps/examples/capstone/lib/std sâu nhất 14; E0305 mẫu rộng 30).
const MAX_MATRIX_DEPTH: u32 = 1_000;

/// Số nút được khám phá cho một `⌥`.
const MAX_MATRIX_NODES: usize = 50_000;
/// Tổng số ô (hàng × cột) của các ma trận đã xét: mỗi nút nhân bản ma trận, nên trần này chặn cả thời gian lẫn bộ nhớ.
const MAX_MATRIX_CELLS: usize = 8_000_000;

/// Ngân sách còn lại của một lần kiểm. `hit` = đã hết hoặc quá độ sâu: kết quả KHÔNG phải một phản ví dụ.
struct Limit {
    nodes: usize,
    cells: usize,
    hit: bool,
}

impl Limit {
    fn stop(&mut self) -> Option<Vec<String>> {
        self.hit = true;
        Some(Vec::new())
    }
}

/// Vì sao `⌥` không được nhận là vét cạn.
pub(crate) enum Gap {
    /// một giá trị chưa được nhánh nào phủ
    Value(String),
    /// chưa kiểm xong trong giới hạn: có thể các nhánh vẫn đủ
    OverLimit,
}

impl Env<'_> {
    /// Danh sách ctor đầy đủ của miền hữu hạn; `None` nếu miền vô hạn (chỉ nhánh bắt-mọi-thứ mới phủ).
    fn all_ctors(&self, ty: &Ty, col: &[&Pat]) -> Option<Vec<Ctor>> {
        match ty {
            Ty::Bool => Some(vec![Ctor::Bool(false), Ctor::Bool(true)]),
            Ty::Tuple(_) => Some(vec![Ctor::Single]),
            Ty::Adt(d, _) => match self.db.adts.get(d).map(|a| &a.kind) {
                Some(AdtKind::Struct(_)) => Some(vec![Ctor::Single]),
                Some(AdtKind::Enum(vs)) => Some((0..vs.len()).map(Ctor::Variant).collect()),
                None => None,
            },
            // `u128`: giá trị > `i128::MAX` không biểu diễn được trong `Pat::Range(i128, i128)` ⇒ KHÔNG mô hình hoá miền, coi là vô hạn (chỉ `_`/tên phủ được)
            // thay vì cắt miền (FAIL_OPEN_AUDIT S-B, FB-14). Đánh đổi: `⌥` u128 bằng khoảng kín không bao giờ vét cạn; phải có nhánh `_`.
            Ty::Int(IntTy::U128) => None,
            Ty::Int(_) | Ty::Char => {
                let (min, max) = int_domain(ty)?;
                let mut cuts: Vec<i128> = vec![min];
                for p in col {
                    if let Pat::Range(lo, hi) = p {
                        cuts.push((*lo).clamp(min, max));
                        if *hi < max {
                            cuts.push((*hi + 1).clamp(min, max));
                        }
                    }
                }
                cuts.sort_unstable();
                cuts.dedup();
                let mut out = Vec::new();
                for (i, &lo) in cuts.iter().enumerate() {
                    let hi = cuts.get(i + 1).map_or(max, |n| *n - 1);
                    if lo <= hi {
                        out.push(Ctor::Range(lo, hi));
                    }
                }
                if matches!(ty, Ty::Char) {
                    // miền `char` KHÔNG liền khối: 0xD800–0xDFFF không phải giá trị ⇒ bỏ khe khỏi các ctor (khoảng nằm cạnh khe được tách đôi). Trước đây khe bị
                    // coi là phải phủ ⇒ `⌥` phủ 0..=0xD7FF và 0xE000..=0x10FFFF bị E0305 oan (bảo thủ); nay chính xác hai chiều.
                    const GAP: (i128, i128) = (0xD800, 0xDFFF);
                    let mut cut = Vec::new();
                    for c in out {
                        let Ctor::Range(lo, hi) = c else {
                            cut.push(c);
                            continue;
                        };
                        if lo < GAP.0 {
                            cut.push(Ctor::Range(lo, hi.min(GAP.0 - 1)));
                        }
                        if hi > GAP.1 {
                            cut.push(Ctor::Range(lo.max(GAP.1 + 1), hi));
                        }
                    }
                    out = cut;
                }
                Some(out)
            }
            _ => None,
        }
    }

    fn sub_tys(&self, ty: &Ty, c: &Ctor) -> Vec<Ty> {
        match (ty, c) {
            (Ty::Tuple(v), Ctor::Single) => v.clone(),
            (Ty::Adt(d, args), Ctor::Single) => {
                match self.db.adts.get(d).map(|a| (&a.kind, &a.generics)) {
                    Some((AdtKind::Struct(fs), gens)) => fs
                        .iter()
                        .map(|f| crate::traits::subst_with(&f.ty, gens, args))
                        .collect(),
                    _ => Vec::new(),
                }
            }
            (Ty::Adt(d, args), Ctor::Variant(i)) => {
                match self.db.adts.get(d).map(|a| (&a.kind, &a.generics)) {
                    Some((AdtKind::Enum(vs), gens)) => vs
                        .get(*i)
                        .map(|v| {
                            v.fields
                                .iter()
                                .map(|f| crate::traits::subst_with(f, gens, args))
                                .collect()
                        })
                        .unwrap_or_default(),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// `args`: phản ví dụ của các ô con của hàm tạo `c`.
    fn describe(&self, ty: &Ty, c: &Ctor, args: &[String]) -> String {
        match (ty, c) {
            (_, Ctor::Bool(b)) => b.to_string(),
            (Ty::Tuple(_), Ctor::Single) => format!("({})", args.join(", ")),
            (Ty::Adt(d, _), Ctor::Variant(i)) => match self.db.adts.get(d).map(|a| &a.kind) {
                Some(AdtKind::Enum(vs)) => {
                    let v = &vs[*i];
                    if v.fields.is_empty() {
                        v.name.clone()
                    } else {
                        format!("{}({})", v.name, args.join(", "))
                    }
                }
                _ => "_".to_string(),
            },
            (Ty::Char, Ctor::Range(lo, hi)) => {
                let f = |v: i128| {
                    u32::try_from(v)
                        .ok()
                        .and_then(char::from_u32)
                        .map_or("?".to_string(), |c| format!("{c:?}"))
                };
                if lo == hi {
                    f(*lo)
                } else {
                    format!("{}..={}", f(*lo), f(*hi))
                }
            }
            (Ty::Int(it), Ctor::Range(lo, hi)) => {
                let (min, max) = (it.min_val(), clamp_u128(it.max_val()));
                match (*lo == min, *hi == max) {
                    (true, true) => "_".to_string(),
                    (true, false) => format!("..={hi}"),
                    (false, true) => format!("{lo}.."),
                    (false, false) if lo == hi => lo.to_string(),
                    (false, false) => format!("{lo}..={hi}"),
                }
            }
            _ => "_".to_string(),
        }
    }

    fn specialize(rows: &[Vec<Pat>], c: &Ctor, arity: usize) -> Vec<Vec<Pat>> {
        let mut out = Vec::new();
        for r in rows {
            let (head, rest) = (&r[0], &r[1..]);
            let sub: Option<Vec<Pat>> = match (head, c) {
                (Pat::Wild, _) => Some(vec![Pat::Wild; arity]),
                (Pat::Variant(i, args), Ctor::Variant(j)) if i == j => Some(args.clone()),
                (Pat::Bool(a), Ctor::Bool(b)) if a == b => Some(Vec::new()),
                (Pat::Single(args), Ctor::Single) => Some(args.clone()),
                (Pat::Range(lo, hi), Ctor::Range(clo, chi)) if lo <= clo && chi <= hi => {
                    Some(Vec::new())
                }
                _ => None,
            };
            if let Some(mut s) = sub {
                s.resize(arity, Pat::Wild);
                s.extend(rest.iter().cloned());
                out.push(s);
            }
        }
        out
    }

    /// Có giá trị nào KHÔNG được ma trận phủ? Trả phản ví dụ (mỗi cột một mô tả).
    fn missing(
        &self,
        rows: &[Vec<Pat>],
        tys: &[Ty],
        limit: &mut Limit,
        depth: u32,
    ) -> Option<Vec<String>> {
        let Some((t0, rest_tys)) = tys.split_first() else {
            return rows.is_empty().then(Vec::new);
        };
        // V4-39c: ngân sách nút KHÔNG đủ chặn tràn ngăn xếp (mỗi khung debug > 1 KB, luồng `gt-big-stack` 64 MiB): vượt trần độ sâu đệ quy ⇒ CÙNG kết quả
        // của nhánh hết ngân sách ⇒ E0305 sẵn có (fail-closed; chỉ có thể đổi xanh → E0305, không bao giờ ngược lại).
        if depth > MAX_MATRIX_DEPTH {
            return limit.stop();
        }
        // V3-28: ngân sách tính cả SỐ NÚT khám phá (không chỉ khai triển or-pattern): tuple nhiều cột với nhánh bắt-mọi-thứ cũng nổ 2^k nút.
        // Hết ngân sách ⇒ coi là CHƯA chứng minh vét cạn (fail-closed E0305), không treo trình biên dịch.
        let cells = rows.len().saturating_mul(tys.len());
        if limit.nodes == 0 || cells > limit.cells {
            return limit.stop();
        }
        limit.nodes -= 1;
        limit.cells -= cells;
        // Một hàng toàn `_` phủ mọi giá trị: đừng tách các cột của nó theo hàm tạo (tải lớn, lồng nhau sẽ cạn ngân sách và bị bác oan).
        if rows
            .iter()
            .any(|r| r.iter().all(|p| matches!(p, Pat::Wild)))
        {
            return None;
        }
        // or-pattern ở đầu cột ⇒ mỗi alternative một hàng (Maranget); alternative lồng sâu được khai triển khi lên đầu cột ở lượt đệ quy sau
        if rows.iter().any(|r| matches!(r[0], Pat::Or(_))) {
            // V4-09: ĐẾM trước khi cấp phát — mỗi hàng khai triển nhân bản cả phần còn lại của hàng (kể cả or-pattern cột sau), nên gom rồi mới so ngân sách
            // làm hết bộ nhớ (3 cột × 300 alt ⇒ hàng chục GiB) trước khi tới kiểm tra.
            let count: usize = rows
                .iter()
                .map(|r| match &r[0] {
                    Pat::Or(alts) => alts.len(),
                    _ => 1,
                })
                .fold(0usize, |a, n| a.saturating_add(n));
            if count > limit.nodes || count.saturating_mul(tys.len()) > limit.cells {
                return limit.stop();
            }
            let expanded: Vec<Vec<Pat>> = rows
                .iter()
                .flat_map(|r| match &r[0] {
                    Pat::Or(alts) => alts
                        .iter()
                        .map(|a| {
                            let mut n = r.clone();
                            n[0] = a.clone();
                            n
                        })
                        .collect::<Vec<_>>(),
                    _ => vec![r.clone()],
                })
                .collect();
            // FB-C45 (Gemini G-07c): khai triển or-pattern có thể nổ mũ (`(_|_, _|_, …)` 20 cột ⇒ 2^20 hàng); vượt ngân sách ⇒ coi là CHƯA chứng minh
            // vét cạn (fail-closed: E0305 với ghi chú giới hạn), không treo trình biên dịch.
            limit.nodes -= count;
            return self.missing(&expanded, tys, limit, depth + 1);
        }
        let col: Vec<&Pat> = rows.iter().map(|r| &r[0]).collect();
        // mẫu phá cấu trúc khớp thẳng qua tham chiếu (ADR-040) và `&T` có đúng tập giá trị của `T` ⇒ xét cột trên `T`. Chỉ bóc khi cột có hàm tạo:
        // cột toàn `_` không cần khai triển, và kiểu đệ quy qua tham chiếu sẽ khai triển mãi.
        let t0 = match t0 {
            Ty::Ref(_, inner) if col.iter().any(|p| !matches!(p, Pat::Wild)) => &**inner,
            _ => t0,
        };
        match self.all_ctors(t0, &col) {
            Some(ctors) => {
                for c in ctors {
                    let sub = self.sub_tys(t0, &c);
                    let spec = Self::specialize(rows, &c, sub.len());
                    let mut next_tys = sub.clone();
                    next_tys.extend(rest_tys.iter().cloned());
                    if let Some(mut w) = self.missing(&spec, &next_tys, limit, depth + 1) {
                        if limit.hit {
                            return Some(w);
                        }
                        let rest_w = w.split_off(sub.len());
                        // không nhánh nào nhắc tới hàm tạo này: mọi giá trị của nó đều thiếu, đừng bịa một giá trị cụ thể
                        if spec.is_empty() {
                            w.fill("_".to_string());
                        }
                        let head = self.describe(t0, &c, &w);
                        let mut out = vec![head];
                        out.extend(rest_w);
                        return Some(out);
                    }
                }
                None
            }
            None => {
                // miền vô hạn: chỉ hàng bắt-mọi-thứ phủ được
                let default: Vec<Vec<Pat>> = rows
                    .iter()
                    .filter(|r| matches!(r[0], Pat::Wild))
                    .map(|r| r[1..].to_vec())
                    .collect();
                self.missing(&default, rest_tys, limit, depth + 1)
                    .map(|mut w| {
                        if limit.hit {
                            return w;
                        }
                        w.insert(0, "_".to_string());
                        w
                    })
            }
        }
    }

    /// `None` nếu vét cạn.
    pub(crate) fn match_missing(&self, scrut: &Ty, arms: &[Pat]) -> Option<Gap> {
        if matches!(scrut, Ty::Err) && self.diags.iter().any(|d| d.level == gt_diag::Level::Error) {
            // kiểu của biểu thức đã có lỗi đỏ: E0305 chỉ là lỗi dây chuyền
            return None;
        }
        let rows: Vec<Vec<Pat>> = arms.iter().map(|p| vec![p.clone()]).collect();
        let mut limit = Limit {
            nodes: MAX_MATRIX_NODES,
            cells: MAX_MATRIX_CELLS,
            hit: false,
        };
        let found = self.missing(&rows, std::slice::from_ref(scrut), &mut limit, 0)?;
        Some(if limit.hit {
            Gap::OverLimit
        } else {
            Gap::Value(found.join(", "))
        })
    }
}

#[allow(dead_code)]
pub(crate) fn int_range_of(ty: IntTy) -> (i128, i128) {
    (ty.min_val(), clamp_u128(ty.max_val()))
}
