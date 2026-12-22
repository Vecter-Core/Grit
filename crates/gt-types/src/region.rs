//! Region (lifetime có tên) ở chữ ký hàm — M4.5, `docs/spec/regions.md`. M4 KHÔNG suy luận region trong thân hàm (việc của M6);
//! module này chỉ trích xuất bảng region của từng chữ ký (kèm luật elision) để M6 dùng lại, không thiết kế lại.
use gt_ast::{Path, Type, TypeKind};

/// Một vị trí region trong chữ ký.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RegionRef {
    /// `'a` do người dùng ghi (không gồm dấu `'`).
    Named(String),
    /// `'static`.
    Static,
    /// Region ẩn (elision) của tham chiếu đầu vào thứ `n` (đánh số theo thứ tự xuất hiện, `self` đầu tiên).
    Anon(u32),
}

/// Bảng region của một chữ ký hàm (khoá: NodeId của hàm/thành viên).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegionSig {
    /// Lifetime khai báo ở CHÍNH hàm này (không gồm của impl/trait chứa nó), theo thứ tự khai báo.
    pub declared: Vec<String>,
    /// Với mỗi tham số (kể cả `self` đứng đầu): các vị trí region của nó, theo thứ tự duyệt trước.
    pub inputs: Vec<Vec<RegionRef>>,
    /// Các vị trí region của kiểu trả về, theo thứ tự duyệt trước; vị trí ẩn đã được gán theo luật elision.
    pub output: Vec<RegionRef>,
    /// Song song với `inputs`: vị trí đó đến từ kiểu của impl (`Self` trong `⊐ Holder<'a>`) chứ không phải do chữ ký tự ghi.
    /// M6 dùng để so chữ ký impl với trait (không tính vị trí của `Self`); luật elision cũng không đếm chúng.
    pub input_self: Vec<Vec<bool>>,
    /// Song song với `output`: vị trí đến từ `Self`.
    pub output_self: Vec<bool>,
    /// Song song với `output` (V4-01 R2): vị trí đó BẤT BIẾN (dưới `&!`, trong `*μ`, hoặc trong tham số/vùng của ADT chưa chứng minh hiệp biến).
    /// Ở vị trí bất biến impl không được đổi quan hệ của region so với trait (không nới thành `'static`, không thu hẹp theo tập đầu vào).
    pub output_inv: Vec<bool>,
    /// Số vị trí region của kiểu `Self` ở đầu đề impl (0 với trait và hàm thường).
    pub self_lts: usize,
    /// FB-TRAITLT-4: chỗ `Self` được viết trong từng tham số, rồi trong kiểu trả về (xem `self_positions`).
    pub self_at: Vec<Vec<usize>>,
}

/// Một vị trí region: tên (nếu ghi) và có đến từ `Self` không.
pub(crate) type Slot = (Option<String>, bool);

/// Mọi vị trí region trong một kiểu (theo thứ tự duyệt trước): mỗi `&…`, rồi mỗi tham số lifetime của kiểu đường dẫn
/// (`Holder<'a>` — ADR-021; bỏ trống thì mỗi tham số là một vị trí ẩn). `Some(tên)` nếu ghi lifetime, `None` nếu ẩn.
/// `lt_count` cho biết kiểu đường dẫn có bao nhiêu tham số lifetime; `self_slots` là các vị trí của kiểu `Self` (impl).
/// Không đi vào kiểu hàm `ƒ(…)`: nó có phạm vi elision riêng.
pub(crate) fn slots(
    t: &Type,
    out: &mut Vec<Slot>,
    lt_count: &dyn Fn(&Path) -> usize,
    self_slots: &[Option<String>],
) {
    collect_slots(t, out, lt_count, self_slots, false);
}

/// Với mỗi chỗ viết `Self` trong `t`: số vị trí region KHÔNG thuộc `Self` đứng trước nó. Có cả ở trait, nơi `Self` chưa biết có lifetime nào.
pub(crate) fn self_positions(t: &Type, lt_count: &dyn Fn(&Path) -> usize) -> Vec<usize> {
    let mut sl = Vec::new();
    slots(t, &mut sl, lt_count, &[None]);
    let mut before = 0usize;
    let mut out = Vec::new();
    for (_, is_self) in sl {
        if is_self {
            out.push(before);
        } else {
            before += 1;
        }
    }
    out
}

