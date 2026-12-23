//! Verifier GLIR (Rust thuần, không phụ thuộc LLVM). Trả danh sách lỗi `Gxxxx: …` (rỗng ⇒ hợp lệ). Mã:
//! G01xx cấu trúc khối · G02xx định nghĩa/dùng SSA, slot · G03xx kiểu · G04xx phi. G0310: thứ tự bộ nhớ không hợp lệ cho lệnh nguyên tử.
//! FB-G2-04 (Gemini G2-04): G0106 cạnh vào khối vào; G0107 trùng tên `declare`/`fn`; G0302 `%x = call void`; G0308 `void` ở chỗ giá trị,
//! hằng không nguyên; G0309 kiểu có cỡ tràn `u64` hoặc > `isize::MAX`. ADR-P2-02 Q8 (static ghi được): G0111 hàm khởi tạo, G0112 thứ tự khởi tạo.
//! ADR-P2-13 §4.1(g) (`spawn`): G0113 bước đệm sai vị trí (chỉ đối số 0 của `call @gritrt_spawn`), G0114 đích `@f` sai (không phải `fn` có thân
//! tên `gt.tramp.<chữ số>` chữ ký `(ptr) -> void`; duyệt diff S10/S11 (FB-S11a): MỌI hàm tên bước đệm phải `(ptr) -> void` và không bị gọi trực tiếp).
//! ADR-P2-14: G0116 giá trị hàm bị cấm, G0117 sai đích hoặc chữ ký icall.
//! L17-D2 (ADR §28.3, siết phòng thủ): GL1 G0113 đối số 0 của `gritrt_spawn` phải là `fn @…` (hai chiều); GL2 G0108 `condbr` hai đích trùng;
//! GL3 G0304 `icmp` thứ tự trên `ptr`; GL4 G0115 loại abort ngoài `ABORT_KINDS`; GL5 G0309 chỉ số mảng/số trường > `u32::MAX`; GL7 G0205/G0401
//! thứ tự SSA cùng khối và phi ≥ 1 mục kể cả ở khối không tới được; GL8 G0309 kiểu lồng quá `MAX_TY_DEPTH` (verify trả ngay). (GL6 DỪNG, xem HISTORY.)
use crate::{AtomicOrd, CmpPred, Func, Inst, Module, Opd, Term, Ty};
use std::collections::{BTreeMap, BTreeSet};

/// (ngữ cảnh, toán hạng, khối, chỉ số lệnh, khối tiền nhiệm của phi) → kiểu toán hạng
type OpdTy<'a> = dyn Fn(&mut Cx, &Opd, usize, isize, Option<usize>) -> Option<Ty> + 'a;

struct Cx<'a> {
    m: &'a Module,
    f: &'a Func,
    errs: Vec<String>,
}

impl Cx<'_> {
    fn err(&mut self, code: &str, msg: String) {
        self.errs.push(format!("{code}: @{}: {msg}", self.f.name));
    }
}

/// hàm runtime duy nhất nhận `Opd::Func` (ADR-P2-13 §4.1(g))
const SPAWN: &str = "gritrt_spawn";

/// `@gritrt_spawn` của module là `declare` runtime ĐÚNG chữ ký bảng đóng `(ptr, ptr) -> void` (ADR-P2-13 §4.1(g); duyệt diff S9, FB-S9a):
/// chỉ khi đó `fn @t` ở đối số 0 mới tới runtime. `fn @gritrt_spawn` có thân hoặc `declare` sai chữ ký ⇒ `fn @t` thành `ptr` thường trong
/// thân người dùng (lưu/so/đọc qua được) ⇒ G0113.
fn spawn_is_runtime_decl(m: &Module) -> bool {
    !m.funcs.iter().any(|g| g.name == SPAWN)
        && m.decls
            .iter()
            .any(|d| d.name == SPAWN && d.params == [Ty::Ptr, Ty::Ptr] && d.ret == Ty::Void)
}

/// `gt.tramp.<chữ số>` (khớp `gt_guard::TRAMP_PREFIX`; ít nhất một chữ số)
#[must_use]
pub fn is_tramp_name(n: &str) -> bool {
    n.strip_prefix("gt.tramp.")
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()))
}

/// G0114: đích của `fn @t` làm đối số 0 của `gritrt_spawn` là `fn` CÓ THÂN của module, tên bước đệm, chữ ký `(ptr) -> void`.
fn check_spawn_target(cx: &mut Cx, t: &str) {
    let Some(g) = cx.m.funcs.iter().find(|g| g.name == t) else {
        let why = if cx.m.decls.iter().any(|d| d.name == t) {
            "chỉ được `declare`, không có thân"
        } else {
            "không có trong module"
        };
        cx.err("G0114", format!("đích `fn @{t}` {why}"));
        return;
    };
    if !is_tramp_name(t) {
        cx.err(
            "G0114",
            format!("đích `fn @{t}` không có tên `gt.tramp.<chữ số>`"),
        );
    }
    if g.params.len() != 1 || g.params[0].1 != Ty::Ptr || g.ret != Ty::Void {
        cx.err(
            "G0114",
            format!(
                "đích `fn @{t}` phải có chữ ký `(ptr) -> void` (có {:?} -> {:?})",
                g.params.iter().map(|p| &p.1).collect::<Vec<_>>(),
                g.ret
            ),
        );
    }
}

fn term_targets(t: &Term) -> Vec<&str> {
    match t {
        Term::Br(b) => vec![b],
        Term::CondBr(_, a, b) => vec![a, b],
        Term::Ret(_) | Term::Abort(_) => vec![],
    }
}

