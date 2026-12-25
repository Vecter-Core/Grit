#![forbid(unsafe_code)]
//! gt-invcheck — NGHIÊN CỨU R1 (docs/research/R1_CERTIFIED_INVARIANTS.md): bộ kiểm ĐỘC LẬP cho kết quả của diễn giải trừu tượng M7.
//!
//! Vấn đề: `CertifiedProver` của gt-kernel chỉ kiểm `giả thiết ⇒ mục tiêu` của từng nghĩa vụ; còn GIẢ THIẾT (khoảng, zone, facts) do
//! điểm cố định của `analysis.rs` (≈3000 dòng, còn đột biến nguy hiểm) sinh ra và được TIN. Crate này bỏ niềm tin đó:
//!
//! 1. Bên KHÔNG tin cậy (M7) đưa ỨNG VIÊN bất biến tuyến tính ở các điểm cắt (khối vào + khối có ≥ 2 cạnh tới từ khối tới được).
//! 2. Bộ kiểm thực thi ký hiệu (SSA) qua từng VÙNG (điểm cắt + cây khối một-cạnh-tới phía sau), giữ ràng buộc đường đi.
//! 3. Houdini (Flanagan–Leino 2001): loại mọi mệnh đề ứng viên không được chứng minh trên MỌI cạnh tới, lặp tới điểm bất động. Tập còn
//!    lại là QUY NẠP bất kể M7 đúng hay sai ⇒ đúng ở mọi lần thực thi (quy nạp theo độ dài thực thi).
//! 4. Mỗi `Assert` chỉ "đã chứng minh" khi kernel Farkas (gt-kernel::check, TCB) chấp nhận chứng chỉ cho `bất biến ∧ đường đi ⇒ điều kiện`.
//!
//! Mọi chỗ không hiểu đều QUÊN (biến mới không ràng buộc) ⇒ chỉ làm yếu đi, không bao giờ làm sai. Giả định về MIR (phải giữ đúng khi
//! đưa vào TCB): con trỏ tới một local chỉ có thể sinh bằng `Rvalue::Ref` lên chính chỗ đó (không qua `Deref`); local nguyên/logic/lát không
//! bao giờ bị mượn như vậy thì chỉ đổi giá trị bởi gán toàn bộ, `StorageLive/Dead`, `Wipe` hoặc đích của `Call`.
use gt_mir::{
    BinOp, Body, Const, Operand, Place, PlaceElem, Rvalue, StatementKind, TerminatorKind, UnOp,
};
use gt_oblig::I256;
use gt_oblig::Ty as ITy;
use gt_oblig::ir::{Checkability, ObKind, Obligation, Prop, Term, VarDecl, VarId};
use gt_types::Ty as GTy;
use std::collections::{BTreeMap, BTreeSet};

/// Quy ước biến của ỨNG VIÊN (khớp `gt_oblig::analysis::DomainQuery::block_candidates`): `Var(l)` với `l < LEN_BASE` là local `l`;
/// `Var(LEN_BASE + r)` là độ dài lát mà local `r` (tham chiếu lát) đang trỏ tới.
pub const LEN_BASE: VarId = 1 << 20;
const LEN_END: VarId = 2 << 20;
/// Biến phiên bản (SSA) riêng của bộ kiểm: không trùng dải nào của ứng viên.
const VBASE: VarId = 3 << 29;
/// NGHIÊN CỨU R8: biến BÓNG của ứng viên, `Var(GHOST_BASE + (h << 12) + l)` = giá trị của local nguyên `l` ở lần GẦN NHẤT thực thi tới
/// đầu vòng `h` (khối đích của một cạnh lùi). Chỉ có nghĩa trong `check_body_term`; ở chế độ R1 mọi mệnh đề có biến bóng đều bị loại.
pub const GHOST_BASE: VarId = 1 << 24;
const GHOST_END: VarId = 2 << 24;

/// Biến bóng của local `l` cho đầu vòng `h` (cả hai phải < 4096).
#[must_use]
pub fn ghost_var(h: usize, l: usize) -> Option<VarId> {
    if h < 4096 && l < 4096 {
        Some(GHOST_BASE + (VarId::try_from(h).ok()? << 12) + VarId::try_from(l).ok()?)
    } else {
        None
    }
}

fn ghost_of(v: VarId) -> Option<(usize, usize)> {
    if (GHOST_BASE..GHOST_END).contains(&v) {
        let k = v - GHOST_BASE;
        Some(((k >> 12) as usize, (k & 0xfff) as usize))
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// ngân sách bước của bộ TÌM chứng chỉ cho mỗi truy vấn (bộ tìm ngoài TCB; kernel kiểm lại chứng chỉ)
    pub steps: u64,
    /// số lượt Houdini tối đa; vượt ⇒ bỏ MỌI ứng viên (fail-closed)
    pub max_passes: usize,
    /// số truy vấn tối đa cho một thân; vượt ⇒ bỏ MỌI ứng viên (fail-closed)
    pub max_queries: u64,
    /// GIẢ THIẾT ở cạnh vào (vd `⊳` của hàm được kiểm ở MỌI lời gọi). Đây là phần bộ kiểm KHÔNG tự chứng minh: độ đúng dựa vào nghĩa vụ
    /// `Pre` ở nơi gọi (hiện vẫn do M7 + kernel xử lý, xem docs/research/R1). Biến `Var(i)` = giá trị ban đầu của local `i`.
    pub entry_assumptions: Vec<Prop>,
    /// hàm là `<[T]>::len` của prelude (giả định TIN: trả đúng độ dài lát; xem docs/research/R1)
    pub len_fns: BTreeSet<gt_ast::NodeId>,
    /// khi một mục tiêu thất bại, thử chứng minh đường đang đi là KHÔNG KHẢ THI (`cons ⊢ False`) ⇒ mục tiêu đúng rỗng (R8 bước 2)
    pub dead_paths: bool,
    /// NGHIÊN CỨU §9: cho phép kernel dùng mặt cắt nguyên (`gt_kernel::find_cert_int`); cần cho ứng viên đồng dư. Mặc định TẮT.
    pub int_cuts: bool,
    /// NGHIÊN CỨU R7 bước 3: tính `HeadResult::max_at_head` (thêm truy vấn kernel). Mặc định TẮT.
    pub rank_max: bool,
    /// NGHIÊN CỨU R7 bước 3 (đo so sánh): bỏ bất biến khi tính `max_at_head`, chỉ dùng cận kiểu.
    pub rank_max_noinv: bool,
    /// NGHIÊN CỨU R7 bước 4: tính `HeadResult::param_bounds` (cận theo tham số ổn định). Mặc định TẮT.
    pub rank_param: bool,
    /// NGHIÊN CỨU R9 §6: phương thức `Vec` của prelude mà bộ kiểm mô hình hoá độ dài (giả định TIN: `new` rỗng, `push` thành công
    /// tăng đúng 1, `reserve` giữ nguyên, `len`/`as_slice` trả đúng độ dài). Rỗng = tắt (mặc định).
    pub vec_fns: BTreeMap<gt_ast::NodeId, VecFn>,
    /// NGHIÊN CỨU R9 §8: MỤC TIÊU cho giá trị trả về (`lo ≤ _0 ≤ hi`), chứng minh ở mọi `Return` trong lượt cuối; kết quả ở
    /// `Outcome::ret_ok`. Vắng = không kiểm (mặc định).
    pub ret_goal: Option<(Term, Term)>,
    /// NGHIÊN CỨU R9 §8: GIẢ THIẾT ở lời gọi trực tiếp tới hàm trong bảng: đích nằm trong `[lo, hi]`. Chỉ được điền bằng tóm tắt mà
    /// bộ kiểm này đã tự xác nhận (`ret_ok`) trên thân hàm được gọi. Rỗng = tắt (mặc định).
    pub ret_iv: BTreeMap<gt_ast::NodeId, (Term, Term)>,
    /// LỖI CỐ Ý để đối chứng bộ đo (chỉ có khi bật tính năng `research-faults`, chỉ test/ví dụ nghiên cứu bật): mục tiêu đồng dư
    /// chỉ loại số dư `r + 1`, bỏ các số dư khác ⇒ KHÔNG đúng đắn.
    #[cfg(feature = "research-faults")]
    pub break_cong: bool,
}

/// R9 §6: các phương thức `Vec` mà bộ kiểm hiểu. `truncate` CỐ Ý không có: `Vec` nào dùng nó thì không được theo dõi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VecFn {
    New,
    Push,
    Reserve,
    Len,
    Slice,
}

/// Khớp CHÍNH XÁC khoá phương thức của `Vec` trong prelude (như `len_fns`): khoá khác, dù cùng tiền tố/hậu tố, không được mô hình.
fn vec_fn_of(key: &str) -> Option<VecFn> {
    Some(match key {
        "$prelude::Vec<T0>::new" => VecFn::New,
        "$prelude::Vec<T0>::push" => VecFn::Push,
        "$prelude::Vec<T0>::reserve" => VecFn::Reserve,
        "$prelude::Vec<T0>::len" => VecFn::Len,
        "$prelude::Vec<T0>::as_slice" | "$prelude::Vec<T0>::as_mut_slice" => VecFn::Slice,
        _ => return None,
    })
}