/// Chọn impl cũng xoá vùng lồng trong kiểu hàm, kể cả vùng có phạm vi elision riêng.
pub(crate) fn header_slots(t: &Type, lt_count: &dyn Fn(&Path) -> usize) -> Vec<Slot> {
    let mut out = Vec::new();
    collect_slots(t, &mut out, lt_count, &[], true);
    out
}

fn collect_slots(
    t: &Type,
    out: &mut Vec<Slot>,
    lt_count: &dyn Fn(&Path) -> usize,
    self_slots: &[Option<String>],
    header: bool,
) {
    let visit =
        |ty: &Type, dst: &mut Vec<Slot>| collect_slots(ty, dst, lt_count, self_slots, header);
    match &t.kind {
        TypeKind::SelfType => {
            out.extend(self_slots.iter().map(|s| (s.clone(), true)));
        }
        TypeKind::Ref {
            lifetime, inner, ..
        } => {
            out.push((lifetime.as_ref().map(|l| l.name.clone()), false));
            visit(inner, out);
        }
        TypeKind::Path {
            path,
            lifetimes,
            args,
        } => {
            if lifetimes.is_empty() {
                out.extend(std::iter::repeat_n((None, false), lt_count(path)));
            } else {
                out.extend(lifetimes.iter().map(|l| (Some(l.name.clone()), false)));
            }
            for a in args {
                visit(a, out);
            }
        }
        TypeKind::Array { elem, .. } => visit(elem, out),
        TypeKind::Slice(inner) | TypeKind::RawPtr { inner, .. } => {
            visit(inner, out);
        }
        TypeKind::Tuple(v) => {
            for a in v {
                visit(a, out);
            }
        }
        TypeKind::Fn { params, ret, .. } if header => {
            for param in params {
                visit(param, out);
            }
            if let Some(result) = ret {
                visit(result, out);
            }
        }
        TypeKind::Fn { .. } | TypeKind::Never | TypeKind::Prim(_) => {}
    }
}

/// V4-01 (R2): song song với `slots` (CÙNG thứ tự duyệt), cho biết mỗi vị trí region có BẤT BIẾN không. `inv` là ngữ cảnh bao quanh.
/// Bất biến: bên trong `&!`/`*μ`, và mọi tham số kiểu/vùng của ADT trừ lang `Option`/`Result` (`adt_covariant`) — fail-closed: chưa chứng minh
/// hiệp biến thì coi là bất biến (vd `Cell<&'b T>`, `Mutex<…>`). Mảng/slice/tuple/`*□`/`&` giữ ngữ cảnh.
pub(crate) fn slot_invariance(
    t: &Type,
    inv: bool,
    out: &mut Vec<bool>,
    lt_count: &dyn Fn(&Path) -> usize,
    adt_covariant: &dyn Fn(&Path) -> bool,
    self_slot_count: usize,
) {
    match &t.kind {
        TypeKind::SelfType => out.extend(std::iter::repeat_n(inv, self_slot_count)),
        TypeKind::Ref { inner, mutable, .. } => {
            out.push(inv);
            slot_invariance(
                inner,
                inv || *mutable,
                out,
                lt_count,
                adt_covariant,
                self_slot_count,
            );
        }
        TypeKind::Path {
            path,
            lifetimes,
            args,
        } => {
            let inner = inv || !adt_covariant(path);
            let n = if lifetimes.is_empty() {
                lt_count(path)
            } else {
                lifetimes.len()
            };
            out.extend(std::iter::repeat_n(inner, n));
            for a in args {
                slot_invariance(a, inner, out, lt_count, adt_covariant, self_slot_count);
            }
        }
        TypeKind::Array { elem, .. } => {
            slot_invariance(elem, inv, out, lt_count, adt_covariant, self_slot_count);
        }
        TypeKind::Slice(inner) => {
            slot_invariance(inner, inv, out, lt_count, adt_covariant, self_slot_count);
        }
        TypeKind::RawPtr { inner, mutable } => {
            slot_invariance(
                inner,
                inv || *mutable,
                out,
                lt_count,
                adt_covariant,
                self_slot_count,
            );
        }
        TypeKind::Tuple(v) => {
            for a in v {
                slot_invariance(a, inv, out, lt_count, adt_covariant, self_slot_count);
            }
        }
        _ => {}
    }
}

pub(crate) fn region_of(slot: &Option<String>, anon: &mut u32) -> RegionRef {
    match slot {
        Some(n) if n == "static" => RegionRef::Static,
        Some(n) => RegionRef::Named(n.clone()),
        None => {
            let r = RegionRef::Anon(*anon);
            *anon += 1;
            r
        }
    }
}