fn inst_def(i: &Inst) -> Option<&str> {
    match i {
        Inst::Bin { d, .. }
        | Inst::ICmp { d, .. }
        | Inst::FBin { d, .. }
        | Inst::FUn { d, .. }
        | Inst::FCmp { d, .. }
        | Inst::AtomicLoad { d, .. }
        | Inst::AtomicRmw { d, .. }
        | Inst::CmpXchg { d, .. }
        | Inst::Select { d, .. }
        | Inst::Cast { d, .. }
        | Inst::Load { d, .. }
        | Inst::FieldPtr { d, .. }
        | Inst::IndexPtr { d, .. }
        | Inst::Phi { d, .. } => Some(d),
        Inst::ICall { d, .. } | Inst::Call { d, .. } => d.as_deref(),

        Inst::Store { .. } | Inst::AtomicStore { .. } => None,
    }
}

fn ret_ty(i: &Inst) -> Option<Ty> {
    match i {
        Inst::Bin { ty, .. }
        | Inst::FBin { ty, .. }
        | Inst::FUn { ty, .. }
        | Inst::AtomicLoad { ty, .. }
        | Inst::AtomicRmw { ty, .. }
        | Inst::CmpXchg { ty, .. }
        | Inst::Select { ty, .. }
        | Inst::Load { ty, .. }
        | Inst::Phi { ty, .. } => Some(ty.clone()),
        Inst::ICmp { .. } | Inst::FCmp { .. } => Some(Ty::I1),
        Inst::Cast { to, .. } => Some(to.clone()),
        Inst::FieldPtr { .. } | Inst::IndexPtr { .. } => Some(Ty::Ptr),
        Inst::ICall { ret, .. } | Inst::Call { ret, .. } => Some(ret.clone()),

        Inst::Store { .. } | Inst::AtomicStore { .. } => None,
    }
}

/// `void` xuất hiện ở đâu đó trong `t` (kể cả trường struct/phần tử mảng).
fn has_void(t: &Ty) -> bool {
    match t {
        Ty::Void => true,
        Ty::Struct(fs) => fs.iter().any(has_void),
        Ty::Array(e, _) => has_void(e),
        _ => false,
    }
}

/// Cỡ của `t` biểu diễn được (không tràn `u64`) và ≤ `isize::MAX`.
fn size_ok(t: &Ty) -> bool {
    crate::layout::checked_layout(t).is_some_and(|l| l.size <= isize::MAX as u64)
}

/// Các kiểu GIÁ TRỊ một lệnh nhắc tới (phải không chứa `void`, cỡ hợp lệ). `Call.ret` riêng: `void` được khi không gán.
fn inst_value_tys(i: &Inst) -> Vec<&Ty> {
    match i {
        Inst::Bin { ty, .. }
        | Inst::ICmp { ty, .. }
        | Inst::FBin { ty, .. }
        | Inst::FUn { ty, .. }
        | Inst::FCmp { ty, .. }
        | Inst::AtomicLoad { ty, .. }
        | Inst::AtomicStore { ty, .. }
        | Inst::AtomicRmw { ty, .. }
        | Inst::CmpXchg { ty, .. }
        | Inst::Select { ty, .. }
        | Inst::Load { ty, .. }
        | Inst::Store { ty, .. }
        | Inst::FieldPtr { ty, .. }
        | Inst::Phi { ty, .. } => vec![ty],
        Inst::Cast { from, to, .. } => vec![from, to],
        Inst::IndexPtr { elem, .. } => vec![elem],
        Inst::ICall {
            d: Some(_), ret, ..
        }
        | Inst::Call {
            d: Some(_), ret, ..
        } => vec![ret],
        Inst::ICall { d: None, ret, .. } if *ret != Ty::Void => vec![ret],
        Inst::ICall { d: None, .. } | Inst::Call { d: None, .. } => vec![],
    }
}

fn inst_opds(i: &Inst) -> Vec<&Opd> {
    match i {
        Inst::Bin { a, b, .. }
        | Inst::ICmp { a, b, .. }
        | Inst::FBin { a, b, .. }
        | Inst::FCmp { a, b, .. } => vec![a, b],
        Inst::FUn { v, .. } => vec![v],
        Inst::AtomicLoad { ptr, .. } => vec![ptr],
        Inst::AtomicStore { val, ptr, .. } => vec![val, ptr],
        Inst::AtomicRmw { ptr, val, .. } => vec![ptr, val],
        Inst::CmpXchg { ptr, cmp, new, .. } => vec![ptr, cmp, new],
        Inst::Select { c, a, b, .. } => vec![c, a, b],
        Inst::Cast { v, .. } => vec![v],
        Inst::Load { ptr, .. } => vec![ptr],
        Inst::Store { val, ptr, .. } => vec![val, ptr],
        Inst::FieldPtr { ptr, .. } => vec![ptr],
        Inst::IndexPtr { ptr, idx, .. } => vec![ptr, idx],
        Inst::ICall { target, args, .. } => target.iter().chain(args).collect(),
        Inst::Call { args, .. } => args.iter().collect(),
        Inst::Phi { ins, .. } => ins.iter().map(|(v, _)| v).collect(),
    }
}

fn check_value_ty(cx: &mut Cx, what: &str, t: &Ty) {
    if has_void(t) {
        cx.err("G0308", format!("{what}: kiểu {t:?} chứa `void`"));
    } else if !size_ok(t) {
        cx.err("G0309", format!("{what}: kiểu {t:?} quá lớn"));
    }
}