impl Default for Options {
    fn default() -> Options {
        Options {
            steps: 20_000,
            max_passes: 64,
            max_queries: 200_000,
            entry_assumptions: Vec::new(),
            len_fns: BTreeSet::new(),
            dead_paths: true,
            int_cuts: false,
            rank_max: false,
            rank_max_noinv: false,
            rank_param: false,
            vec_fns: BTreeMap::new(),
            ret_goal: None,
            ret_iv: BTreeMap::new(),
            #[cfg(feature = "research-faults")]
            break_cong: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// mỗi `Assert` (khối chứa nó, loại, đã chứng minh?)
    pub asserts: Vec<(u32, &'static str, bool)>,
    /// `Assert` ở khối KHÔNG tới được theo cú pháp CFG (chứng minh tầm thường)
    pub dead_asserts: usize,
    pub cut_points: usize,
    pub candidates: usize,
    pub kept: usize,
    pub passes: usize,
    pub queries: u64,
    pub cache_hits: u64,
    /// số lần một đường được kernel chứng minh không khả thi (mục tiêu thất bại được cứu)
    pub dead_hits: u64,
    pub gave_up: Option<String>,
    /// R9 §8: có `Options::ret_goal` thì `Some(đã chứng minh ở MỌI Return tới được và không bỏ cuộc)`; không có thì `None`
    pub ret_ok: Option<bool>,
}

// Mỗi toán hạng lấy từ bdef đã qua giới hạn này. Eq/Ne chỉ có thể
// nhân bản các cây đã giới hạn trong một bước trước khi kiểm lại.
const MAX_BOOL_PROP_NODES: usize = 1024;
const MAX_BOOL_PROP_DEPTH: usize = 64;

fn bounded_bool(root: &Prop) -> bool {
    let mut stack = vec![(root, 1)];
    let mut nodes = 0;
    while let Some((p, depth)) = stack.pop() {
        nodes += 1;
        if nodes > MAX_BOOL_PROP_NODES || depth > MAX_BOOL_PROP_DEPTH {
            return false;
        }
        match p {
            Prop::Not(q) => stack.push((q, depth + 1)),
            Prop::And(v) | Prop::Or(v) => stack.extend(v.iter().map(|q| (q, depth + 1))),
            _ => {}
        }
    }
    true
}

fn ity(t: &GTy) -> Option<ITy> {
    match t {
        GTy::Int(it) => Some(ITy::new(it.bits(), it.signed())),
        _ => None,
    }
}

fn usize_ty() -> ITy {
    ITy::new(64, false)
}

fn in_range(t: &Term, ty: ITy) -> Prop {
    Prop::And(vec![
        Prop::Le(Term::Int(ty.min()), t.clone()),
        Prop::Le(t.clone(), Term::Int(ty.max())),
    ])
}

/// Khoảng (đóng) chứa mọi giá trị của `t` khi mỗi biến nằm trong kiểu của nó; `None` khi không tính được.
fn term_range(t: &Term, decls: &BTreeMap<VarId, ITy>) -> Option<(I256, I256)> {
    Some(match t {
        Term::Int(v) => (*v, *v),
        Term::Var(v) => {
            let ty = *decls.get(v)?;
            (ty.min(), ty.max())
        }
        Term::Add(a, b) => {
            let ((al, ah), (bl, bh)) = (term_range(a, decls)?, term_range(b, decls)?);
            (al.checked_add(bl)?, ah.checked_add(bh)?)
        }
        Term::Sub(a, b) => {
            let ((al, ah), (bl, bh)) = (term_range(a, decls)?, term_range(b, decls)?);
            (al.checked_sub(bh)?, ah.checked_sub(bl)?)
        }
        Term::Neg(a) => {
            let (al, ah) = term_range(a, decls)?;
            (I256::ZERO.checked_sub(ah)?, I256::ZERO.checked_sub(al)?)
        }
        Term::Mul(a, b) => {
            let ((al, ah), (bl, bh)) = (term_range(a, decls)?, term_range(b, decls)?);
            let c = [
                al.checked_mul(bl)?,
                al.checked_mul(bh)?,
                ah.checked_mul(bl)?,
                ah.checked_mul(bh)?,
            ];
            (*c.iter().min()?, *c.iter().max()?)
        }
        _ => return None,
    })
}

/// Kiểu cho biến thương `q` của `t = m·q + s` (`0 ≤ s < m`, `m ≥ 2`): phải chứa `⌊t/m⌋` với MỌI giá trị của `t`, nếu không ràng buộc
/// kiểu của `q` tạo mâu thuẫn giả. Không kiểu nào đủ ⇒ `None` (người gọi bỏ ứng viên). `i64` thử trước, rồi `i128`.
fn quotient_ty(t: &Term, m: i128, decls: &BTreeMap<VarId, ITy>) -> Option<ITy> {
    let (lo, hi) = term_range(t, decls)?;
    let m = I256::from_i128(m);
    let rest = m.checked_sub(I256::from_i128(1))?;
    [ITy::new(64, true), ITy::new(128, true)]
        .into_iter()
        .find(|&q| {
            m.checked_mul(q.min()).is_some_and(|x| x <= lo)
                && m.checked_mul(q.max())
                    .and_then(|x| x.checked_add(rest))
                    .is_some_and(|x| hi <= x)
        })
}

fn range_sub(a: ITy, b: ITy) -> bool {
    b.min() <= a.min() && a.max() <= b.max()
}

/// Mẫu bit (bù hai, đã cắt theo độ rộng) → giá trị toán học.
fn decode(bits: u128, ty: ITy) -> Option<I256> {
    let v = I256::from_u128(bits);
    let w = ty.bits;
    if ty.signed && (1..=128).contains(&w) && (bits >> (w - 1)) & 1 == 1 {
        v.checked_sub(I256::pow2(w)?)
    } else {
        Some(v)
    }
}

fn kind_name(k: &gt_mir::AssertKind) -> &'static str {
    use gt_mir::AssertKind as K;
    match k {
        K::Overflow(..) => "overflow",
        K::OverflowNeg(..) => "overflow_neg",
        K::DivisionByZero(..) => "div_zero",
        K::RemainderByZero(..) => "rem_zero",
        K::IndexOutOfBounds { .. } => "index",
        K::SliceRange { .. } => "slice_range",
        K::CastLossy { .. } => "cast_lossy",
        _ => "other",
    }
}

/// Phân loại local: chỉ local KHÔNG bao giờ bị lấy địa chỉ (ref lên chính chỗ của nó) mới được theo dõi giá trị.
struct Shape {
    /// có `&`/`&!` tới local hoặc trường của nó ⇒ có thể đổi mà không qua tên
    borrowed: Vec<bool>,
    int: Vec<Option<ITy>>,
    boolean: Vec<bool>,
    /// tham chiếu lát (`&[T]`/`&![T]`) không bị mượn: theo dõi độ dài lát nó trỏ tới
    slice: Vec<bool>,
    /// local kiểu mảng `[T; n]`
    arr_own: Vec<Option<u64>>,
    /// local kiểu tham chiếu tới mảng `&[T; n]`
    arr_ref: Vec<Option<u64>>,
    /// R9 §6: `Vec` cục bộ mà bộ kiểm theo dõi độ dài (`lenv`), xem `vec_shape`
    vec_own: Vec<bool>,
    /// R9 §6: biến tạm tham chiếu → `Vec` nó trỏ tới
    vec_ref: BTreeMap<usize, usize>,
}

/// Mọi local được nhắc trong một place (gốc và chỉ số trong phép chiếu).
fn place_mentions(p: &Place, out: &mut BTreeSet<usize>) {
    out.insert(p.local.index());
    for e in &p.projection {
        match e {
            PlaceElem::Index(l) => {
                out.insert(l.index());
            }
            PlaceElem::Subslice { from, to } => {
                out.insert(from.index());
                if let Some(t) = to {
                    out.insert(t.index());
                }
            }
            _ => {}
        }
    }
}

fn operand_mentions(o: &Operand, out: &mut BTreeSet<usize>) {
    if let Operand::Copy(p) | Operand::Move(p) = o {
        place_mentions(p, out);
    }
}

fn bare(o: &Operand) -> Option<usize> {
    match o {
        Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => Some(p.local.index()),
        _ => None,
    }
}

/// R9 §6 (viết riêng cho bộ kiểm, KHÔNG dùng lại mã của M7): `v` được theo dõi khi (1) là đích trần của đúng một `Vec::new`, không phải
/// tham số; (2) mọi tham chiếu tới `v` là `t ≔ &v`/`&!v` với `t` chỉ được ghi đúng lần đó; (3) mọi lần nhắc khác tới `v` hoặc `t` chỉ là
/// `StorageLive/Dead`, `FakeRead` trần, `Drop` trần, hoặc `t` làm đối số ĐẦU của một phương thức trong `vec_fns` (khác `new`). Còn lại
/// (gán, move, truyền cho hàm khác, `truncate`, phép chiếu…) ⇒ không theo dõi.
fn vec_shape(
    body: &Body,
    fns: &BTreeMap<gt_ast::NodeId, VecFn>,
) -> (Vec<bool>, BTreeMap<usize, usize>) {
    let n = body.locals.len();
    let mut own = vec![false; n];
    let mut refs = BTreeMap::new();
    if fns.is_empty() {
        return (own, refs);
    }
    let fn_of = |c: &gt_mir::Callee| match c {
        gt_mir::Callee::Fn { node, .. } => fns.get(node).copied(),
        gt_mir::Callee::TraitMethod { .. } | gt_mir::Callee::Value(_) => None,
    };
    let mut writes = vec![0usize; n];
    let mut news = vec![0usize; n];
    for bb in &body.blocks {
        for s in &bb.statements {
            if let StatementKind::Assign(p, _) = &s.kind {
                writes[p.local.index()] += 1;
            }
        }
        if let Some(t) = &bb.terminator
            && let TerminatorKind::Call { dest, callee, .. } = &t.kind
        {
            writes[dest.local.index()] += 1;
            if dest.projection.is_empty() && fn_of(callee) == Some(VecFn::New) {
                news[dest.local.index()] += 1;
            }
        }
    }
    for l in 0..n {
        own[l] = news[l] == 1
            && writes[l] == 1
            && !matches!(body.locals[l].kind, gt_mir::LocalKind::Arg(_));
    }
    for bb in &body.blocks {
        for s in &bb.statements {
            if let StatementKind::Assign(p, Rvalue::Ref(_, _, q)) = &s.kind
                && p.projection.is_empty()
                && q.projection.is_empty()
                && own[q.local.index()]
                && writes[p.local.index()] == 1
                && !matches!(body.locals[p.local.index()].kind, gt_mir::LocalKind::Arg(_))
            {
                refs.insert(p.local.index(), q.local.index());
            }
        }
    }
    // mọi lần nhắc KHÔNG thuộc mẫu cho phép; một tạm bị nhắc sai thì `Vec` của nó cũng hỏng
    let mut wrong: BTreeSet<usize> = BTreeSet::new();
    for bb in &body.blocks {
        for s in &bb.statements {
            match &s.kind {
                StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_)
                | StatementKind::Nop => {}
                StatementKind::FakeRead(_, p) if p.projection.is_empty() => {}
                StatementKind::FakeRead(_, p) | StatementKind::Wipe(p) => {
                    place_mentions(p, &mut wrong);
                }
                StatementKind::Assign(p, rv) => {
                    let pattern = p.projection.is_empty()
                        && matches!(rv, Rvalue::Ref(_, _, q)
                            if q.projection.is_empty()
                                && refs.get(&p.local.index()) == Some(&q.local.index()));
                    if !pattern {
                        place_mentions(p, &mut wrong);
                        match rv {
                            Rvalue::Use(o)
                            | Rvalue::Repeat(o, _)
                            | Rvalue::Cast(o, _)
                            | Rvalue::CastFits(o, _)
                            | Rvalue::UnaryOp(_, o) => operand_mentions(o, &mut wrong),
                            Rvalue::Ref(_, _, q) | Rvalue::Len(q) | Rvalue::Discriminant(q) => {
                                place_mentions(q, &mut wrong);
                            }
                            Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
                                operand_mentions(a, &mut wrong);
                                operand_mentions(b, &mut wrong);
                            }
                            Rvalue::Aggregate(_, os) => {
                                for o in os {
                                    operand_mentions(o, &mut wrong);
                                }
                            }
                        }
                    }
                }
            }
        }
        let Some(t) = &bb.terminator else { continue };
        match &t.kind {
            TerminatorKind::Goto(_) | TerminatorKind::Return | TerminatorKind::Unreachable => {}
            TerminatorKind::Drop { place, .. } => {
                if !place.projection.is_empty() {
                    place_mentions(place, &mut wrong);
                }
            }
            TerminatorKind::SwitchInt { discr, .. } => operand_mentions(discr, &mut wrong),
            TerminatorKind::Assert { cond, kind, .. } => {
                operand_mentions(cond, &mut wrong);
                use gt_mir::AssertKind as K;
                let ops: Vec<&Operand> = match kind {
                    K::Overflow(_, a, b) => vec![a, b],
                    K::OverflowNeg(a) | K::DivisionByZero(a) | K::RemainderByZero(a) => vec![a],
                    K::IndexOutOfBounds { len, index } => vec![len, index],
                    K::SliceRange { from, to, len } => vec![from, to, len],
                    K::CastLossy { value, .. } => vec![value],
                    K::Precondition | K::Postcondition | K::Invariant | K::Fuel => vec![],
                };
                for o in ops {
                    operand_mentions(o, &mut wrong);
                }
            }
            TerminatorKind::Call {
                callee, args, dest, ..
            } => {
                if let gt_mir::Callee::Value(o) = callee {
                    operand_mentions(o, &mut wrong);
                }
                let f = fn_of(callee);
                if !(f == Some(VecFn::New) && dest.projection.is_empty()) {
                    place_mentions(dest, &mut wrong);
                }
                for (i, a) in args.iter().enumerate() {
                    let receiver = i == 0
                        && f.is_some_and(|f| f != VecFn::New)
                        && bare(a).is_some_and(|t| refs.contains_key(&t));
                    if !receiver {
                        operand_mentions(a, &mut wrong);
                    }
                }
            }
        }
    }
    for l in &wrong {
        if let Some(v) = refs.get(l) {
            own[*v] = false;
        }
        if *l < n {
            own[*l] = false;
        }
    }
    refs.retain(|_, v| own[*v]);
    (own, refs)
}

fn shape(body: &Body, fns: &BTreeMap<gt_ast::NodeId, VecFn>) -> Shape {
    let n = body.locals.len();
    let mut borrowed = vec![false; n];
    for bb in &body.blocks {
        for s in &bb.statements {
            if let StatementKind::Assign(_, Rvalue::Ref(_, _, p)) = &s.kind
                && !matches!(p.projection.first(), Some(PlaceElem::Deref))
            {
                borrowed[p.local.index()] = true;
            }
        }
    }
    let mut sh = Shape {
        borrowed: Vec::new(),
        int: vec![None; n],
        boolean: vec![false; n],
        slice: vec![false; n],
        arr_own: vec![None; n],
        arr_ref: vec![None; n],
        vec_own: Vec::new(),
        vec_ref: BTreeMap::new(),
    };
    (sh.vec_own, sh.vec_ref) = vec_shape(body, fns);
    for (i, d) in body.locals.iter().enumerate() {
        match &d.ty {
            GTy::Array(_, k) => sh.arr_own[i] = Some(*k),
            GTy::Ref(_, inner) => match &**inner {
                GTy::Array(_, k) => sh.arr_ref[i] = Some(*k),
                GTy::Slice(_) => sh.slice[i] = !borrowed[i],
                _ => {}
            },
            _ => {}
        }
        if !borrowed[i] {
            sh.int[i] = ity(&d.ty);
            sh.boolean[i] = d.ty == GTy::Bool;
        }
    }
    sh.borrowed = borrowed;
    sh
}

/// Trạng thái ký hiệu trên một đường trong vùng.
#[derive(Clone, Debug, Default)]
struct St {
    /// phiên bản hiện tại của local nguyên
    ver: BTreeMap<usize, VarId>,
    /// phiên bản hiện tại của độ dài lát mà local lát trỏ tới
    lenv: BTreeMap<usize, VarId>,
    /// nghĩa của local logic (mệnh đề trên phiên bản); vắng = không biết
    bdef: BTreeMap<usize, Prop>,
    /// tạm bộ đôi của `CheckedBinaryOp`: kết quả TOÁN HỌC (chưa bao) và kiểu
    pend: BTreeMap<usize, (Term, ITy)>,
    /// tạm bộ đôi mà trên đường này cờ tràn đã biết là `false` (kết quả bao = kết quả toán học)
    noovf: BTreeSet<usize>,
    /// ràng buộc đường đi (đúng trên mọi thực thi theo đường này)
    cons: Vec<Prop>,
    /// (đầu vòng, local) → phiên bản của biến bóng (R8)
    ghost: BTreeMap<(usize, usize), VarId>,
}

fn subst_t(t: &Term, st: &St) -> Option<Term> {
    Some(match t {
        Term::Int(v) => Term::Int(*v),
        Term::Var(v) => {
            if *v < LEN_BASE {
                Term::Var(*st.ver.get(&(*v as usize))?)
            } else if *v < LEN_END {
                Term::Var(*st.lenv.get(&((*v - LEN_BASE) as usize))?)
            } else {
                Term::Var(*st.ghost.get(&ghost_of(*v)?)?)
            }
        }
        Term::Add(a, b) => Term::add(subst_t(a, st)?, subst_t(b, st)?),
        Term::Sub(a, b) => Term::sub(subst_t(a, st)?, subst_t(b, st)?),
        Term::Mul(a, b) => Term::mul(subst_t(a, st)?, subst_t(b, st)?),
        Term::Neg(a) => Term::Neg(Box::new(subst_t(a, st)?)),
        _ => return None,
    })
}

/// Thế biến của ứng viên bằng phiên bản hiện tại. Nguyên tử/lượng từ/vị từ ⇒ `None` (mệnh đề không dùng được, bị Houdini loại).
const CONG: &str = "≡mod";

fn cong_rhs(q: VarId, m: i128, r: i128) -> Term {
    Term::add(
        Term::mul(Term::Int(I256::from_i128(m)), Term::Var(q)),
        Term::Int(I256::from_i128(r)),
    )
}

/// NGHIÊN CỨU §9: ứng viên đồng dư `t ≡ r (mod m)` (`m ≥ 2`, `0 ≤ r < m`, phép chia Euclid). Mã hoá trong `Prop` bằng một `Uf` riêng mà kernel
/// KHÔNG bao giờ thấy: gt-invcheck khai triển nó (giả thiết: `t = m·q + r` với `q` mới; mục tiêu: loại từng số dư khác bằng mặt cắt nguyên).
#[must_use]
pub fn cong(t: Term, m: i128, r: i128) -> Prop {
    Prop::Eq(
        Term::Uf(CONG.into(), vec![t, Term::Int(I256::from_i128(m))]),
        Term::Int(I256::from_i128(r)),
    )
}

fn as_cong(p: &Prop) -> Option<(&Term, i128, i128)> {
    let Prop::Eq(Term::Uf(name, args), Term::Int(r)) = p else {
        return None;
    };
    if name != CONG {
        return None;
    }
    let [t, Term::Int(m)] = args.as_slice() else {
        return None;
    };
    let (m, r) = (m.to_i128()?, r.to_i128()?);
    (m >= 2 && (0..m).contains(&r)).then_some((t, m, r))
}

fn subst_p(p: &Prop, st: &St) -> Option<Prop> {
    Some(match p {
        Prop::True => Prop::True,
        Prop::False => Prop::False,
        Prop::Le(a, b) => Prop::Le(subst_t(a, st)?, subst_t(b, st)?),
        Prop::Lt(a, b) => Prop::Lt(subst_t(a, st)?, subst_t(b, st)?),
        Prop::Eq(a, b) => Prop::Eq(subst_t(a, st)?, subst_t(b, st)?),
        Prop::Ne(a, b) => Prop::Ne(subst_t(a, st)?, subst_t(b, st)?),
        Prop::And(v) => Prop::And(v.iter().map(|q| subst_p(q, st)).collect::<Option<_>>()?),
        Prop::Or(v) => Prop::Or(v.iter().map(|q| subst_p(q, st)).collect::<Option<_>>()?),
        Prop::Not(q) => Prop::Not(Box::new(subst_p(q, st)?)),
        _ => return None,
    })
}

fn pvars(p: &Prop) -> BTreeSet<VarId> {
    let mut v = Vec::new();
    let mut a = Vec::new();
    p.vars(&mut v, &mut a);
    v.into_iter().collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Houdini,
    Final,
}

struct Ck<'a> {
    body: &'a Body,
    sh: Shape,
    opts: Options,
    next: VarId,
    decls: BTreeMap<VarId, ITy>,
    cache: BTreeMap<String, bool>,
    cut: Vec<bool>,
    out: Outcome,
    /// R8: đích của cạnh lùi (theo RPO) — có biến bóng; rỗng ở chế độ R1
    heads: BTreeSet<usize>,
    rpo: Vec<usize>,
    /// R8: ứng viên hàm xếp hạng (trên `Var(l)` hiện tại) cho từng đầu vòng
    rf: BTreeMap<usize, Vec<Term>>,
    /// R8: chỉ số ứng viên xếp hạng đã THẤT BẠI ở ít nhất một cạnh lùi
    rf_fail: BTreeMap<usize, BTreeSet<usize>>,
}