/// GL8 (V4-43(2), ADR §28.3): trần độ sâu lồng của kiểu — CHÍNH hằng mà `parse.rs` dùng (kiểu ở độ sâu `d` hợp lệ iff `d ≤ MAX_TY_DEPTH`;
/// gốc ở độ sâu 0). `Module` dựng bằng mã (glirgen) không qua parser, nên verifier tự giữ trần: `has_void`/`size_ok`/`checked_layout`/`layout`
/// đệ quy không trần ⇒ sập stack với kiểu lồng hàng nghìn tầng.
pub const MAX_TY_DEPTH: u32 = 64;

enum TyBad {
    /// GL8: lồng quá `MAX_TY_DEPTH`
    Deep,
    /// GL5: chỉ số mảng / số trường vượt `u32::MAX` (bộ hạ LLVM đòi `u32`; `size_ok` bỏ sót mảng phần tử cỡ 0 hoặc < `isize::MAX` byte)
    Index,
}

/// Duyệt kiểu CÓ TRẦN (dừng ngay khi vượt `MAX_TY_DEPTH` ⇒ độ sâu đệ quy ≤ 65 bất kể kiểu sâu cỡ nào).
fn ty_check(t: &Ty, depth: u32) -> Result<(), TyBad> {
    if depth > MAX_TY_DEPTH {
        return Err(TyBad::Deep);
    }
    // GL5 không được che GL8 ở phần tử hoặc trường tiếp theo.
    match t {
        Ty::Struct(fs) => {
            let mut result = Ok(());
            for f in fs {
                match ty_check(f, depth + 1) {
                    Err(TyBad::Deep) => return Err(TyBad::Deep),
                    Err(TyBad::Index) => result = Err(TyBad::Index),
                    Ok(()) => {}
                }
            }
            u32::try_from(fs.len()).map_err(|_| TyBad::Index)?;
            result
        }
        Ty::Array(e, n) => {
            ty_check(e, depth + 1)?;
            u32::try_from(*n).map_err(|_| TyBad::Index)?;
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Gọi `f(tên hàm/mục, kiểu)` cho MỌI `Ty` của module: tham số/trả về của `declare`/`fn`, slot, static, mọi kiểu trong lệnh (kể cả `ret` của
/// `call` không gán, kiểu của hằng nguyên) và terminator.
fn for_each_ty<'a>(m: &'a Module, mut f: impl FnMut(&'a str, &'a Ty)) {
    for d in &m.decls {
        d.params.iter().chain([&d.ret]).for_each(|t| f(&d.name, t));
    }
    for s in &m.statics {
        f(&s.name, &s.ty);
    }
    for g in &m.funcs {
        g.params
            .iter()
            .map(|p| &p.1)
            .chain([&g.ret])
            .for_each(|t| f(&g.name, t));
        g.slots.iter().for_each(|s| f(&g.name, &s.1));
        for b in &g.blocks {
            for i in &b.insts {
                inst_value_tys(i).into_iter().for_each(|t| f(&g.name, t));
                if let Inst::ICall { params, .. } = i {
                    params.iter().for_each(|t| f(&g.name, t));
                }
                if let Inst::Call { ret, .. } | Inst::ICall { ret, .. } = i {
                    f(&g.name, ret);
                }
                for o in inst_opds(i) {
                    if let Opd::Int(t, _) = o {
                        f(&g.name, t);
                    }
                }
            }
            match &b.term {
                Term::CondBr(Opd::Int(t, _), ..) | Term::Ret(Some((_, Opd::Int(t, _)))) => {
                    f(&g.name, t);
                }
                _ => {}
            }
            if let Term::Ret(Some((t, _))) = &b.term {
                f(&g.name, t);
            }
        }
    }
}

pub fn verify(m: &Module) -> Vec<String> {
    let mut out = Vec::new();
    // GL5/GL8: duyệt MỌI kiểu của module có trần độ sâu TRƯỚC mọi kiểm tra đệ quy không trần. GL5 (chỉ số > `u32::MAX`) báo thêm vào các
    // G0308/G0309 cũ; GL8 (lồng quá `MAX_TY_DEPTH`) ⇒ TRẢ NGAY chỉ với các lỗi này (không gọi `has_void`/`size_ok`/`checked_layout`).
    let mut too_deep = false;
    for_each_ty(m, |n, t| match ty_check(t, 0) {
        Ok(()) => {}
        Err(TyBad::Index) => out.push(format!(
            "G0309: @{n}: GL5: kiểu có chỉ số mảng/số trường vượt u32::MAX"
        )),
        Err(TyBad::Deep) => {
            too_deep = true;
            out.push(format!(
                "G0309: @{n}: GL8: kiểu lồng quá {MAX_TY_DEPTH} tầng"
            ));
        }
    });
    if too_deep {
        return out;
    }

    // Tên bắt đầu bằng dấu mở ngoặc không thể in rồi đọc lại.
    for n in m
        .funcs
        .iter()
        .map(|f| &f.name)
        .chain(m.decls.iter().map(|d| &d.name))
    {
        if n.starts_with('(') {
            out.push(format!("G0116: tên hàm không hợp lệ {n}"));
        }
    }
    let mut dseen = BTreeSet::new();
    for d in &m.decls {
        if !dseen.insert(&d.name) {
            out.push(format!("G0107: `declare @{}` hai lần", d.name));
        }
        if m.funcs.iter().any(|f| f.name == d.name) {
            out.push(format!("G0107: `@{}` vừa `declare` vừa `fn`", d.name));
        }
        for t in d.params.iter().chain(std::iter::once(&d.ret)) {
            let void_ok = std::ptr::eq(t, &d.ret) && *t == Ty::Void;
            if !void_ok && has_void(t) {
                out.push(format!(
                    "G0308: `declare @{}`: kiểu {t:?} chứa `void`",
                    d.name
                ));
            } else if !size_ok(t) {
                out.push(format!("G0309: `declare @{}`: kiểu {t:?} quá lớn", d.name));
            }
        }
    }
    let mut gseen = BTreeSet::new();
    for g in &m.globals {
        if !gseen.insert(&g.name) {
            out.push(format!("G0105: global `@{}` định nghĩa hai lần", g.name));
        }
    }
    for s in &m.statics {
        if !gseen.insert(&s.name) {
            out.push(format!(
                "G0105: static `@{}` định nghĩa hai lần (hoặc trùng tên global)",
                s.name
            ));
        }
    }
    for name in m.funcs.iter().map(|f| &f.name).chain(dseen) {
        if gseen.contains(name) {
            out.push(format!("G0107: hàm `@{name}` trùng tên global hoặc static"));
        }
    }
    verify_statics(m, &mut out);
    let mut seen = BTreeSet::new();
    for f in &m.funcs {
        if !seen.insert(&f.name) {
            out.push(format!("G0104: hàm `@{}` định nghĩa hai lần", f.name));
        }
        // FB-S11a (duyệt diff S10/S11): MỌI hàm mang tên bước đệm là `(ptr) -> void` — tên này được Guard coi là hàm HỖ TRỢ (bỏ khỏi bảng
        // instance), nên không được dùng cho hàm thường (khởi tạo static, hàm gọi trực tiếp — xem `verify_fn`)
        if is_tramp_name(&f.name)
            && (f.params.len() != 1 || f.params[0].1 != Ty::Ptr || f.ret != Ty::Void)
        {
            out.push(format!(
                "G0114: @{}: hàm tên bước đệm phải có chữ ký `(ptr) -> void`",
                f.name
            ));
        }
        out.extend(verify_fn(m, f));
    }
    out
}

/// Static ghi được (ADR-P2-02 Q8). G0308/G0309: kiểu là kiểu giá trị có cỡ hợp lệ. G0111: `init` là `fn` CÓ THÂN của module (không phải
/// `declare`), không tham số, trả đúng kiểu static, và không dùng chung cho hai static. G0112: mọi hàm TỚI ĐƯỢC từ `init` của static thứ k
/// (bắc cầu qua `call` tới `fn` của module) chỉ nhắc (`@tên`, bất kỳ chỗ nào: đọc, ghi, lấy địa chỉ) static có chỉ số < k ⇒ thứ tự trong
/// `Module::statics` là một thứ tự khởi tạo hợp lệ và không có vòng; không đọc được static chưa khởi tạo (DO CẤU TẠO, không nhờ giá trị 0).
fn verify_statics(m: &Module, out: &mut Vec<String>) {
    let funcs: BTreeMap<&str, &Func> = m.funcs.iter().map(|f| (f.name.as_str(), f)).collect();
    let pos: BTreeMap<&str, usize> = m
        .statics
        .iter()
        .enumerate()
        .map(|(i, s)| (s.name.as_str(), i))
        .collect();
    let mut inits = BTreeSet::new();
    for (k, s) in m.statics.iter().enumerate() {
        if has_void(&s.ty) {
            out.push(format!(
                "G0308: static `@{}`: kiểu {:?} chứa `void`",
                s.name, s.ty
            ));
        } else if !size_ok(&s.ty) {
            out.push(format!(
                "G0309: static `@{}`: kiểu {:?} quá lớn",
                s.name, s.ty
            ));
        }
        if !inits.insert(s.init.as_str()) {
            out.push(format!(
                "G0111: static `@{}`: hàm khởi tạo `@{}` đã là hàm khởi tạo của static khác",
                s.name, s.init
            ));
        }
        let Some(f) = funcs.get(s.init.as_str()) else {
            out.push(format!(
                "G0111: static `@{}`: hàm khởi tạo `@{}` không phải `fn` có thân trong module",
                s.name, s.init
            ));
            continue;
        };
        if !f.params.is_empty() || f.ret != s.ty {
            out.push(format!(
                "G0111: static `@{}`: hàm khởi tạo `@{}` phải không tham số và trả {:?} (có {} tham số, trả {:?})",
                s.name,
                s.init,
                s.ty,
                f.params.len(),
                f.ret
            ));
        }
        // các hàm tới được từ init (bắc cầu); nhắc static có chỉ số ≥ k ⇒ G0112
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut stack = vec![s.init.as_str()];
        let mut bad: BTreeSet<&str> = BTreeSet::new();
        while let Some(n) = stack.pop() {
            if !seen.insert(n) {
                continue;
            }
            let Some(g) = funcs.get(n) else {
                continue;
            };
            for b in &g.blocks {
                let mut opds: Vec<&Opd> = b.insts.iter().flat_map(inst_opds).collect();
                match &b.term {
                    Term::CondBr(c, _, _) => opds.push(c),
                    Term::Ret(Some((_, v))) => opds.push(v),
                    Term::Br(_) | Term::Ret(None) | Term::Abort(_) => {}
                }
                for o in opds {
                    if let Opd::Global(gname) = o
                        && pos.get(gname.as_str()).is_some_and(|j| *j >= k)
                    {
                        bad.insert(gname.as_str());
                    }
                }
                for i in &b.insts {
                    if let Inst::ICall { target, .. } = i {
                        if let Some(Opd::Func(t)) = target {
                            stack.push(t);
                        } else {
                            stack.extend(funcs.keys().copied());
                        }
                    } else if let Inst::Call { callee, args, .. } = i {
                        stack.push(callee.as_str());
                        // `gritrt_spawn(fn @t, …)` chạy `@t`: cạnh gọi ẩn (ngoài ADR §4.1 — bảo thủ, xem báo cáo S9)
                        if callee == SPAWN
                            && let Some(Opd::Func(t)) = args.first()
                        {
                            stack.push(t.as_str());
                        }
                    }
                }
            }
        }
        for g in bad {
            out.push(format!(
                "G0112: static `@{}`: khởi tạo (bắc cầu qua lời gọi) nhắc static `@{g}` chưa được khởi tạo trước nó",
                s.name
            ));
        }
    }
}

fn check_function_value(cx: &mut Cx, t: &str) {
    if t.starts_with("gt.tramp.") {
        cx.err(
            "G0113",
            format!("bước đệm fn @{t} chỉ dùng ở đối số 0 của spawn"),
        );
    } else if !cx
        .m
        .funcs
        .iter()
        .any(|f| f.name == t && crate::user_function(f))
    {
        cx.err(
            "G0116",
            format!("fn @{t} không phải hàm người dùng có thân"),
        );
    }
}

fn verify_fn(m: &Module, f: &Func) -> Vec<String> {
    let mut cx = Cx {
        m,
        f,
        errs: Vec::new(),
    };
    if f.blocks.is_empty() {
        cx.err("G0101", "hàm không có khối nào".into());
        return cx.errs;
    }
    let names: Vec<&str> = f.blocks.iter().map(|b| b.name.as_str()).collect();
    let idx: BTreeMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (*n, i)).collect();
    if idx.len() != names.len() {
        cx.err("G0102", "tên khối trùng".into());
        return cx.errs;
    }
    let mut slots: BTreeMap<&str, &Ty> = BTreeMap::new();
    for (n, t) in &f.slots {
        if slots.insert(n, t).is_some() {
            cx.err("G0203", format!("slot `${n}` khai báo hai lần"));
        }
        check_value_ty(&mut cx, &format!("slot `${n}`"), t);
    }
    for (p, t) in &f.params {
        check_value_ty(&mut cx, &format!("tham số `%{p}`"), t);
    }
    if f.ret != Ty::Void {
        check_value_ty(&mut cx, "kiểu trả về", &f.ret);
    }
    // cạnh
    let n = f.blocks.len();
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut pred: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, b) in f.blocks.iter().enumerate() {
        // GL2 (V4-40, ADR §28.3): `condbr %c, X, X` bị CẤM (dùng `br`): danh sách tiền nhiệm không bao giờ có cặp trùng nên so TẬP của
        // G0401 đúng nghĩa đa tập (LLVM bác phi 1 mục, nhận phi 2 mục — verifier cũ làm ngược lại).
        if let Term::CondBr(_, a, b2) = &b.term
            && a == b2
        {
            cx.err(
                "G0108",
                format!("GL2: condbr hai đích trùng `{a}` (dùng `br`)"),
            );
        }
        for t in term_targets(&b.term) {
            match idx.get(t) {
                Some(&j) => {
                    succ[i].push(j);
                    pred[j].push(i);
                }
                None => cx.err(
                    "G0103",
                    format!("khối `{}` nhảy tới `{t}` không tồn tại", b.name),
                ),
            }
        }
    }
    // FB-G2-04: khối vào không có tiền nhiệm (như LLVM: "Entry block to function must not have predecessors") — nếu không, phi ở khối vào
    // qua verifier nhưng không có nghĩa khi vào hàm
    if !pred[0].is_empty() {
        cx.err(
            "G0106",
            format!("khối vào `{}` là đích của một cạnh", f.blocks[0].name),
        );
    }
    // tới được + dominator (tập, lặp tới điểm cố định; hàm nhỏ)
    let mut reach = vec![false; n];
    let mut stack = vec![0usize];
    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut reach[i], true) {
            stack.extend(succ[i].iter().copied());
        }
    }
    let all: BTreeSet<usize> = (0..n).filter(|i| reach[*i]).collect();
    let mut dom: Vec<BTreeSet<usize>> = (0..n)
        .map(|i| {
            if i == 0 {
                BTreeSet::from([0])
            } else {
                all.clone()
            }
        })
        .collect();
    loop {
        let mut changed = false;
        for i in 1..n {
            if !reach[i] {
                continue;
            }
            let mut d: Option<BTreeSet<usize>> = None;
            for &p in pred[i].iter().filter(|p| reach[**p]) {
                d = Some(match d {
                    None => dom[p].clone(),
                    Some(x) => x.intersection(&dom[p]).copied().collect(),
                });
            }
            let mut d = d.unwrap_or_default();
            d.insert(i);
            if d != dom[i] {
                dom[i] = d;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // định nghĩa: tên → (khối, chỉ số lệnh; param = (0, -1)), kiểu
    let mut def: BTreeMap<String, (usize, isize, Ty)> = BTreeMap::new();
    for (p, t) in &f.params {
        if def.insert(p.clone(), (0, -1, t.clone())).is_some() {
            cx.err("G0201", format!("`%{p}` định nghĩa hai lần"));
        }
    }
    for (bi, b) in f.blocks.iter().enumerate() {
        for (ii, i) in b.insts.iter().enumerate() {
            if let (Some(d), Some(t)) = (inst_def(i), ret_ty(i))
                && def.insert(d.to_string(), (bi, ii as isize, t)).is_some()
            {
                cx.err("G0201", format!("`%{d}` định nghĩa hai lần"));
            }
        }
    }
    let opd_ty =
        |cx: &mut Cx, o: &Opd, bi: usize, ii: isize, phi_pred: Option<usize>| -> Option<Ty> {
            match o {
                Opd::Int(t, _) => Some(t.clone()),
                Opd::F64(_) => Some(Ty::F64),
                Opd::Null | Opd::Func(_) => Some(Ty::Ptr),
                Opd::Global(g) => {
                    if cx.m.globals.iter().any(|x| x.name == *g)
                        || cx.m.statics.iter().any(|x| x.name == *g)
                    {
                        Some(Ty::Ptr)
                    } else {
                        cx.err("G0206", format!("global `@{g}` chưa khai báo"));
                        None
                    }
                }
                Opd::Slot(s) => {
                    if slots.contains_key(s.as_str()) {
                        Some(Ty::Ptr)
                    } else {
                        cx.err("G0204", format!("slot `${s}` chưa khai báo"));
                        None
                    }
                }
                Opd::Val(v) => match def.get(v) {
                    None => {
                        cx.err("G0202", format!("`%{v}` chưa định nghĩa"));
                        None
                    }
                    Some((db, di, t)) => {
                        // GL7(a) (V4-43, ADR §28.3): dùng giá trị định nghĩa CÙNG khối phải đứng sau định nghĩa, BẤT KỂ khối có tới được hay
                        // không (tự tham chiếu `%x = add %x, 1` ở khối chết bị bác như LLVM). Dùng CHÉO khối từ khối không tới được vẫn được
                        // nhận (GL7(c), như LLVM: mã chết được coi là bị mọi khối trội).
                        let ok = match phi_pred {
                            Some(p) => !reach[p] || dom[p].contains(db),
                            None if *db == bi => *di < ii,
                            None => !reach[bi] || dom[bi].contains(db),
                        };
                        if !ok {
                            cx.err("G0205", format!("`%{v}` không trội (dominate) chỗ dùng"));
                        }
                        Some(t.clone())
                    }
                },
            }
        };
    for (bi, b) in f.blocks.iter().enumerate() {
        let mut past_phi = false;
        for (ii, i) in b.insts.iter().enumerate() {
            let ii = ii as isize;
            if matches!(i, Inst::Phi { .. }) {
                if bi == 0 {
                    cx.err("G0401", "phi ở khối vào (không có tiền nhiệm)".into());
                }
                if past_phi {
                    cx.err("G0402", format!("phi không ở đầu khối `{}`", b.name));
                }
            } else {
                past_phi = true;
            }
            for t in inst_value_tys(i) {
                check_value_ty(&mut cx, "lệnh", t);
            }
            if let Inst::ICall {
                d: Some(d),
                ret: Ty::Void,
                ..
            }
            | Inst::Call {
                d: Some(d),
                ret: Ty::Void,
                ..
            } = i
            {
                cx.err("G0302", format!("`%{d}` gán kết quả của lời gọi `void`"));
            }
            // FB-S11a: bước đệm chỉ chạy làm worker qua `gritrt_spawn` (đối số `fn @…`), không bao giờ gọi trực tiếp
            if let Inst::Call { callee, .. } = i
                && is_tramp_name(callee)
            {
                cx.err(
                    "G0114",
                    format!(
                        "bước đệm `@{callee}` bị gọi trực tiếp (chỉ được làm đích `gritrt_spawn`)"
                    ),
                );
            }
            // GL1 (V4-07, ADR §28.3), chiều NGƯỢC: lời gọi `gritrt_spawn` (bất kể `@gritrt_spawn` là `declare` runtime hay không) phải có
            // đối số 0 là `fn @…`; con trỏ khác (`null`, `%p`, `@g`, `$s`) làm luồng mới nhảy vào địa chỉ tuỳ ý. Chiều thuận (G0113/G0114) ở dưới.
            if let Inst::Call { callee, args, .. } = i
                && callee == SPAWN
                && !matches!(args.first(), Some(Opd::Func(_)))
            {
                cx.err(
                    "G0113",
                    format!("GL1: đối số 0 của `call @{SPAWN}` phải là `fn @bước_đệm`"),
                );
            }
            for (k, o) in inst_opds(i).into_iter().enumerate() {
                if let Opd::Int(t, _) = o
                    && !t.is_int()
                {
                    cx.err("G0308", format!("hằng kiểu không nguyên {t:?}"));
                }
                if let Opd::Func(t) = o {
                    let at_spawn_arg0 =
                        matches!(i, Inst::Call { callee, .. } if callee == SPAWN) && k == 0;
                    if at_spawn_arg0 && spawn_is_runtime_decl(m) {
                        check_spawn_target(&mut cx, t);
                    } else if at_spawn_arg0 {
                        cx.err(
                            "G0113",
                            format!(
                                "`fn @{t}`: `@{SPAWN}` phải là `declare @{SPAWN}(ptr, ptr) -> void` (không thân, đúng bảng)"
                            ),
                        );
                    } else if matches!(i,Inst::Call{callee,..} if callee==SPAWN) {
                        cx.err("G0113", "spawn chỉ nhận hằng hàm ở đối số 0".into());
                    } else {
                        check_function_value(&mut cx, t);
                    }
                }
            }
            check_inst(&mut cx, i, bi, ii, &opd_ty, f, &pred);
        }
        match &b.term {
            Term::CondBr(Opd::Int(t, _), ..) | Term::Ret(Some((_, Opd::Int(t, _))))
                if !t.is_int() =>
            {
                cx.err("G0308", format!("hằng kiểu không nguyên {t:?}"));
            }
            Term::Ret(Some((Ty::Void, _))) => cx.err("G0308", "`ret void <giá trị>`".into()),
            _ => {}
        }
        let term_opd = match &b.term {
            Term::CondBr(c, ..) => Some(c),
            Term::Ret(Some((_, v))) => Some(v),
            _ => None,
        };
        if let Some(Opd::Func(t)) = term_opd {
            check_function_value(&mut cx, t);
        }
        match &b.term {
            Term::CondBr(c, ..) => {
                if let Some(t) = opd_ty(&mut cx, c, bi, b.insts.len() as isize, None)
                    && t != Ty::I1
                {
                    cx.err("G0306", format!("condbr cần i1, có {t:?}"));
                }
            }
            Term::Ret(r) => match (r, &f.ret) {
                (None, Ty::Void) => {}
                (Some((t, v)), rt) if t == rt => {
                    if let Some(vt) = opd_ty(&mut cx, v, bi, b.insts.len() as isize, None)
                        && vt != *t
                    {
                        cx.err("G0303", format!("ret: toán hạng {vt:?} ≠ {t:?}"));
                    }
                }
                _ => cx.err("G0303", format!("ret không khớp kiểu trả về {:?}", f.ret)),
            },
            Term::Br(_) => {}
            // GL4 (V4-42a, ADR §28.3): loại abort PHẢI thuộc bảng đóng `ABORT_KINDS` (bộ hạ vốn đã bác; thông dịch nhận mọi chuỗi)
            Term::Abort(k) => {
                if !crate::ABORT_KINDS.contains(&k.as_str()) {
                    cx.err(
                        "G0115",
                        format!("GL4: loại abort `{k}` ngoài bảng ABORT_KINDS"),
                    );
                }
            }
        }
    }
    cx.errs
}

/// kiểu của lệnh nguyên tử: số nguyên 8..64 bit
fn atomic_ty(cx: &mut Cx, t: &Ty) {
    if !matches!(t, Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64) {
        cx.err("G0304", format!("lệnh nguyên tử trên kiểu {t:?}"));
    }
}

fn check_inst(
    cx: &mut Cx,
    i: &Inst,
    bi: usize,
    ii: isize,
    opd_ty: &OpdTy,
    f: &Func,
    pred: &[Vec<usize>],
) {
    let expect = |cx: &mut Cx, o: &Opd, want: &Ty| {
        if let Some(t) = opd_ty(cx, o, bi, ii, None)
            && t != *want
        {
            cx.err("G0301", format!("toán hạng kiểu {t:?}, cần {want:?}"));
        }
    };
    match i {
        Inst::Bin { ty, a, b, .. } => {
            if !ty.is_int() {
                cx.err("G0304", format!("bin trên kiểu không nguyên {ty:?}"));
            }
            expect(cx, a, ty);
            expect(cx, b, ty);
        }
        Inst::ICmp { pred, ty, a, b, .. } => {
            if !ty.is_int() && *ty != Ty::Ptr {
                cx.err("G0304", format!("icmp trên kiểu {ty:?}"));
            }
            // GL3 (V4-41, ADR §28.3): trên `ptr` chỉ `eq`/`ne` (khớp thông dịch: vị từ thứ tự là `Ub`); so địa chỉ khác vùng vô nghĩa
            if *ty == Ty::Ptr && !matches!(pred, CmpPred::Eq | CmpPred::Ne) {
                cx.err(
                    "G0304",
                    format!("GL3: icmp thứ tự {pred:?} trên `ptr` (chỉ eq/ne)"),
                );
            }
            expect(cx, a, ty);
            expect(cx, b, ty);
        }
        Inst::FBin { ty, a, b, .. } | Inst::FCmp { ty, a, b, .. } => {
            if *ty != Ty::F64 {
                cx.err("G0304", format!("phép số thực trên kiểu {ty:?}"));
            }
            expect(cx, a, ty);
            expect(cx, b, ty);
        }
        Inst::FUn { ty, v, .. } => {
            if *ty != Ty::F64 {
                cx.err("G0304", format!("phép số thực trên kiểu {ty:?}"));
            }
            expect(cx, v, ty);
        }
        // nguyên tử (ADR-P2-02 quyết định 2026-11-26): chỉ số nguyên ≥ 8 bit (như `atomic_slot` của codegen); thứ tự hợp lệ như LLVM
        Inst::AtomicLoad { ord, ty, ptr, .. } => {
            atomic_ty(cx, ty);
            if matches!(ord, AtomicOrd::Release | AtomicOrd::AcqRel) {
                cx.err("G0310", format!("atomicload với thứ tự {ord:?}"));
            }
            expect(cx, ptr, &Ty::Ptr);
        }
        Inst::AtomicStore { ord, ty, val, ptr } => {
            atomic_ty(cx, ty);
            if matches!(ord, AtomicOrd::Acquire | AtomicOrd::AcqRel) {
                cx.err("G0310", format!("atomicstore với thứ tự {ord:?}"));
            }
            expect(cx, val, ty);
            expect(cx, ptr, &Ty::Ptr);
        }
        Inst::AtomicRmw { ty, ptr, val, .. } => {
            atomic_ty(cx, ty);
            expect(cx, ptr, &Ty::Ptr);
            expect(cx, val, ty);
        }
        Inst::CmpXchg {
            fail,
            ty,
            ptr,
            cmp,
            new,
            ..
        } => {
            atomic_ty(cx, ty);
            if matches!(fail, AtomicOrd::Release | AtomicOrd::AcqRel) {
                cx.err("G0310", format!("cmpxchg: thứ tự thất bại {fail:?}"));
            }
            expect(cx, ptr, &Ty::Ptr);
            expect(cx, cmp, ty);
            expect(cx, new, ty);
        }
        Inst::Select { ty, c, a, b, .. } => {
            expect(cx, c, &Ty::I1);
            expect(cx, a, ty);
            expect(cx, b, ty);
        }
        Inst::Cast {
            op, from, v, to, ..
        } => {
            expect(cx, v, from);
            use crate::CastOp as C;
            let (fi, ti) = (from.bits(), to.bits());
            let ok = match op {
                C::Trunc => matches!((fi, ti), (Some(x), Some(y)) if y < x),
                C::ZExt | C::SExt => matches!((fi, ti), (Some(x), Some(y)) if y > x),
                // số nguyên (không phải `i1`: bool → f64 không có trong Grit) ↔ f64
                C::SIToFP | C::UIToFP => fi.is_some_and(|x| x > 1) && *to == Ty::F64,
                C::FPToSI => *from == Ty::F64 && ti.is_some_and(|y| y > 1),
                C::BitCast => matches!((from, to), (Ty::I64, Ty::F64) | (Ty::F64, Ty::I64)),
            };
            if !ok {
                cx.err("G0305", format!("cast {op:?} {from:?}→{to:?} không hợp lệ"));
            }
        }
        Inst::Load { ptr, .. } => expect(cx, ptr, &Ty::Ptr),
        Inst::Store { ty, val, ptr } => {
            expect(cx, val, ty);
            expect(cx, ptr, &Ty::Ptr);
        }
        Inst::IndexPtr { ptr, idx, .. } => {
            expect(cx, ptr, &Ty::Ptr);
            expect(cx, idx, &Ty::I64);
        }
        Inst::FieldPtr { ty, ptr, idx, .. } => {
            expect(cx, ptr, &Ty::Ptr);
            match ty {
                Ty::Struct(fs) if (*idx as usize) < fs.len() => {}
                _ => cx.err("G0307", format!("fieldptr {idx} ngoài struct {ty:?}")),
            }
        }
        Inst::ICall {
            params: ps,
            target,
            args: av,
            ret,
            ..
        } => {
            let Some(target) = target else {
                cx.err("G0117", "icall thiếu chữ ký hoặc đích".into());
                return;
            };
            if opd_ty(cx, target, bi, ii, None) != Some(Ty::Ptr)
                || !matches!(target, Opd::Val(_) | Opd::Func(_))
            {
                cx.err("G0117", "icall cần giá trị ptr hoặc địa chỉ hàm".into());
            }
            if let Opd::Func(t) = target
                && !cx
                    .m
                    .funcs
                    .iter()
                    .any(|g| g.name == *t && crate::signature_matches(g, ps, ret))
            {
                cx.err("G0117", format!("icall sai chữ ký @{t}"));
            }
            if ps.len() != av.len() {
                cx.err("G0117", "icall sai số đối số".into());
            }
            for p in ps {
                if ty_check(p, 0).is_err() {
                    cx.err("G0309", "icall vượt giới hạn kiểu".into());
                }
                check_value_ty(cx, "icall", p);
            }
            for (a, p) in av.iter().zip(ps) {
                if opd_ty(cx, a, bi, ii, None).as_ref() != Some(p) {
                    cx.err("G0117", "icall sai kiểu đối số".into());
                }
            }
        }
        Inst::Call {
            ret, callee, args, ..
        } => {
            let sig =
                cx.m.decls
                    .iter()
                    .find(|d| d.name == *callee)
                    .map(|d| (d.params.clone(), d.ret.clone()))
                    .or_else(|| {
                        cx.m.funcs.iter().find(|g| g.name == *callee).map(|g| {
                            (
                                g.params.iter().map(|p| p.1.clone()).collect(),
                                g.ret.clone(),
                            )
                        })
                    });
            match sig {
                None => cx.err("G0302", format!("gọi `@{callee}` không khai báo")),
                Some((ps, r)) => {
                    if r != *ret {
                        cx.err(
                            "G0302",
                            format!("`@{callee}` trả {r:?}, lời gọi ghi {ret:?}"),
                        );
                    }
                    if ps.len() != args.len() {
                        cx.err(
                            "G0302",
                            format!("`@{callee}` nhận {} đối số, có {}", ps.len(), args.len()),
                        );
                    } else {
                        for (a, p) in args.iter().zip(&ps) {
                            expect(cx, a, p);
                        }
                    }
                }
            }
        }
        Inst::Phi { ty, ins, .. } => {
            // GL7(b): phi có ≥ 1 mục vào (phi 0 mục ở khối không tiền nhiệm trước đây qua do hai tập rỗng bằng nhau)
            if ins.is_empty() {
                cx.err("G0401", "GL7: phi không có mục vào nào".into());
            }
            let names: BTreeSet<&str> = ins.iter().map(|(_, b)| b.as_str()).collect();
            let want: BTreeSet<&str> = pred[bi]
                .iter()
                .map(|p| f.blocks[*p].name.as_str())
                .collect();
            if names != want || names.len() != ins.len() {
                cx.err(
                    "G0401",
                    format!("phi: khối vào {names:?} ≠ khối tiền nhiệm {want:?}"),
                );
            }
            for (v, b) in ins {
                if let Some(p) = f.blocks.iter().position(|x| x.name == *b)
                    && let Some(t) = opd_ty(cx, v, bi, ii, Some(p))
                    && t != *ty
                {
                    cx.err("G0301", format!("phi: toán hạng {t:?}, cần {ty:?}"));
                }
            }
        }
    }
}