impl Ck<'_> {
    fn fresh(&mut self, ty: ITy) -> VarId {
        let v = VBASE + self.next;
        self.next += 1;
        self.decls.insert(v, ty);
        v
    }

    fn fresh_state(&mut self) -> St {
        let mut st = St::default();
        for i in 0..self.body.locals.len() {
            if let Some(ty) = self.sh.int[i] {
                let v = self.fresh(ty);
                st.ver.insert(i, v);
            }
            if self.sh.slice[i] || self.sh.vec_own[i] {
                let v = self.fresh(usize_ty());
                st.lenv.insert(i, v);
            }
        }
        let heads: Vec<usize> = self.heads.iter().copied().collect();
        for h in heads {
            for i in 0..self.body.locals.len() {
                if let Some(ty) = self.sh.int[i] {
                    let v = self.fresh(ty);
                    st.ghost.insert((h, i), v);
                }
            }
        }
        st
    }

    /// `hyps ⊢ goal` — CHỈ đúng khi kernel chấp nhận chứng chỉ Farkas (bộ tìm ngoài TCB). Bỏ giả thiết không liên quan (chỉ làm yếu).
    fn entails(&mut self, cons: &[Prop], goal: &Prop) -> bool {
        self.out.queries += 1;
        if *goal == Prop::True || cons.contains(goal) || cons.contains(&Prop::False) {
            return true;
        }
        let mut set = pvars(goal);
        let hv: Vec<BTreeSet<VarId>> = cons.iter().map(pvars).collect();
        let mut picked = vec![false; cons.len()];
        loop {
            let mut changed = false;
            for (i, vs) in hv.iter().enumerate() {
                if !picked[i] && !vs.is_empty() && vs.iter().any(|v| set.contains(v)) {
                    picked[i] = true;
                    set.extend(vs.iter().copied());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let hyps: Vec<Prop> = cons
            .iter()
            .zip(&picked)
            .filter(|(_, p)| **p)
            .map(|(h, _)| h.clone())
            .collect();
        let key = format!("{hyps:?}|{goal:?}");
        if let Some(r) = self.cache.get(&key) {
            self.out.cache_hits += 1;
            return *r;
        }
        let ok = self.kernel(hyps, &set, goal);
        self.cache.insert(key, ok);
        ok
    }

    /// Trạng thái `cons` MÂU THUẪN (đường không khả thi): đúng CHỈ khi kernel chấp nhận chứng chỉ Farkas cho `cons ⊢ False`. Khác `entails`,
    /// KHÔNG lọc giả thiết theo biến của mục tiêu (mục tiêu `False` không có biến, mâu thuẫn có thể nằm ở bất kỳ nhóm giả thiết nào).
    /// Dùng khi một mục tiêu thất bại: mọi mục tiêu đều đúng trên đường không khả thi (đường đó không bao giờ được đi).
    fn dead(&mut self, cons: &[Prop]) -> bool {
        if cons.contains(&Prop::False) {
            return true;
        }
        if !self.opts.dead_paths {
            return false;
        }
        let ok = self.refute(cons);
        if ok {
            self.out.dead_hits += 1;
        }
        ok
    }

    /// Kernel bác `cons` (mâu thuẫn), dùng TOÀN BỘ giả thiết; có cache.
    fn refute(&mut self, cons: &[Prop]) -> bool {
        if cons.contains(&Prop::False) {
            return true;
        }
        self.out.queries += 1;
        let hyps: Vec<Prop> = cons
            .iter()
            .filter(|p| !pvars(p).is_empty())
            .cloned()
            .collect();
        if hyps.is_empty() {
            return false;
        }
        let key = format!("DEAD|{hyps:?}");
        if let Some(r) = self.cache.get(&key) {
            self.out.cache_hits += 1;
            return *r;
        }
        let set: BTreeSet<VarId> = hyps.iter().flat_map(pvars).collect();
        let ok = self.kernel(hyps, &set, &Prop::False);
        self.cache.insert(key, ok);
        ok
    }

    /// `cons ⊢ t ≡ r (mod m)`: với MỖI số dư `s ≠ r`, kernel bác `cons ∧ t = m·q + s` (q mới) — cần mặt cắt nguyên. Đúng vì mọi số nguyên
    /// có đúng một số dư Euclid trong `[0, m)`.
    fn cong_holds(&mut self, cons: &[Prop], t: &Term, m: i128, r: i128) -> bool {
        if !self.opts.int_cuts {
            return false;
        }
        let Some(qty) = quotient_ty(t, m, &self.decls) else {
            return false;
        };
        for s in 0..m {
            #[cfg(feature = "research-faults")]
            if self.opts.break_cong && s != (r + 1) % m {
                continue;
            }
            if s == r {
                continue;
            }
            if self.out.queries > self.opts.max_queries {
                return false;
            }
            let q = self.fresh(qty);
            let mut c2 = cons.to_vec();
            c2.push(Prop::Eq(t.clone(), cong_rhs(q, m, s)));
            if !self.refute(&c2) {
                return false;
            }
        }
        true
    }

    /// NGHIÊN CỨU R7 bước 3: cận trên nhỏ nhất (trong số nguyên) của `min_i f_i` ở mọi lần tới `h`, dưới các bất biến CÒN GIỮ ở `h` sau
    /// Houdini (đúng ở MỌI lần tới `h`) và cận kiểu. Mỗi cận là một chứng chỉ kernel `bất biến ⊢ f_i ≤ c`; tìm `c` bằng nhân đôi rồi chia
    /// đôi. `-1` nghĩa là vòng không bao giờ đi cạnh lùi. `None`: không chứng minh được cận nào.
    fn rank_max(&mut self, h: usize, cands: &Cands, fs: &[Term]) -> Option<i128> {
        let st = self.fresh_state();
        let hyps: Vec<Prop> = cands
            .get(&h)
            .filter(|_| !self.opts.rank_max_noinv)
            .map(|v| {
                v.iter()
                    .filter(|e| e.1)
                    .filter_map(|e| subst_p(&e.0, &st))
                    .collect()
            })
            .unwrap_or_default();
        let mut base: BTreeSet<VarId> = BTreeSet::new();
        for p in &hyps {
            base.extend(pvars(p));
        }
        let mut best: Option<i128> = None;
        for f in fs.iter().take(6) {
            let Some(t) = subst_t(f, &st) else {
                continue;
            };
            let mut set = base.clone();
            set.extend(pvars(&Prop::Le(t.clone(), Term::Int(I256::from_i128(0)))));
            let le = |ck: &mut Self, c: i128| {
                ck.kernel(
                    hyps.clone(),
                    &set,
                    &Prop::Le(t.clone(), Term::Int(I256::from_i128(c))),
                )
            };
            let m = if le(self, -1) {
                -1
            } else {
                // nhân đôi tới khi chứng minh được, rồi chia đôi trên (lo, hi]: `lo` không chứng minh được, `hi` chứng minh được
                let mut lo = -1i128;
                let mut hi = 0i128;
                let mut found = false;
                for _ in 0..64 {
                    if le(self, hi) {
                        found = true;
                        break;
                    }
                    lo = hi;
                    hi = if hi == 0 { 1 } else { hi.saturating_mul(2) };
                }
                if !found {
                    continue;
                }
                while hi - lo > 1 {
                    let mid = lo + (hi - lo) / 2;
                    if le(self, mid) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                hi
            };
            best = Some(best.map_or(m, |b| b.min(m)));
            if m == -1 {
                break;
            }
        }
        best
    }

    /// NGHIÊN CỨU R7 bước 4: với mỗi `f_i` (tối đa 3) và mỗi mẫu `T ∈ {p, p − q}` trên tham số ổn định, `c` nhỏ nhất trong `[−1024, 1024]`
    /// với `bất biến ⊢ f_i − T ≤ c` (chia đôi; mỗi bước một chứng chỉ kernel). Trả các `T + c` (trên local, chưa thế).
    fn rank_param(&mut self, h: usize, cands: &Cands, fs: &[Term]) -> Vec<Term> {
        let ps: Vec<usize> = stable_params(self.body)
            .into_iter()
            .filter(|&l| self.sh.int[l].is_some())
            .collect();
        let mut tmpl: Vec<Term> = Vec::new();
        for &p in &ps {
            tmpl.push(Term::Var(p as VarId));
            for &q in &ps {
                if q != p {
                    tmpl.push(Term::sub(Term::Var(p as VarId), Term::Var(q as VarId)));
                }
            }
        }
        if tmpl.is_empty() {
            return Vec::new();
        }
        let st = self.fresh_state();
        let hyps: Vec<Prop> = cands
            .get(&h)
            .map(|v| {
                v.iter()
                    .filter(|e| e.1)
                    .filter_map(|e| subst_p(&e.0, &st))
                    .collect()
            })
            .unwrap_or_default();
        let mut base: BTreeSet<VarId> = BTreeSet::new();
        for p in &hyps {
            base.extend(pvars(p));
        }
        let mut out = Vec::new();
        for f in fs.iter().take(3) {
            for tt in &tmpl {
                let Some(d) = subst_t(&Term::sub(f.clone(), tt.clone()), &st) else {
                    continue;
                };
                let mut set = base.clone();
                set.extend(pvars(&Prop::Le(d.clone(), Term::Int(I256::from_i128(0)))));
                let le = |ck: &mut Self, c: i128| {
                    ck.kernel(
                        hyps.clone(),
                        &set,
                        &Prop::Le(d.clone(), Term::Int(I256::from_i128(c))),
                    )
                };
                // `hi` chứng minh được, `lo` không (hoặc là biên dưới của khoảng tìm)
                let (mut lo, mut hi) = (-1025i128, 1024i128);
                if !le(self, hi) {
                    continue;
                }
                if le(self, lo + 1) {
                    hi = lo + 1;
                }
                while hi - lo > 1 {
                    let mid = lo + (hi - lo) / 2;
                    if le(self, mid) {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                out.push(Term::add(tt.clone(), Term::Int(I256::from_i128(hi))));
            }
        }
        out
    }

    /// Hỏi kernel `hyps ⊢ goal` trên các biến `set` (bộ tìm chứng chỉ ngoài TCB, kernel kiểm).
    fn kernel(&mut self, hyps: Vec<Prop>, set: &BTreeSet<VarId>, goal: &Prop) -> bool {
        let vars: Vec<VarDecl> = set
            .iter()
            .filter_map(|v| {
                self.decls.get(v).map(|ty| VarDecl {
                    id: *v,
                    name: format!("v{v}"),
                    ty: *ty,
                })
            })
            .collect();
        let ob = Obligation {
            id: "invcheck".into(),
            kind: ObKind::Invariant,
            body: String::new(),
            block: 0,
            stmt: 0,
            span: (0, 0),
            vars,
            atoms: Vec::new(),
            goal: goal.clone(),
            hyps,
            runtime: Checkability::NotCheckable("invcheck".into()),
        };
        let mut steps = self.opts.steps;
        let cert = if self.opts.int_cuts {
            gt_kernel::find_cert_int(&ob, &mut steps)
        } else {
            gt_kernel::find_cert(&ob, &mut steps)
        };
        match cert {
            Some(c) => gt_kernel::check(&ob, &c).is_ok(),
            None => false,
        }
    }

    fn term_of(&self, st: &St, op: &Operand) -> Option<Term> {
        match op {
            Operand::Const(Const::Int { bits, ty }) => {
                decode(*bits, ITy::new(ty.bits(), ty.signed())).map(Term::Int)
            }
            Operand::Copy(p) | Operand::Move(p) => {
                let l = p.local.index();
                match p.projection.as_slice() {
                    [] => st.ver.get(&l).map(|v| Term::Var(*v)),
                    [PlaceElem::Field(0, _)] if st.noovf.contains(&l) => {
                        st.pend.get(&l).map(|(t, _)| t.clone())
                    }
                    _ => None,
                }
            }
            Operand::Const(_) => None,
        }
    }

    fn op_ity(&self, op: &Operand) -> Option<ITy> {
        match op {
            Operand::Const(Const::Int { ty, .. }) => Some(ITy::new(ty.bits(), ty.signed())),
            Operand::Copy(p) | Operand::Move(p) => match p.projection.as_slice() {
                [] => ity(&self.body.locals[p.local.index()].ty),
                [PlaceElem::Field(_, t)] => ity(t),
                _ => None,
            },
            Operand::Const(_) => None,
        }
    }

    fn bool_of(&self, st: &St, op: &Operand) -> Option<Prop> {
        match op {
            Operand::Const(Const::Bool(b)) => Some(if *b { Prop::True } else { Prop::False }),
            Operand::Copy(p) | Operand::Move(p) => {
                let l = p.local.index();
                match p.projection.as_slice() {
                    [] => st.bdef.get(&l).cloned(),
                    // cờ tràn của `CheckedBinaryOp`: đúng ⇔ kết quả toán học NGOÀI kiểu
                    [PlaceElem::Field(1, _)] => {
                        st.pend.get(&l).map(|(t, ty)| in_range(t, *ty).not())
                    }
                    _ => None,
                }
            }
            Operand::Const(_) => None,
        }
    }

    /// Độ dài (số phần tử) của mảng/lát tại chỗ `p`, nếu biết chính xác.
    fn len_term(&self, st: &St, p: &Place) -> Option<Term> {
        let l = p.local.index();
        let (base, rest): (Option<Term>, &[PlaceElem]) = match p.projection.as_slice() {
            [] => return self.sh.arr_own[l].map(|k| Term::Int(I256::from_u128(u128::from(k)))),
            // trường là mảng: độ dài là hằng của kiểu, như `arr_own`
            [.., PlaceElem::Field(_, GTy::Array(_, k))] => {
                return Some(Term::Int(I256::from_u128(u128::from(*k))));
            }
            [PlaceElem::Deref, rest @ ..] => {
                let b = if self.sh.slice[l] {
                    st.lenv.get(&l).map(|v| Term::Var(*v))
                } else {
                    self.sh.arr_ref[l].map(|k| Term::Int(I256::from_u128(u128::from(k))))
                };
                (b, rest)
            }
            _ => return None,
        };
        match rest {
            [] => base,
            // lát con sau `Assert` phạm vi (from ≤ to ≤ len): độ dài = to − from
            [PlaceElem::Subslice { from, to }] => {
                let f = st.ver.get(&from.index()).map(|v| Term::Var(*v))?;
                let t = match to {
                    Some(t) => st.ver.get(&t.index()).map(|v| Term::Var(*v))?,
                    None => base?,
                };
                Some(Term::sub(t, f))
            }
            _ => None,
        }
    }

    /// Độ dài lát mà một giá trị tham chiếu (vế phải gán cho local lát) trỏ tới.
    fn ref_len(&self, st: &St, rv: &Rvalue) -> Option<Term> {
        let op = match rv {
            Rvalue::Ref(_, _, p) => return self.len_term(st, p),
            Rvalue::Use(op) | Rvalue::Cast(op, _) => op,
            _ => return None,
        };
        match op {
            Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => {
                let l = p.local.index();
                if self.sh.slice[l] {
                    st.lenv.get(&l).map(|v| Term::Var(*v))
                } else {
                    self.sh.arr_ref[l].map(|k| Term::Int(I256::from_u128(u128::from(k))))
                }
            }
            _ => None,
        }
    }
}

impl Ck<'_> {
    /// R9 §6: hiệu ứng của phương thức `Vec` lên độ dài (gọi SAU khi đích đã bị quên). `Vec` không được theo dõi ⇒ không làm gì.
    fn vec_call(&mut self, st: &mut St, f: VecFn, args: &[Operand], dest: &Place) {
        let v = if f == VecFn::New {
            dest.projection.is_empty().then(|| dest.local.index())
        } else {
            args.first()
                .and_then(bare)
                .and_then(|t| self.sh.vec_ref.get(&t).copied())
        };
        let Some(v) = v.filter(|v| self.sh.vec_own[*v]) else {
            return;
        };
        let cur = st.lenv.get(&v).copied();
        let d = dest.projection.is_empty().then(|| dest.local.index());
        match f {
            VecFn::New => {
                let x = self.fresh(usize_ty());
                st.lenv.insert(v, x);
                st.cons.push(Prop::Eq(Term::Var(x), Term::int(0)));
            }
            VecFn::Push => {
                // push hết bộ nhớ hay tràn độ dài thì abort ⇒ trên cạnh tiếp, độ dài mới = cũ + 1 (và vẫn trong usize)
                let x = self.fresh(usize_ty());
                if let Some(o) = cur {
                    st.cons.push(Prop::Eq(
                        Term::Var(x),
                        Term::add(Term::Var(o), Term::int(1)),
                    ));
                }
                st.lenv.insert(v, x);
            }
            VecFn::Reserve => {}
            VecFn::Len => {
                if let (Some(o), Some(d)) = (cur, d)
                    && self.sh.int[d].is_some()
                    && let Some(dv) = st.ver.get(&d)
                {
                    st.cons.push(Prop::Eq(Term::Var(*dv), Term::Var(o)));
                }
            }
            VecFn::Slice => {
                if let (Some(o), Some(d)) = (cur, d)
                    && self.sh.slice[d]
                    && let Some(dl) = st.lenv.get(&d)
                {
                    st.cons.push(Prop::Eq(Term::Var(*dl), Term::Var(o)));
                }
            }
        }
    }

    /// Quên giá trị của local `l` (biến mới không ràng buộc ngoài cận kiểu).
    fn havoc(&mut self, st: &mut St, l: usize) {
        if let Some(ty) = self.sh.int[l] {
            let v = self.fresh(ty);
            st.ver.insert(l, v);
        }
        if self.sh.slice[l] || self.sh.vec_own[l] {
            let v = self.fresh(usize_ty());
            st.lenv.insert(l, v);
        }
        st.bdef.remove(&l);
        st.pend.remove(&l);
        st.noovf.remove(&l);
    }

    /// Ghi qua phép chiếu lên `l` (gán, đích `Call`, `Wipe`): vào bên trong `l` hay qua con trỏ `l` nên độ dài đang theo dõi không
    /// đổi; local nguyên/logic không có trường hay phần tử — gặp thì quên (fail-closed). Tạm bộ đôi của phép có kiểm thì bỏ.
    fn forget_projected(&mut self, st: &mut St, l: usize) {
        st.pend.remove(&l);
        st.noovf.remove(&l);
        if self.sh.int[l].is_some() || self.sh.boolean[l] {
            self.havoc(st, l);
        }
    }

    fn exact_bin(op: BinOp, a: Term, b: Term) -> Option<Term> {
        match op {
            BinOp::Add | BinOp::AddWrap => Some(Term::add(a, b)),
            BinOp::Sub | BinOp::SubWrap => Some(Term::sub(a, b)),
            BinOp::Mul | BinOp::MulWrap => Some(Term::mul(a, b)),
            _ => None,
        }
    }

    /// Ràng buộc giữa phiên bản mới `x` (kiểu `ty`) và vế phải, đọc ở trạng thái CŨ.
    fn rhs_int(&mut self, st: &St, rv: &Rvalue, x: VarId, ty: ITy) -> Vec<Prop> {
        let xv = Term::Var(x);
        match rv {
            Rvalue::Use(op) => self
                .term_of(st, op)
                .map(|t| Prop::Eq(xv, t))
                .into_iter()
                .collect(),
            Rvalue::Len(p) => self
                .len_term(st, p)
                .map(|t| Prop::Eq(xv, t))
                .into_iter()
                .collect(),
            Rvalue::Cast(op, _) => {
                let Some(t) = self.term_of(st, op) else {
                    return Vec::new();
                };
                let exact = match self.op_ity(op) {
                    Some(src) if range_sub(src, ty) => true,
                    _ => self.entails(&st.cons, &in_range(&t, ty)),
                };
                if exact {
                    vec![Prop::Eq(xv, t)]
                } else {
                    Vec::new()
                }
            }
            Rvalue::BinaryOp(bo, a, b) => {
                let (Some(ta), Some(tb)) = (self.term_of(st, a), self.term_of(st, b)) else {
                    return Vec::new();
                };
                match bo {
                    // phép bao: chính xác khi kết quả toán học chứng minh được là trong kiểu
                    BinOp::AddWrap | BinOp::SubWrap | BinOp::MulWrap => {
                        let Some(e) = Self::exact_bin(*bo, ta, tb) else {
                            return Vec::new();
                        };
                        if self.entails(&st.cons, &in_range(&e, ty)) {
                            vec![Prop::Eq(xv, e)]
                        } else {
                            Vec::new()
                        }
                    }
                    // chia/dư cho hằng k > 0 khi số bị chia a ≥ 0 (không dấu: luôn; có dấu: kernel chứng minh a ≥ 0 trên đường — khi đó chia
                    // cắt về 0 = chia sàn): k·x ≤ a ≤ k·x + k − 1 ; 0 ≤ x ≤ k − 1 ∧ x ≤ a
                    BinOp::Div | BinOp::Rem => {
                        let Term::Int(k) = tb else { return Vec::new() };
                        if k <= I256::ZERO {
                            return Vec::new();
                        }
                        if ty.signed
                            && !self.entails(&st.cons, &Prop::Le(Term::Int(I256::ZERO), ta.clone()))
                        {
                            return Vec::new();
                        }
                        let Some(km1) = k.checked_sub(I256::from_i128(1)) else {
                            return Vec::new();
                        };
                        if *bo == BinOp::Div {
                            let kx = Term::mul(Term::Int(k), xv);
                            vec![
                                Prop::Le(kx.clone(), ta.clone()),
                                Prop::Le(ta, Term::add(kx, Term::Int(km1))),
                            ]
                        } else {
                            vec![
                                Prop::Le(Term::Int(I256::ZERO), xv.clone()),
                                Prop::Le(xv.clone(), Term::Int(km1)),
                                Prop::Le(xv, ta),
                            ]
                        }
                    }
                    _ => Vec::new(),
                }
            }
            Rvalue::UnaryOp(UnOp::Neg, a) => {
                let Some(t) = self.term_of(st, a) else {
                    return Vec::new();
                };
                let e = Term::Neg(Box::new(t));
                if self.entails(&st.cons, &in_range(&e, ty)) {
                    vec![Prop::Eq(xv, e)]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    fn rhs_bool(&self, st: &St, rv: &Rvalue) -> Option<Prop> {
        match rv {
            Rvalue::Use(op) => self.bool_of(st, op),
            Rvalue::UnaryOp(UnOp::Not, a) => self.bool_of(st, a).map(Prop::not),
            Rvalue::CastFits(op, t) => {
                let tm = self.term_of(st, op)?;
                Some(in_range(&tm, ity(t)?))
            }
            Rvalue::BinaryOp(bo, a, b) => {
                if let (Some(ta), Some(tb)) = (self.term_of(st, a), self.term_of(st, b)) {
                    return Some(match bo {
                        BinOp::Eq => Prop::Eq(ta, tb),
                        BinOp::Ne => Prop::Ne(ta, tb),
                        BinOp::Lt => Prop::Lt(ta, tb),
                        BinOp::Le => Prop::Le(ta, tb),
                        BinOp::Gt => Prop::Lt(tb, ta),
                        BinOp::Ge => Prop::Le(tb, ta),
                        _ => return None,
                    });
                }
                let (pa, pb) = (self.bool_of(st, a)?, self.bool_of(st, b)?);
                match bo {
                    BinOp::BitAnd => Some(Prop::and(vec![pa, pb])),
                    BinOp::Eq => Some(Prop::Or(vec![
                        Prop::and(vec![pa.clone(), pb.clone()]),
                        Prop::and(vec![pa.not(), pb.not()]),
                    ])),
                    BinOp::Ne => Some(Prop::Or(vec![
                        Prop::and(vec![pa.clone(), pb.clone().not()]),
                        Prop::and(vec![pa.not(), pb]),
                    ])),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn assign(&mut self, st: &mut St, p: &Place, rv: &Rvalue) {
        let l = p.local.index();
        if !p.projection.is_empty() {
            self.forget_projected(st, l);
            return;
        }
        if let Some(ty) = self.sh.int[l] {
            let x = self.fresh(ty);
            let facts = self.rhs_int(st, rv, x, ty);
            st.ver.insert(l, x);
            st.cons.extend(facts);
        } else if self.sh.boolean[l] {
            match self.rhs_bool(st, rv) {
                Some(d) if !bounded_bool(&d) => {
                    st.bdef.remove(&l);
                    self.out.gave_up = Some("Vượt giới hạn cây logic".into());
                }
                Some(d) => {
                    st.bdef.insert(l, d);
                }
                None => {
                    st.bdef.remove(&l);
                }
            }
        } else if self.sh.slice[l] {
            let x = self.fresh(usize_ty());
            if let Some(t) = self.ref_len(st, rv) {
                st.cons.push(Prop::Eq(Term::Var(x), t));
            }
            st.lenv.insert(l, x);
        } else {
            st.noovf.remove(&l);
            st.pend.remove(&l);
            if let Rvalue::CheckedBinaryOp(bo, a, b) = rv
                && !self.sh.borrowed[l]
                && let GTy::Tuple(ts) = &self.body.locals[l].ty
                && let Some(ty) = ts.first().and_then(ity)
                && let (Some(ta), Some(tb)) = (self.term_of(st, a), self.term_of(st, b))
                && let Some(e) = Self::exact_bin(*bo, ta, tb)
            {
                st.pend.insert(l, (e, ty));
            }
        }
    }

    fn stmt(&mut self, st: &mut St, k: &StatementKind) {
        match k {
            StatementKind::Assign(p, rv) => self.assign(st, p, rv),
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                self.havoc(st, l.index())
            }
            StatementKind::Wipe(p) => {
                if p.projection.is_empty() {
                    self.havoc(st, p.local.index());
                } else {
                    self.forget_projected(st, p.local.index());
                }
            }
            StatementKind::FakeRead(..) | StatementKind::Nop => {}
        }
    }
}

/// Ứng viên ở một điểm cắt: mệnh đề và cờ "còn sống".
type Cands = BTreeMap<usize, Vec<(Prop, bool)>>;

impl Ck<'_> {
    fn region_start(&mut self, c: usize, cands: &Cands) -> St {
        let mut st = self.fresh_state();
        if self.heads.contains(&c) {
            // R8: vào đầu vòng `c` ⇒ chụp biến bóng `g_c := x` (biến bóng của vòng khác giữ nguyên = biến mới, ràng buộc bởi ứng viên)
            let vs: Vec<(usize, VarId)> = st.ver.iter().map(|(l, v)| (*l, *v)).collect();
            for (l, v) in vs {
                st.ghost.insert((c, l), v);
            }
        }
        if let Some(v) = cands.get(&c) {
            for (p, alive) in v {
                if *alive && let Some((t, m, r)) = as_cong(p) {
                    // giả thiết `t ≡ r (mod m)` ⇔ ∃q. t = m·q + r: q mới, kiểu phải chứa mọi thương của `t` (không có thì bỏ giả thiết)
                    if let Some(t) = subst_t(t, &st)
                        && let Some(qty) = quotient_ty(&t, m, &self.decls)
                    {
                        let q = self.fresh(qty);
                        st.cons.push(Prop::Eq(t, cong_rhs(q, m, r)));
                    }
                    continue;
                }
                if *alive && let Some(q) = subst_p(p, &st) {
                    st.cons.push(q);
                }
            }
        }
        st
    }

    /// Kiểm mọi ứng viên còn sống của điểm cắt `c` trên trạng thái tới `st`; trả chỉ số những mệnh đề KHÔNG chứng minh được.
    fn check_cut(&mut self, c: usize, st: &St, cands: &Cands) -> Vec<usize> {
        let mut fails = Vec::new();
        let Some(v) = cands.get(&c) else { return fails };
        let v = v.clone();
        for (i, (p, alive)) in v.iter().enumerate() {
            if !*alive {
                continue;
            }
            let ok = if let Some((t, m, r)) = as_cong(p) {
                match subst_t(t, st) {
                    Some(t) => self.cong_holds(&st.cons, &t, m, r),
                    None => false,
                }
            } else {
                match subst_p(p, st) {
                    Some(g) => self.entails(&st.cons, &g),
                    None => false,
                }
            };
            if !ok {
                fails.push(i);
            }
        }
        // đường tới không khả thi ⇒ không tới được `c` theo đường này ⇒ mọi ứng viên đúng rỗng
        if !fails.is_empty() && self.dead(&st.cons) {
            fails.clear();
        }
        fails
    }

    /// Duyệt vùng bắt đầu ở điểm cắt `start`. Houdini: trả (điểm cắt, chỉ số) thất bại. Final: ghi kết quả từng `Assert`.
    fn walk(&mut self, start: usize, cands: &Cands, mode: Mode) -> Vec<(usize, usize)> {
        let body = self.body;
        let mut fails = Vec::new();
        let st0 = self.region_start(start, cands);
        let mut stack = vec![(start, st0)];
        while let Some((bb, mut st)) = stack.pop() {
            if self.out.queries > self.opts.max_queries {
                self.out.gave_up = Some("vượt số truy vấn".into());
                return fails;
            }
            let data = &body.blocks[bb];
            for s in &data.statements {
                self.stmt(&mut st, &s.kind);
            }
            let Some(term) = &data.terminator else {
                continue;
            };
            let mut edges: Vec<(usize, St)> = Vec::new();
            match &term.kind {
                TerminatorKind::Goto(t) => edges.push((t.index(), st)),
                TerminatorKind::Drop { target, .. } => edges.push((target.index(), st)),
                TerminatorKind::Unreachable => {}
                TerminatorKind::Return => {
                    if mode == Mode::Final
                        && let Some((lo, hi)) = self.opts.ret_goal.clone()
                    {
                        let ok = match st.ver.get(&0) {
                            Some(v) if self.sh.int[0].is_some() => {
                                let x = Term::Var(*v);
                                let g = Prop::And(vec![Prop::Le(lo, x.clone()), Prop::Le(x, hi)]);
                                self.entails(&st.cons, &g)
                            }
                            _ => false,
                        } || self.dead(&st.cons);
                        if !ok {
                            self.out.ret_ok = Some(false);
                        }
                    }
                }
                TerminatorKind::Call {
                    dest,
                    target,
                    callee,
                    args,
                    ..
                } => {
                    // `<[T]>::len(r)` = độ dài lát mà `r` trỏ tới (tính TRƯỚC khi đích bị quên)
                    let len_val = match (callee, args.as_slice()) {
                        (gt_mir::Callee::Fn { node, .. }, [a])
                            if self.opts.len_fns.contains(node) =>
                        {
                            self.ref_len(&st, &Rvalue::Use(a.clone()))
                        }
                        _ => None,
                    };
                    if dest.projection.is_empty() {
                        let d = dest.local.index();
                        self.havoc(&mut st, d);
                        if let Some(t) = len_val
                            && self.sh.int[d].is_some()
                            && let Some(v) = st.ver.get(&d)
                        {
                            st.cons.push(Prop::Eq(Term::Var(*v), t));
                        }
                        // R9 §8: tóm tắt trả về ĐÃ XÁC NHẬN của hàm được gọi
                        if let gt_mir::Callee::Fn { node, .. } = callee
                            && let Some((lo, hi)) = self.opts.ret_iv.get(node)
                            && self.sh.int[d].is_some()
                            && let Some(v) = st.ver.get(&d)
                        {
                            let x = Term::Var(*v);
                            st.cons.push(Prop::Le(lo.clone(), x.clone()));
                            st.cons.push(Prop::Le(x, hi.clone()));
                        }
                    } else {
                        self.forget_projected(&mut st, dest.local.index());
                    }
                    if let gt_mir::Callee::Fn { node, .. } = callee
                        && let Some(f) = self.opts.vec_fns.get(node).copied()
                    {
                        self.vec_call(&mut st, f, args, dest);
                    }
                    if let Some(t) = target {
                        edges.push((t.index(), st));
                    }
                }
                TerminatorKind::Assert {
                    cond,
                    expected,
                    kind,
                    target,
                } => {
                    let goal = self
                        .bool_of(&st, cond)
                        .map(|p| if *expected { p } else { p.not() });
                    if mode == Mode::Final {
                        let ok = match &goal {
                            Some(g) => self.entails(&st.cons, g),
                            None => false,
                        } || self.dead(&st.cons);
                        self.out.asserts.push((bb as u32, kind_name(kind), ok));
                    }
                    // cạnh tiếp: assert đã qua (nếu không chương trình đã dừng)
                    if let Some(g) = goal {
                        st.cons.push(g);
                    }
                    if !*expected
                        && let Operand::Copy(p) | Operand::Move(p) = cond
                        && matches!(p.projection.as_slice(), [PlaceElem::Field(1, _)])
                    {
                        st.noovf.insert(p.local.index());
                    }
                    edges.push((target.index(), st));
                }
                TerminatorKind::SwitchInt {
                    discr,
                    targets,
                    otherwise,
                } => {
                    self.switch_edges(st, discr, targets, otherwise.index(), &mut edges);
                }
            }
            for (succ, s) in edges {
                if self.cut[succ] {
                    if mode == Mode::Final
                        && self.heads.contains(&succ)
                        && self.rpo[succ] <= self.rpo[bb]
                    {
                        self.check_rf(succ, &s);
                    }
                    if mode == Mode::Houdini {
                        for i in self.check_cut(succ, &s, cands) {
                            fails.push((succ, i));
                        }
                    }
                } else {
                    stack.push((succ, s));
                }
            }
        }
        fails
    }

    /// R8: trên cạnh LÙI vào đầu vòng `h` với trạng thái `s`, ứng viên `f` sống sót khi kernel chứng minh `f(x) ≤ f(g_h) − 1` và
    /// `f(g_h) ≥ 0`, với `g_h` = giá trị ở lần trước tới `h`.
    fn check_rf(&mut self, h: usize, s: &St) {
        let fs = self.rf.get(&h).cloned().unwrap_or_default();
        let mut dead: Option<bool> = None;
        for (i, f) in fs.iter().enumerate() {
            if self.rf_fail.get(&h).is_some_and(|x| x.contains(&i)) {
                continue;
            }
            let ok = match (subst_t(f, s), ghostify(f, h).and_then(|g| subst_t(&g, s))) {
                (Some(cur), Some(old)) => {
                    let dec = Prop::Le(cur, Term::sub(old.clone(), Term::Int(I256::from_i128(1))));
                    let bnd = Prop::Le(Term::Int(I256::ZERO), old);
                    self.entails(&s.cons, &dec) && self.entails(&s.cons, &bnd)
                }
                _ => false,
            };
            // cạnh lùi không khả thi ⇒ không bao giờ được đi ⇒ không đòi giảm (lập luận dừng chỉ xét cạnh đi vô hạn lần)
            let ok = ok || *dead.get_or_insert_with(|| self.dead(&s.cons));
            if !ok {
                self.rf_fail.entry(h).or_default().insert(i);
            }
        }
    }

    fn switch_edges(
        &mut self,
        st: St,
        discr: &Operand,
        targets: &[(u128, gt_mir::BasicBlock)],
        otherwise: usize,
        edges: &mut Vec<(usize, St)>,
    ) {
        let flag_tmp = match discr {
            Operand::Copy(p) | Operand::Move(p)
                if matches!(p.projection.as_slice(), [PlaceElem::Field(1, _)]) =>
            {
                Some(p.local.index())
            }
            _ => None,
        };
        if let (Some(t), Some(ty)) = (self.term_of(&st, discr), self.op_ity(discr)) {
            let mut others = Vec::new();
            for (v, bb) in targets {
                let mut s = st.clone();
                if let Some(val) = decode(*v, ty) {
                    s.cons.push(Prop::Eq(t.clone(), Term::Int(val)));
                    others.push(Prop::Ne(t.clone(), Term::Int(val)));
                }
                edges.push((bb.index(), s));
            }
            let mut s = st;
            s.cons.extend(others);
            edges.push((otherwise, s));
        } else if let Some(p) = self.bool_of(&st, discr) {
            let vals: BTreeSet<u128> = targets.iter().map(|(v, _)| *v).collect();
            for (v, bb) in targets {
                let mut s = st.clone();
                s.cons.push(match v {
                    0 => p.clone().not(),
                    1 => p.clone(),
                    _ => Prop::False,
                });
                if *v == 0
                    && let Some(l) = flag_tmp
                {
                    s.noovf.insert(l);
                }
                edges.push((bb.index(), s));
            }
            let mut s = st;
            let only0 = vals.len() == 1 && vals.contains(&0);
            let only1 = vals.len() == 1 && vals.contains(&1);
            if only0 {
                s.cons.push(p);
            } else if only1 {
                s.cons.push(p.not());
                if let Some(l) = flag_tmp {
                    s.noovf.insert(l);
                }
            }
            edges.push((otherwise, s));
        } else {
            for (_, bb) in targets {
                edges.push((bb.index(), st.clone()));
            }
            edges.push((otherwise, st));
        }
    }
}

/// Kiểm một thân với ỨNG VIÊN bất biến `cands[bb]` ở đầu mỗi khối (chỉ dùng ở điểm cắt; vắng/rỗng = không có ứng viên).
/// Kết quả độc lập với độ đúng của ứng viên: mọi `Assert` "đã chứng minh" đều có chứng chỉ được kernel chấp nhận từ bất biến QUY NẠP.
#[must_use]
pub fn check_body(body: &Body, cands_in: &[Vec<Prop>], opts: &Options) -> Outcome {
    run(body, cands_in, None, opts).0
}

/// Kết quả R8 cho một đầu vòng (đích của cạnh lùi theo RPO từ `bb0`).
#[derive(Clone, Debug)]
pub struct HeadResult {
    pub head: u32,
    /// ứng viên xếp hạng ĐẦU TIÊN qua được mọi cạnh lùi vào `head` (vắng = chưa chứng minh vòng dừng)
    pub rank: Option<Term>,
    /// NGHIÊN CỨU R7: MỌI ứng viên qua được (mỗi cái cho một cận số vòng hợp lệ `f(lúc vào) + 1`; lấy min để cận khít hơn)
    pub ranks: Vec<Term>,
    /// NGHIÊN CỨU R7 bước 3 (`Options::rank_max`): số `M` sao cho `min_i f_i ≤ M` ở MỌI lần tới `head` (bất biến đã quy nạp ở `head` +
    /// cận kiểu; kernel chứng nhận `bất biến ⊢ f_i ≤ M`). Một lần vào vòng đi tối đa `max(M + 1, 0)` cạnh lùi.
    pub max_at_head: Option<i128>,
    /// NGHIÊN CỨU R7 bước 4 (`Options::rank_param`): các biểu thức `g` trên local THAM SỐ ỔN ĐỊNH (xem `stable_params`) sao cho, với một
    /// hàm xếp hạng qua được `f_i`, kernel chứng nhận `bất biến ở head ⊢ f_i ≤ g`. Mỗi `g` cho cận `max(g(tham số) + 1, 0)` cho một lần vào.
    pub param_bounds: Vec<Term>,
    pub tried: usize,
}

#[derive(Clone, Debug, Default)]
pub struct TermOutcome {
    pub heads: Vec<HeadResult>,
}

impl TermOutcome {
    /// Có ít nhất một đầu vòng và MỌI vòng của thân có hàm xếp hạng được kernel chứng nhận ⇒ mọi thực thi của thân (không tính lời gọi) là hữu hạn.
    #[must_use]
    pub fn all_proven(&self) -> bool {
        !self.heads.is_empty() && self.heads.iter().all(|h| h.rank.is_some())
    }
}

/// NGHIÊN CỨU R8 (docs/research/R8_RANKING.md): như `check_body`, thêm biến bóng ở mọi đầu vòng và kiểm ứng viên hàm xếp hạng `rf[h]`.
///
/// Lập luận dừng (với MỌI thứ tự khối, ở đây RPO): giả sử thực thi vô hạn; gọi `H` là tập khối thăm vô hạn lần và `h*` khối có chỉ số RPO
/// nhỏ nhất trong `H`. Sau một lúc thực thi ở trong `H`, nên MỌI lần tới `h*` đi qua cạnh `u → h*` với `rpo[u] ≥ rpo[h*]` (cạnh lùi) ⇒
/// mỗi lần, `f(x)` giảm ít nhất 1 so với lần tới `h*` trước (biến bóng) và luôn ≥ 0: dãy số nguyên giảm ngặt bị chặn dưới — mâu thuẫn.
/// Bất biến có biến bóng là bất biến của chương trình đã gắn `g_h := x` ở đầu `h` (Houdini như R1). Lời gọi hàm coi như dừng (đệ quy do
/// M8 xử lý riêng).
#[must_use]
pub fn check_body_term(
    body: &Body,
    cands_in: &[Vec<Prop>],
    rf: &BTreeMap<usize, Vec<Term>>,
    opts: &Options,
) -> (Outcome, TermOutcome) {
    run(body, cands_in, Some(rf), opts)
}

/// Thay `Var(l)` (local) bằng biến bóng của đầu vòng `h`; biến khác ⇒ `None`.
fn ghostify(t: &Term, h: usize) -> Option<Term> {
    Some(match t {
        Term::Int(v) => Term::Int(*v),
        Term::Var(v) if *v < LEN_BASE => Term::Var(ghost_var(h, *v as usize)?),
        Term::Add(a, b) => Term::add(ghostify(a, h)?, ghostify(b, h)?),
        Term::Sub(a, b) => Term::sub(ghostify(a, h)?, ghostify(b, h)?),
        Term::Mul(a, b) => Term::mul(ghostify(a, h)?, ghostify(b, h)?),
        Term::Neg(a) => Term::Neg(Box::new(ghostify(a, h)?)),
        _ => return None,
    })
}

/// NGHIÊN CỨU R7 bước 4: tham số (local `1..=arg_count`) KHÔNG BAO GIỜ bị ghi, xoá (`Wipe`), `StorageLive/Dead`, mượn hay làm đích lời gọi trong thân ⇒ giá trị ở mọi điểm
/// bằng giá trị lúc vào hàm (xét theo cú pháp MIR, bảo thủ: mọi phép chiếu, mọi loại mượn đều tính).
#[must_use]
pub fn stable_params(body: &Body) -> Vec<usize> {
    let mut bad = vec![false; body.locals.len()];
    for bd in &body.blocks {
        for st in &bd.statements {
            match &st.kind {
                StatementKind::Assign(pl, rv) => {
                    bad[pl.local.index()] = true;
                    if let Rvalue::Ref(_, _, q) = rv {
                        bad[q.local.index()] = true;
                    }
                }
                StatementKind::Wipe(pl) => bad[pl.local.index()] = true,
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                    bad[l.index()] = true;
                }
                StatementKind::FakeRead(..) | StatementKind::Nop => {}
            }
        }
        if let Some(t) = &bd.terminator
            && let TerminatorKind::Call { dest, .. } = &t.kind
        {
            bad[dest.local.index()] = true;
        }
    }
    (1..=body.arg_count)
        .filter(|&l| l < bad.len() && !bad[l])
        .collect()
}

/// Các cạnh lùi `(u, h)` theo RPO từ `bb0` (chỉ khối tới được): `rpo[h] ≤ rpo[u]`.
#[must_use]
pub fn retreating_edges(body: &Body) -> Vec<(usize, usize)> {
    let reach = reachable(body);
    let rpo = rpo_index(body, &reach);
    let n = body.blocks.len();
    let mut out = Vec::new();
    for (b, bd) in body.blocks.iter().enumerate() {
        if !reach[b] {
            continue;
        }
        if let Some(t) = &bd.terminator {
            for s in t.kind.successors() {
                let s = s.index();
                if s < n && rpo[s] <= rpo[b] {
                    out.push((b, s));
                }
            }
        }
    }
    out
}

fn reachable(body: &Body) -> Vec<bool> {
    let n = body.blocks.len();
    let mut reach = vec![false; n];
    if n == 0 {
        return reach;
    }
    reach[0] = true;
    let mut stack = vec![0usize];
    while let Some(b) = stack.pop() {
        if let Some(t) = &body.blocks[b].terminator {
            for s in t.kind.successors() {
                let s = s.index();
                if s < n && !reach[s] {
                    reach[s] = true;
                    stack.push(s);
                }
            }
        }
    }
    reach
}

fn invalid_body(reason: &str, opts: &Options) -> (Outcome, TermOutcome) {
    (
        Outcome {
            gave_up: Some(reason.into()),
            // có mục tiêu trả về mà không duyệt được ⇒ KHÔNG xác nhận
            ret_ok: opts.ret_goal.as_ref().map(|_| false),
            ..Outcome::default()
        },
        TermOutcome::default(),
    )
}

fn run(
    body: &Body,
    cands_in: &[Vec<Prop>],
    rf: Option<&BTreeMap<usize, Vec<Term>>>,
    opts: &Options,
) -> (Outcome, TermOutcome) {
    let n = body.blocks.len();
    if n == 0 {
        return invalid_body("MIR không có khối vào", opts);
    }
    let reach = reachable(body);
    let mut preds = vec![0usize; n];
    for (b, bd) in body.blocks.iter().enumerate() {
        if !reach[b] {
            continue;
        }
        if let Some(t) = &bd.terminator {
            for s in t.kind.successors() {
                if s.index() < n {
                    preds[s.index()] += 1;
                } else {
                    return invalid_body("Đích MIR ngoài phạm vi", opts);
                }
            }
        } else {
            return invalid_body("Khối MIR tới được thiếu terminator", opts);
        }
    }
    let cut: Vec<bool> = (0..n)
        .map(|b| reach[b] && (b == 0 || preds[b] >= 2))
        .collect();
    let rpo = rpo_index(body, &reach);
    // R8: đầu vòng = đích của cạnh lùi; luôn là điểm cắt (bb0, hoặc có cạnh tới theo cây DFS + cạnh lùi ⇒ ≥ 2 cạnh tới)
    let mut heads = BTreeSet::new();
    if rf.is_some() {
        for (b, bd) in body.blocks.iter().enumerate() {
            if !reach[b] {
                continue;
            }
            if let Some(t) = &bd.terminator {
                for s in t.kind.successors() {
                    let s = s.index();
                    if s < n && rpo[s] <= rpo[b] {
                        heads.insert(s);
                    }
                }
            }
        }
    }
    let mut ck = Ck {
        body,
        sh: shape(body, &opts.vec_fns),
        opts: opts.clone(),
        next: 0,
        decls: BTreeMap::new(),
        cache: BTreeMap::new(),
        cut: cut.clone(),
        out: Outcome::default(),
        heads: heads.clone(),
        rpo: rpo.clone(),
        rf: rf.cloned().unwrap_or_default(),
        rf_fail: BTreeMap::new(),
    };
    let mut cands: Cands = BTreeMap::new();
    for (b, &is_cut) in cut.iter().enumerate() {
        if is_cut {
            // ứng viên ở đầu vòng `b` không được nhắc biến bóng của CHÍNH `b` (bị chụp lại khi vào `b`, nên kiểm và giả thiết lệch nhau)
            let v: Vec<(Prop, bool)> = cands_in
                .get(b)
                .map(|v| {
                    v.iter()
                        .filter(|p| {
                            !pvars(p)
                                .iter()
                                .any(|x| ghost_of(*x).is_some_and(|(h, _)| h == b))
                        })
                        .map(|p| (p.clone(), true))
                        .collect()
                })
                .unwrap_or_default();
            ck.out.candidates += v.len();
            cands.insert(b, v);
        }
    }
    ck.out.cut_points = cands.len();
    // Houdini: loại tới điểm bất động. Thứ tự loại không đổi kết quả (mọi mệnh đề thuộc tập quy nạp LỚN NHẤT luôn được chứng minh khi giả thiết
    // còn chứa tập đó — Flanagan–Leino 2001), nên áp dụng loại NGAY và dùng worklist theo thứ tự hậu-thứ-tự-ngược (RPO): bỏ ứng viên ở `c` chỉ làm
    // YẾU giả thiết của vùng bắt đầu ở `c` (đích của vùng khác chỉ bớt mục tiêu ⇒ kết quả cũ vẫn đúng), nên chỉ duyệt lại vùng của `c`.
    // Code không vòng lặp: đúng MỘT lượt.
    let mut dirty: BTreeSet<(usize, usize)> = cands.keys().map(|&c| (rpo[c], c)).collect();
    // cạnh vào: trạng thái tuỳ ý (chỉ cận kiểu) + giả thiết cạnh vào
    if n > 0 {
        let mut st = ck.fresh_state();
        for p in &opts.entry_assumptions {
            if let Some(q) = subst_p(p, &st) {
                st.cons.push(q);
            }
        }
        for i in ck.check_cut(0, &st, &cands) {
            if let Some(v) = cands.get_mut(&0) {
                v[i].1 = false;
            }
        }
    }
    let walk_cap = ck.opts.max_passes.saturating_mul(cands.len().max(1));
    let mut walks = 0usize;
    while let Some(&(r, c)) = dirty.iter().next() {
        dirty.remove(&(r, c));
        walks += 1;
        if walks > walk_cap {
            ck.out.gave_up = Some("vượt số lượt Houdini".into());
        }
        let fails = if ck.out.gave_up.is_none() {
            ck.walk(c, &cands, Mode::Houdini)
        } else {
            Vec::new()
        };
        if ck.out.gave_up.is_some() {
            for v in cands.values_mut() {
                for e in v.iter_mut() {
                    e.1 = false;
                }
            }
            break;
        }
        for (t, i) in fails {
            if let Some(v) = cands.get_mut(&t)
                && let Some(e) = v.get_mut(i)
                && e.1
            {
                e.1 = false;
                dirty.insert((rpo[t], t));
            }
        }
    }
    ck.out.passes = walks;
    ck.out.kept = cands
        .values()
        .map(|v| v.iter().filter(|e| e.1).count())
        .sum();
    // lượt cuối: chứng minh `Assert` từ bất biến đã quy nạp (không giới hạn truy vấn nữa thì vẫn có giới hạn: bỏ cuộc ⇒ chưa chứng minh)
    ck.opts.max_queries = ck.out.queries.saturating_add(opts.max_queries);
    let cuts: Vec<usize> = cands.keys().copied().collect();
    for c in cuts {
        ck.walk(c, &cands, Mode::Final);
    }
    // lượt cuối bị ngắt: `Assert` tới được mà chưa duyệt ⇒ dòng "chưa chứng minh"; dòng đã ghi vẫn hợp lệ
    let visited: BTreeSet<u32> = ck.out.asserts.iter().map(|a| a.0).collect();
    for (b, bd) in body.blocks.iter().enumerate() {
        if let Some(t) = &bd.terminator
            && let TerminatorKind::Assert { kind, .. } = &t.kind
            && !visited.contains(&(b as u32))
        {
            // khối không tới được theo cú pháp CFG: chứng minh tầm thường
            if !reach[b] {
                ck.out.dead_asserts += 1;
            }
            ck.out.asserts.push((b as u32, kind_name(kind), !reach[b]));
        }
    }
    // R8: bỏ cuộc ở bất kỳ đâu ⇒ có thể còn cạnh lùi chưa kiểm ⇒ không vòng nào được coi là dừng (fail-closed)
    let gave_up = ck.out.gave_up.is_some();
    // R9 §8: bỏ cuộc ⇒ có thể còn `Return` chưa duyệt ⇒ tóm tắt không được xác nhận (fail-closed)
    if opts.ret_goal.is_some() {
        ck.out.ret_ok = Some(!gave_up && ck.out.ret_ok != Some(false));
    }
    let mut term = TermOutcome::default();
    for &h in &heads {
        let tried = ck.rf.get(&h).map_or(0, Vec::len);
        let fail = ck.rf_fail.get(&h).cloned().unwrap_or_default();
        let pick = if gave_up || !cut[h] {
            None
        } else {
            (0..tried).find(|i| !fail.contains(i))
        };
        let ranks = if pick.is_some() {
            (0..tried)
                .filter(|i| !fail.contains(i))
                .filter_map(|i| ck.rf.get(&h).and_then(|v| v.get(i)).cloned())
                .collect()
        } else {
            Vec::new()
        };
        let max_at_head = if opts.rank_max && pick.is_some() {
            ck.rank_max(h, &cands, &ranks)
        } else {
            None
        };
        let param_bounds = if opts.rank_param && pick.is_some() {
            ck.rank_param(h, &cands, &ranks)
        } else {
            Vec::new()
        };
        term.heads.push(HeadResult {
            head: h as u32,
            rank: pick.and_then(|i| ck.rf.get(&h).and_then(|v| v.get(i)).cloned()),
            ranks,
            max_at_head,
            param_bounds,
            tried,
        });
    }
    (ck.out, term)
}

/// Tuỳ chọn cho `body` lấy từ thông tin chương trình: giả thiết cạnh vào và các hàm `len` của prelude.
#[must_use]
pub fn options_for(body: &Body, info: &gt_oblig::analysis::ProgInfo) -> Options {
    Options {
        entry_assumptions: entry_assumptions(body, info),
        len_fns: info
            .keys
            .iter()
            .filter(|(_, k)| k.as_str() == "$prelude::[T0]::len")
            .map(|(n, _)| *n)
            .collect(),
        vec_fns: if gt_oblig::analysis::vec_len_on() {
            info.keys
                .iter()
                .filter_map(|(n, k)| vec_fn_of(k).map(|f| (*n, f)))
                .collect()
        } else {
            BTreeMap::new()
        },
        ret_goal: ret_goal_of(body, info),
        ..Options::default()
    }
}

/// R9 §8: tóm tắt trả về mà M7 tính cho `body` (nếu có), làm MỤC TIÊU cho bộ kiểm. Không phải giả thiết.
#[must_use]
pub fn ret_goal_of(body: &Body, info: &gt_oblig::analysis::ProgInfo) -> Option<(Term, Term)> {
    use gt_oblig::interval::B;
    if body.kind != gt_mir::BodyKind::Fn {
        return None;
    }
    let iv = info.ret_iv.get(&body.node)?;
    match (iv.lo, iv.hi) {
        (B::Fin(lo), B::Fin(hi)) => Some((Term::Int(lo), Term::Int(hi))),
        _ => None,
    }
}

/// Giả thiết cạnh vào của `body` theo đúng chính sách của M7: `⊳` của hàm có trong `assume_pre` (được kiểm ở mọi lời gọi trực tiếp).
#[must_use]
pub fn entry_assumptions(body: &Body, info: &gt_oblig::analysis::ProgInfo) -> Vec<Prop> {
    if body.kind != gt_mir::BodyKind::Fn || !info.assume_pre.contains(&body.node) {
        return Vec::new();
    }
    info.pre
        .get(&body.node)
        .into_iter()
        .flatten()
        .filter_map(|cp| cp.prop.clone())
        .collect()
}

/// Vị trí của từng khối trong hậu-thứ-tự-ngược từ `bb0` (khối không tới được: `usize::MAX`).
fn rpo_index(body: &Body, reach: &[bool]) -> Vec<usize> {
    let n = body.blocks.len();
    let mut idx = vec![usize::MAX; n];
    if n == 0 {
        return idx;
    }
    let succ = |b: usize| -> Vec<usize> {
        body.blocks[b]
            .terminator
            .as_ref()
            .map(|t| {
                t.kind
                    .successors()
                    .into_iter()
                    .map(|s| s.index())
                    .filter(|&s| s < n)
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut seen = vec![false; n];
    let mut post = Vec::with_capacity(n);
    let mut stack: Vec<(usize, Vec<usize>)> = vec![(0, succ(0))];
    seen[0] = true;
    while let Some(top) = stack.last_mut() {
        if let Some(s) = top.1.pop() {
            if !seen[s] {
                seen[s] = true;
                let ss = succ(s);
                stack.push((s, ss));
            }
        } else {
            post.push(top.0);
            stack.pop();
        }
    }
    for (i, b) in post.iter().rev().enumerate() {
        if reach[*b] {
            idx[*b] = i;
        }
    }
    idx
}
