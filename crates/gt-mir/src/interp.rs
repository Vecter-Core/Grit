//! Thông dịch MIR cỡ nhỏ — BỘ CHẠY THAM CHIẾU, không thuộc TCB (ADR-020 §9a; ADR-028: backend `interpreter` của `gritc run` ở M9, M10 thay bằng binary LLVM). Phạm vi (§9c): số nguyên, bool, rẽ nhánh, vòng lặp,
//! gọi hàm, struct/tuple/enum, tham chiếu tới chỗ. `Assert` sai ⇒ abort với loại nghĩa vụ (§9d). Đọc chỗ đã `StorageDead`
//! hoặc chưa gán ⇒ lỗi của MIR (`Bug`), tới `Unreachable` ⇒ `Bug`.
mod statics;
use crate::*;
use gt_ast::NodeId;
use gt_types::{IntTy, ParamId, Ty, TypesOutput};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Int(i128, IntTy),
    Bool(bool),
    Char(u32),
    /// số thực f64 (IEEE-754)
    Float(f64),
    Str(String),
    Unit,
    Tuple(Vec<V>),
    Array(Vec<V>),
    Adt(u32, Vec<V>),
    /// Tham chiếu: (khung, local, đường đi trong giá trị).
    Ref(usize, usize, Vec<Step>),
    /// hàm làm giá trị: nút + đối số generics ĐÃ CỤ THỂ HOÁ theo khung tạo ra giá trị (V3-26: trước đây vứt generics ⇒ mất môi trường kiểu)
    Fn(NodeId, Vec<Ty>),
    Uninit,
}

/// Trần số nút `V` do MỘT `[v; n]` tạo ra trong thông dịch (V4-38): `n · nodes(v) ≤ 2^21`.
const MAX_REPEAT_NODES: u64 = 1 << 21;

/// Số nút của giá trị (mỗi `V` kể cả bản thân aggregate là một nút; tham chiếu/hàm/chuỗi tính 1).
pub(crate) fn nodes(v: &V) -> u64 {
    match v {
        V::Tuple(xs) | V::Array(xs) | V::Adt(_, xs) => {
            xs.iter().fold(1u64, |a, x| a.saturating_add(nodes(x)))
        }
        _ => 1,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Field(usize),
    Index(usize),
    Sub(usize, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Value(V),
    Abort(String),
    /// `core::exit(c)` (ADR-P2-13 D1): thoát có kiểm soát với mã `c` (CHƯA kẹp 255 — runner/oracle kẹp)
    Exit(u32),
    Bug(String),
    OutOfFuel,
}

fn wrap(v: i128, t: IntTy) -> i128 {
    let bits = t.bits();
    if bits == 128 {
        return v;
    }
    let m = (1i128 << bits) - 1;
    let u = v & m;
    if t.signed() && (u >> (bits - 1)) & 1 == 1 {
        u - (1i128 << bits)
    } else {
        u
    }
}

fn in_range(v: i128, t: IntTy) -> bool {
    if t.bits() == 128 {
        return true;
    }
    v >= t.min_val() && (v < 0 || (v as u128) <= t.max_val())
}

fn from_bits(bits: u128, t: IntTy) -> i128 {
    if t.signed() {
        let shift = 128 - t.bits();
        ((bits << shift) as i128) >> shift
    } else {
        bits as i128
    }
}

struct Frame {
    id: usize,
    // Local tạm mượn static trỏ vào ô sống suốt tiến trình ở khung 0.
    aliases: BTreeMap<usize, usize>,
    locals: Vec<V>,
    /// môi trường kiểu của instance đang chạy (tham số, đối số) — chỉ cần để phân giải gọi qua trait (ADR-032 §2)
    env: (Vec<ParamId>, Vec<Ty>),
}

pub struct Interp<'a> {
    pub mir: &'a MirOutput,
    frames: Vec<Frame>,
    next_id: usize,
    statics: BTreeMap<NodeId, usize>,
    /// giá trị các `□` đã tính: hằng là thuần, nên tính lại chỉ tốn nhiên liệu (chuỗi hằng dùng nhau hai lần thì 2^n — FB-CONSTFUEL-1)
    consts: BTreeMap<NodeId, V>,
    /// `□` đã tính mà không ra giá trị, chỉ dùng trong lúc tính trước (lúc chạy thì tính lại để báo đúng lỗi gốc).
    failed_consts: BTreeSet<NodeId>,
    fuel: u64,
    /// bảng kiểu (impl) — cần để chạy gọi qua trait; không có thì gọi qua trait là `Bug`
    types: Option<&'a TypesOutput>,
    trace_asserts: bool,
    /// vết các `Assert` đã chạy: (khoá thân, khối, đạt?) — để oracle M7 kiểm "tới được ⇒ sai"
    pub asserts: Vec<(String, u32, bool)>,
    /// các ô của kho khung 0 là khối heap của `Owned` (ADR-C18 bước 2)
    heap: Vec<usize>,
    /// khối đã trả. Không suy từ giá trị `Uninit`: `Secret` đã xoá trong khối còn sống cũng là `Uninit` (FB-INTERP-HEAP-1)
    freed: BTreeSet<usize>,
    /// số lần xoá Secret (ADR-P2-03)
    secret_wipes: u64,
    /// đối số kiểu (đã thế) của lời gọi intrinsic hiện tại — để biết `Owned<T>::into_inner`/`spawn<A>` có chứa Secret không (FB-C41)
    call_generics: Vec<Ty>,
    /// Oracle R9 ghi giá trị trả về nguyên cả ở lời gọi lồng nhau khi bật.
    pub int_returns: Option<Vec<(NodeId, i128)>>,
    /// NGHIÊN CỨU R7 (docs/research/R7_BOUNDS.md): đầu vòng cần ghi, theo khoá thân → đầu → nguồn các cạnh lùi vào đầu đó.
    /// Rỗng (mặc định) = không ghi gì, không tốn gì.
    pub loop_trace: BTreeMap<String, BTreeMap<u32, BTreeSet<u32>>>,
    /// NGHIÊN CỨU R7: mỗi lần VÀO một vòng được ghi (tới đầu không qua cạnh lùi): (khoá thân, đầu, giá trị các local lúc vào,
    /// số lần đi cạnh lùi về đầu đó cho tới lần vào kế tiếp hoặc khi thân trả về, số thứ tự lần gọi thân — R7 bước 3).
    pub loop_log: Vec<(String, u32, Vec<V>, u64, u64)>,
    /// NGHIÊN CỨU R7 bước 3: đếm lần gọi thân (chỉ tăng khi `loop_trace` khác rỗng).
    pub loop_calls: u64,
    /// Chỗ abort đầu tiên (`Assert` sai hoặc `core::abort`): nút và vị trí nguồn, để `gritc run` thông dịch báo tệp:dòng:cột.
    /// Chỉ để BÁO; không đổi kết quả chạy.
    pub abort_at: Option<SourceInfo>,
}

enum Flow {
    Ret,
    Abort(String),
    Exit(u32),
    Bug(String),
    Fuel,
}

impl<'a> Interp<'a> {
    #[must_use]
    pub fn new(mir: &'a MirOutput, fuel: u64) -> Self {
        Interp {
            mir,
            next_id: 1,
            statics: BTreeMap::new(),
            frames: vec![Frame {
                id: 0,
                aliases: BTreeMap::new(),
                locals: Vec::new(),
                env: (Vec::new(), Vec::new()),
            }],
            consts: BTreeMap::new(),
            failed_consts: BTreeSet::new(),
            fuel,
            types: None,
            trace_asserts: true,
            asserts: Vec::new(),
            heap: Vec::new(),
            freed: BTreeSet::new(),
            secret_wipes: 0,
            call_generics: Vec::new(),
            int_returns: None,
            loop_trace: BTreeMap::new(),
            loop_log: Vec::new(),
            loop_calls: 0,
            abort_at: None,
        }
    }

    /// Vẫn kiểm mọi `Assert` nhưng không ghi thêm vào vết dành cho oracle.
    #[must_use]
    pub fn without_assert_trace(mut self) -> Self {
        self.trace_asserts = false;
        self
    }

    /// Cho thông dịch dùng bảng impl của M4 (MỘT nguồn với codegen: `TypeDb::resolve_trait_method`).
    #[must_use]
    pub fn with_types(mut self, t: &'a TypesOutput) -> Self {
        self.types = Some(t);
        self
    }

    /// Tính một thân `□` với hạn mức nhiên liệu RIÊNG; kết quả vào bộ nhớ đệm để hằng sau nhắc tới không tính lại.
    pub(crate) fn eval_const(&mut self, b: &'a Body, fuel: u64) -> Outcome {
        self.fuel = fuel;
        let out = self.start(b, Vec::new(), (Vec::new(), Vec::new()));
        if let Outcome::Value(v) = &out {
            self.consts.insert(b.node, v.clone());
        }
        out
    }

    /// Trước khi chạy: tính sẵn các `□` thuần thuộc chuỗi quá sâu. Hằng tính không ra (abort, hết nhiên liệu) để nguyên, lúc dùng tính lại như
    /// thường; trong lúc tính sẵn nó mang dấu hỏng để mắt sau không chạy lại nó. Cả lượt tính sẵn dùng chung MỘT ngân sách bằng nhiên liệu
    /// của chương trình, vì `main` có thể không dùng hằng nào trong số đó. Nhiên liệu của chương trình không đổi.
    pub fn prime_deep_consts(&mut self) {
        let fuel = self.fuel;
        let mut left = fuel;
        for b in crate::const_values::deep_consts(self.mir) {
            if !matches!(self.eval_const(b, left), Outcome::Value(_)) {
                self.reset_frames();
                self.mark_failed_const(b.node);
            }
            left = self.fuel;
        }
        self.failed_consts.clear();
        self.fuel = fuel;
    }

    /// Hằng này không ra giá trị: hằng khác nhắc tới nó thì dừng ngay, không đệ quy tính lại cả chuỗi.
    pub(crate) fn mark_failed_const(&mut self, node: NodeId) {
        self.failed_consts.insert(node);
    }

    /// Bỏ một giá trị đã nhớ (quá lớn để giữ) và coi hằng đó như không tính được.
    pub(crate) fn forget_const(&mut self, node: NodeId) {
        self.consts.remove(&node);
        self.failed_consts.insert(node);
    }

    /// Bỏ khung dở dang sau một lần tính thất bại; bộ nhớ đệm `□` giữ nguyên.
    pub(crate) fn reset_frames(&mut self) {
        self.frames.truncate(1);
    }

    pub fn call_key(&mut self, key: &str, args: Vec<V>) -> Outcome {
        let Some(b) = self.mir.body(key) else {
            return Outcome::Bug(format!("không có thân {key}"));
        };
        self.start(b, args, (vec![], vec![]))
    }

    /// Công cụ ĐỐI CHIẾU (test, oracle GLIR theo instance): chạy instance `key<generics>` — môi trường kiểu của khung là tham số của thân
    /// (`fn_params(sig_node)`) ↦ `generics`. `generics` ≠ [] cần `with_types`.
    pub fn call_instance(&mut self, key: &str, generics: Vec<Ty>, args: Vec<V>) -> Outcome {
        let Some(b) = self.mir.body(key) else {
            return Outcome::Bug(format!("không có thân {key}"));
        };
        let env = match self.types {
            Some(t) => (t.db.fn_params(b.sig_node), generics),
            None if generics.is_empty() => (Vec::new(), Vec::new()),
            None => return Outcome::Bug("call_instance generic cần with_types".to_string()),
        };
        if env.0.len() != env.1.len() {
            return Outcome::Bug(format!("{key}: số đối số kiểu không khớp"));
        }
        self.start(b, args, env)
    }

    fn run(&mut self, b: &'a Body, args: Vec<V>) -> Outcome {
        self.run_env(b, args, (Vec::new(), Vec::new()))
    }

    fn run_env(&mut self, b: &'a Body, args: Vec<V>, env: (Vec<ParamId>, Vec<Ty>)) -> Outcome {
        // khung 0 là KHO tạm (xem `leak`): giới hạn đệ quy tính từ khung 1
        if self.frames.len() > 201 {
            return Outcome::Bug("đệ quy quá sâu".to_string());
        }
        let mut locals = vec![V::Uninit; b.locals.len()];
        for (i, a) in args.into_iter().enumerate() {
            locals[i + 1] = a;
        }
        let id = self.next_id;
        let Some(next) = id.checked_add(1) else {
            return Outcome::Bug("hết định danh khung".into());
        };
        self.next_id = next;
        self.frames.push(Frame {
            id,
            aliases: BTreeMap::new(),
            locals,
            env,
        });
        let r = self.exec(b);
        let fr = self.frames.pop();
        match r {
            Flow::Ret => match fr.map(|f| f.locals[0].clone()) {
                Some(V::Int(x, ty)) => {
                    if let Some(log) = &mut self.int_returns {
                        log.push((b.node, x));
                    }
                    Outcome::Value(V::Int(x, ty))
                }
                Some(V::Uninit) | None => Outcome::Bug("trả về `_0` chưa gán".to_string()),
                Some(v) => Outcome::Value(v),
            },
            Flow::Abort(k) => Outcome::Abort(k),
            Flow::Exit(c) => Outcome::Exit(c),
            Flow::Bug(m) => Outcome::Bug(m),
            Flow::Fuel => Outcome::OutOfFuel,
        }
    }

    /// thế tham số kiểu của khung hiện tại vào `ty`
    fn sub_env(&self, ty: &Ty) -> Ty {
        let Some(fr) = self.frames.last() else {
            return ty.clone();
        };
        let (ps, args) = &fr.env;
        ty.subst(&|p| {
            ps.iter()
                .position(|q| *q == p)
                .and_then(|i| args.get(i).cloned())
        })
    }

    /// môi trường kiểu của hàm làm giá trị: đối số đã cụ thể hoá lúc tạo giá trị (không thế lại theo khung hiện tại)
    fn fn_env(&self, node: NodeId, generics: Vec<Ty>) -> (Vec<ParamId>, Vec<Ty>) {
        match self.types {
            Some(t) => (t.db.fn_params(node), generics),
            None => (Vec::new(), Vec::new()),
        }
    }

    /// môi trường kiểu của callee: tham số của `node` ↦ đối số đã thế theo khung hiện tại
    fn callee_env(&self, node: NodeId, generics: &[Ty]) -> (Vec<ParamId>, Vec<Ty>) {
        match self.types {
            Some(t) => (
                t.db.fn_params(node),
                generics.iter().map(|g| self.sub_env(g)).collect(),
            ),
            None => (Vec::new(), Vec::new()),
        }
    }

    /// Đặt `v` vào KHO tạm (khung 0, sống suốt lần chạy) và trả tham chiếu tới nó: dùng cho giá trị do intrinsic tạo ra mà không thuộc khung nào
    /// (`str::as_bytes`). Rò rỉ có chủ đích — thông dịch chỉ để kiểm thử/đối chiếu.
    fn leak(&mut self, v: V) -> V {
        let l = self.frames[0].locals.len();
        self.frames[0].locals.push(v);
        V::Ref(0, l, Vec::new())
    }

    /// Công cụ ĐỐI CHIẾU (test): đặt `v` vào kho khung 0 và trả tham chiếu tới nó, để truyền `&T`/`&!T` cho `call_key`.
    pub fn alloc_ref(&mut self, v: V) -> V {
        self.leak(v)
    }

    /// Công cụ ĐỐI CHIẾU (test): giá trị hiện tại mà tham chiếu `V::Ref(0, ô, [])` do `alloc_ref` trả đang trỏ tới (sau lời gọi).
    #[must_use]
    pub fn read_ref(&self, r: &V) -> Option<V> {
        match r {
            V::Ref(0, l, path) if path.is_empty() => self.frames[0].locals.get(*l).cloned(),
            _ => None,
        }
    }

    fn top(&self) -> usize {
        self.frames.len() - 1
    }

    fn exec(&mut self, b: &'a Body) -> Flow {
        let mut cur = ENTRY;
        let mut prev: Option<u32> = None;
        let mut open: BTreeMap<u32, usize> = BTreeMap::new();
        let call = self.loop_calls;
        if !self.loop_trace.is_empty() {
            self.loop_calls += 1;
        }
        loop {
            if self.fuel == 0 {
                return Flow::Fuel;
            }
            self.fuel -= 1;
            if !self.loop_trace.is_empty()
                && let Some(srcs) = self.loop_trace.get(&b.key).and_then(|hs| hs.get(&cur.0))
            {
                if prev.is_some_and(|p| srcs.contains(&p)) {
                    if let Some(&i) = open.get(&cur.0) {
                        self.loop_log[i].3 += 1;
                    }
                } else {
                    open.insert(cur.0, self.loop_log.len());
                    let snap = self.frames[self.top()].locals.clone();
                    self.loop_log.push((b.key.clone(), cur.0, snap, 0, call));
                }
            }
            prev = Some(cur.0);
            let bd = &b.blocks[cur.index()];
            for s in &bd.statements {
                if let Err(e) = self.stmt(b, s) {
                    return e;
                }
            }
            let Some(t) = &bd.terminator else {
                return Flow::Bug("khối thiếu terminator".to_string());
            };
            match &t.kind {
                TerminatorKind::Goto(x) => cur = *x,
                TerminatorKind::Return => {
                    // ADR-P2-03: `_0` chứa Secret bị xoá sau khi nạp giá trị trả về (cùng quy tắc với codegen)
                    if self.is_secret_place(b, &Place::local(RETURN_PLACE)) {
                        self.secret_wipes += 1;
                    }
                    return Flow::Ret;
                }
                TerminatorKind::Unreachable => {
                    return Flow::Bug(format!("tới `unreachable` ở bb{}", cur.0));
                }
                TerminatorKind::Drop { place, target } => {
                    if let Err(e) = self.drop_place(b, place) {
                        return e;
                    }
                    cur = *target;
                }
                TerminatorKind::SwitchInt {
                    discr,
                    targets,
                    otherwise,
                } => {
                    let v = match self.operand(discr) {
                        Ok(v) => v,
                        Err(e) => return e,
                    };
                    let n: u128 = match v {
                        V::Bool(x) => u128::from(x),
                        V::Int(i, t) => {
                            (i as u128)
                                & if t.bits() == 128 {
                                    u128::MAX
                                } else {
                                    (1u128 << t.bits()) - 1
                                }
                        }
                        V::Char(c) => u128::from(c),
                        other => return Flow::Bug(format!("switchInt trên {other:?}")),
                    };
                    cur = targets
                        .iter()
                        .find(|(k, _)| *k == n)
                        .map_or(*otherwise, |(_, b)| *b);
                }
                TerminatorKind::Assert {
                    cond,
                    expected,
                    kind,
                    target,
                } => match self.operand(cond) {
                    Ok(V::Bool(x)) => {
                        let passed = x == *expected;
                        if self.trace_asserts {
                            self.asserts.push((b.key.clone(), cur.0, passed));
                        }
                        if !passed {
                            self.abort_at = self.abort_at.or(Some(t.source));
                            return Flow::Abort(kind.name().to_string());
                        }
                        cur = *target;
                    }
                    Ok(o) => return Flow::Bug(format!("assert trên {o:?}")),
                    Err(e) => return e,
                },
                TerminatorKind::Call {
                    callee,
                    args,
                    dest,
                    target,
                    ..
                } => {
                    // V4-04: callee là giá trị (`h.t.0(h)`) có thể nằm TRONG chỗ bị MOVE làm đối số hoặc bị xoá (V3-14c) ⇒ đọc TRƯỚC cả hai (callee rồi đối số, §3a)
                    let callee_val = match callee {
                        Callee::Value(o) => match self.operand(o) {
                            Ok(v) => Some(v),
                            Err(e) => return e,
                        },
                        _ => None,
                    };
                    let mut vals = Vec::new();
                    for a in args {
                        match self.operand(a) {
                            Ok(v) => vals.push(v),
                            Err(e) => return e,
                        }
                    }
                    // V3-14c (QĐ-1): lời gọi PHÂN KỲ không có cạnh trở về ⇒ xoá chỗ nguồn Secret sau khi đọc đối số, trước khi chuyển điều khiển
                    // (cùng luật `gt_mir::secret` với codegen LLVM ⇒ số lần xoá hai đường bằng nhau)
                    if let Some(t) = self.types {
                        match crate::secret::divergent_call_wipes(b, &t.db, cur) {
                            Ok(ps) => {
                                for p in &ps {
                                    if self.is_secret_place(b, p) {
                                        self.secret_wipes += 1;
                                        match self.resolve(p) {
                                            Ok((fr, l, path)) => {
                                                if let Err(e) = self.set_at(fr, l, &path, V::Uninit)
                                                {
                                                    return e;
                                                }
                                            }
                                            Err(e) => return e,
                                        }
                                    }
                                }
                            }
                            Err(m) => return Flow::Bug(m),
                        }
                    }
                    let (node, env) = match callee {
                        Callee::Fn { node, generics } => {
                            // Thân hợp đồng `⊳`/`⊲` có nút riêng, còn tham số kiểu trong thân thuộc về HÀM (`sig_node`), như codegen LLVM
                            let owner = self
                                .mir
                                .bodies
                                .iter()
                                .find(|x| x.node == *node)
                                .map_or(*node, |x| x.sig_node);
                            let env = self.callee_env(owner, generics);
                            (*node, env)
                        }
                        Callee::Value(_) => match callee_val {
                            Some(V::Fn(n, g)) => {
                                let env = self.fn_env(n, g);
                                (n, env)
                            }
                            Some(other) => return Flow::Bug(format!("gọi giá trị {other:?}")),
                            None => return Flow::Bug("gọi giá trị: callee chưa đọc".to_string()),
                        },
                        Callee::TraitMethod {
                            trait_def,
                            member,
                            self_ty,
                            generics,
                        } => {
                            let Some(t) = self.types else {
                                return Flow::Bug(
                                    "gọi qua trait cần bảng kiểu (Interp::with_types)".to_string(),
                                );
                            };
                            let st = self.sub_env(self_ty);
                            let ga: Vec<Ty> = generics.iter().map(|g| self.sub_env(g)).collect();
                            let Some((n, all)) =
                                t.db.resolve_trait_method(*trait_def, *member, &st, &ga)
                            else {
                                return Flow::Bug(format!(
                                    "E9901: không phân giải được phương thức trait trên `{st:?}`"
                                ));
                            };
                            (n, (t.db.fn_params(n), all))
                        }
                    };
                    let Some(cb) = self.mir.bodies.iter().find(|x| x.node == node) else {
                        let k = self.mir.keys.get(&node).cloned().unwrap_or_default();
                        if k.ends_with("core::abort") {
                            self.abort_at = self.abort_at.or(Some(t.source));
                            return Flow::Abort("abort".to_string());
                        }
                        if k.ends_with("core::exit") {
                            // ADR-P2-13 D1: đối số duy nhất là `u32`; dạng khác ⇒ MIR không hợp lệ (fail-closed), không đoán mã thoát
                            return match vals.as_slice() {
                                [V::Int(c, IntTy::U32)] => match u32::try_from(*c) {
                                    Ok(c) => Flow::Exit(c),
                                    Err(_) => Flow::Bug(format!("core::exit: mã ngoài u32: {c}")),
                                },
                                other => Flow::Bug(format!("core::exit: đối số {other:?}")),
                            };
                        }
                        if k == "$prelude::[T0]::len"
                            && let [V::Ref(fr, l, path)] = vals.as_slice()
                        {
                            // `<[T]>::len(&s)` của prelude (thân prelude không có MIR)
                            let n = match self.array_len(*fr, *l, path) {
                                Ok(n) => n as i128,
                                Err(e) => return e,
                            };
                            if let Err(e) = self.write(dest, V::Int(n, IntTy::Usize)) {
                                return e;
                            }
                            match target {
                                Some(x) => {
                                    cur = *x;
                                    continue;
                                }
                                None => return Flow::Bug("len trả về `!`".to_string()),
                            }
                        }
                        self.call_generics = env.1.clone();
                        match self.lang_ops(&k, &vals) {
                            Ok(Some(v)) => {
                                if let Err(e) = self.write(dest, v) {
                                    return e;
                                }
                                match target {
                                    Some(x) => {
                                        cur = *x;
                                        continue;
                                    }
                                    None => return Flow::Bug("intrinsic trả về `!`".to_string()),
                                }
                            }
                            Ok(None) => {}
                            Err(e) => {
                                // abort bên trong một intrinsic (`s.slice`) không qua `Assert`: chỗ là lời gọi
                                if matches!(e, Flow::Abort(_)) {
                                    self.abort_at = self.abort_at.or(Some(t.source));
                                }
                                return e;
                            }
                        }
                        if k == "$prelude::spawn"
                            && let [V::Fn(fnode, fgen), arg] = vals.as_slice()
                        {
                            // `spawn(f, a)` (công cụ test, NGOÀI TCB; M10 phải cài bằng luồng thật): chạy `f(a)` ngay, tuần tự và tất định
                            let Some(wb) = self.mir.bodies.iter().find(|x| x.node == *fnode) else {
                                return Flow::Bug("spawn: không có thân MIR của hàm".to_string());
                            };
                            // FB-C41 (Gemini G-04): bản sao Secret trong hộp heap của spawn bị xoá sau khi nạp (cùng quy tắc với bước đệm của codegen)
                            if self.secret_arg() {
                                self.secret_wipes += 1;
                            }
                            let env = self.fn_env(*fnode, fgen.clone());
                            match self.run_env(wb, vec![arg.clone()], env) {
                                Outcome::Value(_) => {}
                                Outcome::Abort(k) => return Flow::Abort(k),
                                Outcome::Exit(c) => return Flow::Exit(c),
                                Outcome::Bug(m) => return Flow::Bug(m),
                                Outcome::OutOfFuel => return Flow::Fuel,
                            }
                            if let Err(e) = self.write(dest, V::Unit) {
                                return e;
                            }
                            match target {
                                Some(x) => {
                                    cur = *x;
                                    continue;
                                }
                                None => return Flow::Bug("spawn trả về `!`".to_string()),
                            }
                        }
                        return Flow::Bug(format!("không có thân MIR cho {k}"));
                    };
                    match self.run_env(cb, vals, env) {
                        Outcome::Value(v) => {
                            if let Err(e) = self.write(dest, v) {
                                return e;
                            }
                        }
                        Outcome::Abort(k) => return Flow::Abort(k),
                        Outcome::Exit(c) => return Flow::Exit(c),
                        Outcome::Bug(m) => return Flow::Bug(m),
                        Outcome::OutOfFuel => return Flow::Fuel,
                    }
                    match target {
                        Some(x) => cur = *x,
                        None => return Flow::Bug("hàm `→ !` trả về".to_string()),
                    }
                }
            }
        }
    }

    /// Chạy drop glue của `place` (ADR-C18): một nguồn sự thật `TypeDb::drop_glue` với codegen. Không có bảng kiểu ⇒ chỉ chạy được khi
    /// chắc chắn không có `drop` người dùng nào (db rỗng); glue có lời gọi trên thân CHƯA elaboration ⇒ `Bug` (không đoán cờ drop).
    fn drop_place(&mut self, b: &'a Body, place: &Place) -> Result<(), Flow> {
        let Some(t) = self.types else {
            return Ok(());
        };
        if self.alias(place.local).is_some() || !t.db.glue_possible() {
            return Ok(());
        }
        let ty = crate::types::place_ty(b, place)
            .ok_or_else(|| Flow::Bug(format!("drop: kiểu của {place:?}")))?;
        let ty = self.sub_env(&ty);
        let glue =
            t.db.drop_glue(&ty)
                .map_err(|e| Flow::Bug(format!("drop glue: {e}")))?;
        if glue.is_nothing() {
            return Ok(());
        }
        if !b.drops_elaborated {
            return Err(Flow::Bug(format!(
                "drop glue có `drop` người dùng trên thân chưa elaboration `{}`",
                b.key
            )));
        }
        let (fr, local, path) = self.resolve(place)?;
        self.run_glue(fr, local, path, &glue)
    }

    fn run_glue(
        &mut self,
        fr: usize,
        local: usize,
        path: Vec<Step>,
        g: &gt_types::Glue,
    ) -> Result<(), Flow> {
        use gt_types::Glue;
        match g {
            Glue::Nothing => Ok(()),
            Glue::Call(node, inner) => {
                let mir = self.mir;
                let Some(cb) = mir.bodies.iter().find(|x| x.node == *node) else {
                    return Err(Flow::Bug("drop: không có thân MIR của `drop`".to_string()));
                };
                match self.run_env(
                    cb,
                    vec![V::Ref(fr, local, path.clone())],
                    (Vec::new(), Vec::new()),
                ) {
                    Outcome::Value(_) => {}
                    Outcome::Abort(k) => return Err(Flow::Abort(k)),
                    Outcome::Exit(c) => return Err(Flow::Exit(c)),
                    Outcome::Bug(m) => return Err(Flow::Bug(m)),
                    Outcome::OutOfFuel => return Err(Flow::Fuel),
                }
                self.run_glue(fr, local, path, inner)
            }
            Glue::Free(_, inner, wipe) => {
                let cell = match self.get(fr, local, &path)? {
                    V::Adt(0, f) => match f.first() {
                        Some(V::Ref(0, c, _)) => *c,
                        _ => return Err(Flow::Bug("drop Owned: con trỏ lạ".to_string())),
                    },
                    other => return Err(Flow::Bug(format!("drop Owned trên {other:?}"))),
                };
                self.run_glue(0, cell, Vec::new(), inner)?;
                if *wipe {
                    self.secret_wipes += 1;
                }
                self.heap_free(cell).map(|_| ())
            }
            Glue::Buffer(_) => {
                let mut cp = path.clone();
                cp.push(Step::Field(3));
                let V::Int(cap, _) = self.get(fr, local, &cp)? else {
                    return Err(Flow::Bug("drop Vec: cap không phải số nguyên".to_string()));
                };
                if cap != 0 {
                    self.secret_wipes += 1;
                }
                let mut items = path;
                items.push(Step::Field(1));
                self.set_at(fr, local, &items, V::Uninit)
            }
            Glue::Wipe(inner) => {
                // trường `v` (chỉ số 0) trước, rồi xoá cả Secret
                let mut p = path.clone();
                p.push(Step::Field(0));
                self.run_glue(fr, local, p, inner)?;
                self.secret_wipes += 1;
                self.set_at(fr, local, &path, V::Uninit)
            }
            Glue::Fields(fs) => {
                for (i, _, fg) in fs {
                    let mut p = path.clone();
                    p.push(Step::Field(*i as usize));
                    self.run_glue(fr, local, p, fg)?;
                }
                Ok(())
            }
            Glue::Variants(vs) => {
                let vi = match self.get(fr, local, &path)? {
                    V::Adt(vi, _) => vi,
                    other => return Err(Flow::Bug(format!("drop enum trên {other:?}"))),
                };
                if let Some((_, fs)) = vs.iter().find(|(v, _)| *v == vi) {
                    for (i, _, fg) in fs {
                        let mut p = path.clone();
                        p.push(Step::Field(*i as usize));
                        self.run_glue(fr, local, p, fg)?;
                    }
                }
                Ok(())
            }
            Glue::Array(n, _, eg) => {
                for i in 0..*n {
                    let mut p = path.clone();
                    p.push(Step::Index(usize::try_from(i).unwrap_or(usize::MAX)));
                    self.run_glue(fr, local, p, eg)?;
                }
                Ok(())
            }
        }
    }

    /// Kiểu SAU KHI THẾ của chỗ có chứa `Secret` không (ADR-P2-03).
    fn is_secret_place(&self, b: &Body, p: &Place) -> bool {
        let Some(t) = self.types else {
            return false;
        };
        if self.alias(p.local).is_some() || !t.db.secret_used {
            return false;
        }
        crate::types::place_ty(b, p).is_some_and(|ty| t.db.contains_secret(&self.sub_env(&ty)))
    }

    /// đối số kiểu đầu tiên của lời gọi intrinsic hiện tại có chứa `Secret` không
    fn secret_arg(&self) -> bool {
        let Some(t) = self.types else {
            return false;
        };
        t.db.secret_used
            && self
                .call_generics
                .first()
                .is_some_and(|g| t.db.contains_secret(g))
    }

    /// Số lần xoá Secret đã thực hiện (để đối chiếu với `gritrt_secret_wipe` của exe).
    #[must_use]
    pub fn secret_wipes(&self) -> u64 {
        self.secret_wipes
    }

    fn stmt(&mut self, b: &'a Body, s: &Statement) -> Result<(), Flow> {
        match &s.kind {
            StatementKind::Wipe(p) => {
                if self.is_secret_place(b, p) {
                    self.secret_wipes += 1;
                    let (fr, l, path) = self.resolve(p)?;
                    self.set_at(fr, l, &path, V::Uninit)?;
                }
                Ok(())
            }
            StatementKind::Assign(p, rv) => {
                if p.projection.is_empty() {
                    let t = self.top();
                    self.frames[t].aliases.remove(&p.local.index());
                    if matches!(b.local(p.local).kind, LocalKind::Temp)
                        && let Rvalue::Use(Operand::Const(Const::Item { node, .. })) = rv
                        && let Some(&slot) = self.statics.get(node)
                    {
                        self.frames[t].aliases.insert(p.local.index(), slot);
                        return Ok(());
                    }
                }
                let v = self.rvalue(rv)?;
                self.write(p, v)
            }
            StatementKind::StorageLive(l) | StatementKind::StorageDead(l) => {
                let t = self.top();
                self.frames[t].aliases.remove(&l.index());
                self.frames[t].locals[l.index()] = V::Uninit;
                Ok(())
            }
            StatementKind::FakeRead(..) | StatementKind::Nop => Ok(()),
        }
    }

    fn alias(&self, l: Local) -> Option<usize> {
        self.frames[self.top()].aliases.get(&l.index()).copied()
    }

    // Độ sâu có thể dùng lại sau return, định danh khung thì không.
    fn frame_index(&self, id: usize) -> Result<usize, Flow> {
        self.frames
            .binary_search_by_key(&id, |f| f.id)
            .map_err(|_| Flow::Bug(format!("tham chiếu tới khung {id} đã trả về")))
    }

    /// Phân giải một chỗ thành (khung, local, đường đi).
    fn resolve(&self, p: &Place) -> Result<(usize, usize, Vec<Step>), Flow> {
        let (mut fr, mut local) = match self.alias(p.local) {
            Some(slot) => (0, slot),
            None => (self.frames[self.top()].id, p.local.index()),
        };
        let mut path: Vec<Step> = Vec::new();
        for e in &p.projection {
            match e {
                PlaceElem::Deref => {
                    let v = self.get(fr, local, &path)?;
                    match v {
                        V::Ref(f2, l2, p2) => {
                            fr = f2;
                            local = l2;
                            path = p2;
                        }
                        // `&str` là `V::Str` (giá trị, không có vị trí riêng): `*s` giữ nguyên chỗ chứa `s`
                        V::Str(_) => {}
                        other => return Err(Flow::Bug(format!("deref {other:?}"))),
                    }
                }
                PlaceElem::Field(i, _) => path.push(Step::Field(*i as usize)),
                PlaceElem::Downcast(_) => {}
                PlaceElem::Index(l) => {
                    let i = self.local_usize(*l)?;
                    path.push(Step::Index(i));
                }
                PlaceElem::Subslice { from, to } => {
                    let a = self.local_usize(*from)?;
                    let b = match to {
                        Some(t) => self.local_usize(*t)?,
                        None => self.array_len(fr, local, &path)?,
                    };
                    // lát của lát gộp thành MỘT cửa sổ: hai bước `Sub` liền nhau làm `array_mut` không đi được, và đường đi dài thêm mỗi lần cắt
                    if let Some(Step::Sub(x, y)) = path.last_mut()
                        && a <= b
                        && b <= *y - *x
                    {
                        (*x, *y) = (*x + a, *x + b);
                    } else {
                        path.push(Step::Sub(a, b));
                    }
                }
            }
        }
        Ok((fr, local, path))
    }

    fn local_usize(&self, l: Local) -> Result<usize, Flow> {
        let (fr, i, path) = self.resolve(&Place::local(l))?;
        match &self.get(fr, i, &path)? {
            V::Int(i, _) => usize::try_from(*i).map_err(|_| Flow::Bug("chỉ số âm".to_string())),
            other => Err(Flow::Bug(format!("chỉ số {other:?}"))),
        }
    }

    /// Đọc một chỗ. Đi theo THAM CHIẾU và chỉ sao chép giá trị cuối: sao cả local rồi mới đi từng bước thì đọc một phần tử của `Vec` n phần
    /// tử tốn O(n), và vòng lặp đọc hết Vec thành bậc hai.
    fn get(&self, fr: usize, local: usize, path: &[Step]) -> Result<V, Flow> {
        let v = self.frames[self.frame_index(fr)?]
            .locals
            .get(local)
            .ok_or_else(|| Flow::Bug("tham chiếu ngoài khung".into()))?;
        Self::walk(v, path, local)
    }

    fn walk(v: &V, path: &[Step], local: usize) -> Result<V, Flow> {
        let dead = || Flow::Bug(format!("đọc _{local} chưa gán / đã chết"));
        let outside = || Flow::Bug("chỉ số ngoài biên KHÔNG có assert".to_string());
        let Some((st, rest)) = path.split_first() else {
            return if *v == V::Uninit {
                Err(dead())
            } else {
                Ok(v.clone())
            };
        };
        match (st, v) {
            (Step::Field(i), V::Tuple(x) | V::Adt(_, x)) => Self::walk(
                x.get(*i).ok_or_else(|| Flow::Bug("trường".to_string()))?,
                rest,
                local,
            ),
            (Step::Index(i), V::Array(x)) => {
                Self::walk(x.get(*i).ok_or_else(outside)?, rest, local)
            }
            (Step::Sub(a, b), V::Array(x)) => {
                let part = x
                    .get(*a..*b)
                    .ok_or_else(|| Flow::Bug("lát ngoài biên".to_string()))?;
                match rest.split_first() {
                    // phần tử của lát: khỏi dựng lại cả lát
                    Some((Step::Index(i), after)) => {
                        Self::walk(part.get(*i).ok_or_else(outside)?, after, local)
                    }
                    Some(_) => Self::walk(&V::Array(part.to_vec()), rest, local),
                    None => Ok(V::Array(part.to_vec())),
                }
            }
            (_, V::Uninit) => Err(dead()),
            (s, o) => Err(Flow::Bug(format!("bước {s:?} trên {o:?}"))),
        }
    }

    fn write(&mut self, p: &Place, val: V) -> Result<(), Flow> {
        let (fr, local, path) = self.resolve(p)?;
        self.set_at(fr, local, &path, val)
    }

    /// Ghi `val` vào (khung, local, đường đi).
    fn set_at(&mut self, fr: usize, local: usize, path: &[Step], val: V) -> Result<(), Flow> {
        // Downcast + Field trên enum: ghi vào trường của biến thể; ghi cả biến thể khi không có đường
        fn set(slot: &mut V, path: &[Step], val: V) -> Result<(), String> {
            match path.split_first() {
                None => {
                    *slot = val;
                    Ok(())
                }
                Some((Step::Field(i), rest)) => match slot {
                    V::Tuple(x) | V::Adt(_, x) => set(x.get_mut(*i).ok_or("trường")?, rest, val),
                    _ => Err("ghi trường vào giá trị không phải aggregate".to_string()),
                },
                Some((Step::Index(i), rest)) => match slot {
                    V::Array(x) => set(x.get_mut(*i).ok_or("chỉ số")?, rest, val),
                    _ => Err("ghi chỉ số vào giá trị không phải mảng".to_string()),
                },
                // ghi qua lát `a[from..to]`: làm việc trên bản sao của cửa sổ rồi chép lại (đường đi còn lại là chỉ số tính theo cửa sổ)
                Some((Step::Sub(a, b), rest)) => match slot {
                    V::Array(x) => {
                        let mut w = V::Array(x.get(*a..*b).ok_or("lát ngoài biên")?.to_vec());
                        set(&mut w, rest, val)?;
                        match w {
                            V::Array(nw) if nw.len() == *b - *a => {
                                x[*a..*b].clone_from_slice(&nw);
                                Ok(())
                            }
                            _ => Err("ghi vào lát đổi độ dài".to_string()),
                        }
                    }
                    _ => Err("ghi vào lát của giá trị không phải mảng".to_string()),
                },
            }
        }
        let index = self.frame_index(fr)?;
        let slot = self.frames[index]
            .locals
            .get_mut(local)
            .ok_or_else(|| Flow::Bug("tham chiếu ngoài khung".into()))?;
        set(slot, path, val).map_err(Flow::Bug)
    }

    /// Độ dài mảng tại (khung, local, đường đi), không sao chép phần tử nào trên đường thường gặp.
    fn array_len(&self, fr: usize, local: usize, path: &[Step]) -> Result<usize, Flow> {
        fn go(v: &V, path: &[Step]) -> Option<usize> {
            let Some((st, rest)) = path.split_first() else {
                let V::Array(x) = v else {
                    return None;
                };
                return Some(x.len());
            };
            match (st, v) {
                (Step::Field(i), V::Tuple(x) | V::Adt(_, x)) => go(x.get(*i)?, rest),
                (Step::Index(i), V::Array(x)) => go(x.get(*i)?, rest),
                (Step::Sub(a, b), V::Array(x)) => {
                    let part = x.get(*a..*b)?;
                    let Some((next, after)) = rest.split_first() else {
                        return Some(part.len());
                    };
                    let Step::Index(i) = next else {
                        return None;
                    };
                    go(part.get(*i)?, after)
                }
                (Step::Field(_) | Step::Index(_) | Step::Sub(..), _) => None,
            }
        }
        let slot = self.frames[self.frame_index(fr)?].locals.get(local);
        if let Some(n) = slot.and_then(|v| go(v, path)) {
            return Ok(n);
        }
        // đường hiếm hoặc đường lỗi: đọc đầy đủ để lỗi nói đúng nguyên nhân
        match self.get(fr, local, path)? {
            V::Array(x) => Ok(x.len()),
            other => Err(Flow::Bug(format!("độ dài của {other:?}"))),
        }
    }

    /// Mảng tại (khung, local, đường đi), để sửa tại chỗ.
    fn array_mut(&mut self, fr: usize, local: usize, path: &[Step]) -> Result<&mut Vec<V>, Flow> {
        fn go<'v>(slot: &'v mut V, path: &[Step]) -> Option<&'v mut Vec<V>> {
            let Some((st, rest)) = path.split_first() else {
                let V::Array(x) = slot else {
                    return None;
                };
                return Some(x);
            };
            match (st, slot) {
                (Step::Field(i), V::Tuple(x) | V::Adt(_, x)) => go(x.get_mut(*i)?, rest),
                (Step::Index(i), V::Array(x)) => go(x.get_mut(*i)?, rest),
                // phần tử của một lát: chỉ số tính theo cửa sổ
                (Step::Sub(a, b), V::Array(x)) => {
                    let (next, after) = rest.split_first()?;
                    let Step::Index(i) = next else {
                        return None;
                    };
                    go(x.get_mut(*a..*b)?.get_mut(*i)?, after)
                }
                (Step::Field(_) | Step::Index(_) | Step::Sub(..), _) => None,
            }
        }
        let index = self.frame_index(fr)?;
        let slot = self.frames[index]
            .locals
            .get_mut(local)
            .ok_or_else(|| Flow::Bug("tham chiếu ngoài khung".into()))?;
        go(slot, path).ok_or_else(|| Flow::Bug("chỗ cần sửa không phải mảng".to_string()))
    }

    /// `V::Ref` trỏ tới `V::Str` ⇒ chính `V::Str` đó (FB-S17a); giá trị khác giữ nguyên
    fn through_str_ref(&self, v: V) -> Result<V, Flow> {
        if let V::Ref(fr, l, p) = &v
            && let s @ V::Str(_) = self.get(*fr, *l, p)?
        {
            return Ok(s);
        }
        Ok(v)
    }

    /// Lang item đồng thời/mutability bên trong (`Cell`, `Mutex`, `Atomic`): CÔNG CỤ TEST, NGOÀI TCB, thực thi TUẦN TỰ. Ngữ nghĩa này KHÔNG
    /// phải bằng chứng cho ngữ nghĩa codegen (M10 phải dùng atomics/khoá LLVM thật; ADR-027 §1). `Ok(None)`: không phải intrinsic loại này.
    /// `&str` của thông dịch là `V::Str`: `len`, `slice` (kiểm `from ≤ to ≤ len` và BIÊN KÝ TỰ; sai ⇒ abort `slice_range`)
    fn str_op(&self, m: &str, vals: &[V]) -> Result<V, Flow> {
        let mut owned: Vec<V> = Vec::new();
        for v in vals {
            owned.push(match v {
                V::Ref(fr, l, p) => match self.get(*fr, *l, p)? {
                    s @ V::Str(_) => s,
                    other => other,
                },
                other => other.clone(),
            });
        }
        let vals = owned.as_slice();
        match (m, vals) {
            ("len", [V::Str(s)]) => Ok(V::Int(s.len() as i128, IntTy::Usize)),
            ("slice", [V::Str(s), V::Int(f, _), V::Int(t, _)]) => {
                let (f, t) = (*f as usize, *t as usize);
                if f <= t && t <= s.len() && s.is_char_boundary(f) && s.is_char_boundary(t) {
                    Ok(V::Str(s[f..t].to_string()))
                } else {
                    Err(Flow::Abort("slice_range".to_string()))
                }
            }
            _ => Err(Flow::Bug(format!("str::{m}: đối số không đúng dạng"))),
        }
    }

    /// byte của một mảng `V::Array` giá trị u8
    fn bytes_of(v: &V) -> Result<Vec<u8>, Flow> {
        let V::Array(a) = v else {
            return Err(Flow::Bug("kỳ vọng mảng byte".to_string()));
        };
        a.iter()
            .map(|x| match x {
                V::Int(b, _) => Ok(*b as u8),
                _ => Err(Flow::Bug("phần tử không phải byte".to_string())),
            })
            .collect()
    }

    /// `f64::{sqrt, to_i64, to_bits, from_bits, is_nan}` (ADR-035 §B): `to_i64` ⇒ `None` nếu NaN, ±∞ hoặc ngoài miền i64; phần thập phân cắt về 0.
    fn f64_op(m: &str, vals: &[V]) -> Result<V, Flow> {
        match (m, vals) {
            ("sqrt", [V::Float(x)]) => Ok(V::Float(x.sqrt())),
            ("is_nan", [V::Float(x)]) => Ok(V::Bool(x.is_nan())),
            ("to_bits", [V::Float(x)]) => Ok(V::Int(i128::from(x.to_bits()), IntTy::U64)),
            ("to_i64", [V::Float(x)]) => Ok(
                if x.is_finite()
                    && *x >= -9_223_372_036_854_775_808.0
                    && *x < 9_223_372_036_854_775_808.0
                {
                    V::Adt(1, vec![V::Int(i128::from(x.trunc() as i64), IntTy::I64)])
                } else {
                    V::Adt(0, Vec::new())
                },
            ),
            _ => Err(Flow::Bug(format!("f64::{m}: đối số không đúng dạng"))),
        }
    }

    /// `Text<'a>` (ADR-035) trên thông dịch: `Adt(0, [Vec])`, `Vec = Adt(0, [arena, Array(byte), len, cap])`; bất biến UTF-8 giữ bằng cách chỉ
    /// thêm `String`/`char`/byte đã kiểm bằng `std::str::from_utf8` (nguồn độc lập với bộ sinh).
    fn text_op(&mut self, m: &str, vals: &[V]) -> Result<V, Flow> {
        let bug = |t: &str| Flow::Bug(format!("Text::{m}: {t}"));
        let mk = |arena: &V| {
            V::Adt(
                0,
                vec![V::Adt(
                    0,
                    vec![
                        arena.clone(),
                        V::Array(Vec::new()),
                        V::Int(0, IntTy::Usize),
                        V::Int(0, IntTy::Usize),
                    ],
                )],
            )
        };
        match (m, vals) {
            ("new", [arena]) => Ok(mk(arena)),
            ("from_utf8", [arena, V::Ref(fr, l, path)]) => {
                let bytes = Self::bytes_of(&self.get(*fr, *l, path)?)?;
                if std::str::from_utf8(&bytes).is_err() {
                    return Ok(V::Adt(0, Vec::new()));
                }
                let mut t = mk(arena);
                let V::Adt(_, f) = &mut t else {
                    return Err(bug("dựng Text"));
                };
                let V::Adt(_, vf) = &mut f[0] else {
                    return Err(bug("dựng Vec"));
                };
                vf[1] = V::Array(
                    bytes
                        .iter()
                        .map(|b| V::Int(i128::from(*b), IntTy::U8))
                        .collect(),
                );
                let n = bytes.len() as i128;
                vf[2] = V::Int(n, IntTy::Usize);
                vf[3] = V::Int(if n == 0 { 0 } else { n.max(16) }, IntTy::Usize);
                Ok(V::Adt(1, vec![t]))
            }
            ("len", [V::Ref(fr, l, path)]) => {
                let mut p = path.clone();
                p.extend([Step::Field(0), Step::Field(2)]);
                self.get(*fr, *l, &p)
            }
            ("as_bytes", [V::Ref(fr, l, path)]) => {
                let mut p = path.clone();
                p.extend([Step::Field(0), Step::Field(1)]);
                Ok(V::Ref(*fr, *l, p))
            }
            ("as_str", [V::Ref(fr, l, path)]) => {
                let mut p = path.clone();
                p.extend([Step::Field(0), Step::Field(1)]);
                let bytes = Self::bytes_of(&self.get(*fr, *l, &p)?)?;
                String::from_utf8(bytes)
                    .map(V::Str)
                    .map_err(|_| bug("bất biến UTF-8 bị phá"))
            }
            ("push_str" | "push_char" | "push_utf8", [V::Ref(fr, l, path), x]) => {
                let add: Vec<u8> = match (m, x) {
                    ("push_str", V::Str(s)) => s.as_bytes().to_vec(),
                    ("push_char", V::Char(c)) => {
                        let ch = char::from_u32(*c).ok_or_else(|| bug("char không hợp lệ"))?;
                        ch.to_string().into_bytes()
                    }
                    ("push_utf8", V::Ref(fr2, l2, p2)) => {
                        let b = Self::bytes_of(&self.get(*fr2, *l2, p2)?)?;
                        if std::str::from_utf8(&b).is_err() {
                            return Ok(V::Bool(false));
                        }
                        b
                    }
                    _ => return Err(bug("đối số không đúng dạng")),
                };
                let mut items = path.clone();
                items.extend([Step::Field(0), Step::Field(1)]);
                let V::Array(mut a) = self.get(*fr, *l, &items)? else {
                    return Err(bug("trường byte không phải mảng"));
                };
                a.extend(add.iter().map(|b| V::Int(i128::from(*b), IntTy::U8)));
                let n = a.len() as i128;
                self.set_at(*fr, *l, &items, V::Array(a))?;
                let mut lp = path.clone();
                lp.extend([Step::Field(0), Step::Field(2)]);
                self.set_at(*fr, *l, &lp, V::Int(n, IntTy::Usize))?;
                let mut cp = path.clone();
                cp.extend([Step::Field(0), Step::Field(3)]);
                let V::Int(cap, t) = self.get(*fr, *l, &cp)? else {
                    return Err(bug("cap không phải số nguyên"));
                };
                if n > cap {
                    self.buffer_replaced(cap);
                    // cùng luật với `vec_extend` của codegen: số lần nới quyết định số lần xoá bộ đệm cũ
                    self.set_at(*fr, *l, &cp, V::Int(n.max(cap * 2).max(16), t))?;
                }
                Ok(if m == "push_utf8" {
                    V::Bool(true)
                } else {
                    V::Unit
                })
            }
            _ => Err(bug("đối số không đúng dạng")),
        }
    }

    /// `Vec<'a, T>` (ADR-032 phụ lục A) trên thông dịch: giá trị `Adt(0, [arena, Array(phần tử), len, cap])`; `Array` luôn có đúng `len`
    /// phần tử. Không mô phỏng hết Arena/tràn kích thước (thông dịch không có bố cục): các abort đó chỉ kiểm trên exe.
    /// `Owned<T>` (ADR-C18 bước 2): khối heap = một ô trong kho khung 0; `Owned` = `Adt(0, [Ref(0, ô, [])])` (bố cục `{ ptr }`). Trả khối =
    /// đánh dấu ô `Uninit` ⇒ đọc qua tham chiếu cũ hoặc trả lần hai là `Bug` (thông dịch là bộ chạy THAM CHIẾU cho hợp đồng B5).
    fn owned_op(&mut self, m: &str, vals: &[V]) -> Result<V, Flow> {
        let bug = |t: &str| Flow::Bug(format!("Owned::{m}: {t}"));
        match (m, vals) {
            ("new", [_cap, v]) => {
                let l = self.frames[0].locals.len();
                self.frames[0].locals.push(v.clone());
                self.heap.push(l);
                Ok(V::Adt(0, vec![V::Ref(0, l, Vec::new())]))
            }
            ("get" | "get_mut", [V::Ref(fr, l, path)]) => match self.get(*fr, *l, path)? {
                V::Adt(0, f) => match f.first() {
                    Some(p @ V::Ref(0, cell, _)) if self.frames[0].locals[*cell] != V::Uninit => {
                        Ok(p.clone())
                    }
                    _ => Err(bug("khối đã trả hoặc con trỏ lạ")),
                },
                _ => Err(bug("không phải Owned")),
            },
            ("into_inner", [V::Adt(0, f)]) => match f.first() {
                Some(V::Ref(0, cell, _)) => {
                    // FB-C41 (Gemini G-04): khối heap chứa Secret bị xoá trước khi trả cho allocator
                    if self.secret_arg() {
                        self.secret_wipes += 1;
                    }
                    self.heap_free(*cell)
                }
                _ => Err(bug("con trỏ lạ")),
            },
            _ => Err(bug("đối số không đúng dạng")),
        }
    }

    /// Trả khối heap `cell`: lấy giá trị ra, đánh dấu chết. Trả lần hai / ô không phải heap ⇒ `Bug`.
    fn heap_free(&mut self, cell: usize) -> Result<V, Flow> {
        if !self.heap.contains(&cell) {
            return Err(Flow::Bug(
                "heap: trả một ô không phải khối heap".to_string(),
            ));
        }
        if !self.freed.insert(cell) {
            return Err(Flow::Bug("heap: trả khối hai lần".to_string()));
        }
        Ok(std::mem::replace(
            &mut self.frames[0].locals[cell],
            V::Uninit,
        ))
    }

    /// Số khối heap còn sống (để test phát hiện rò rỉ: chương trình kết thúc bình thường phải là 0).
    #[must_use]
    pub fn heap_live(&self) -> usize {
        self.heap.iter().filter(|c| !self.freed.contains(c)).count()
    }

    /// B6 §30.6: `Vec`/`Text` nới dung lượng ⇒ bộ đệm cũ (`cap ≠ 0`) bị ghi 0 trong chương trình có dùng `Secret` (như codegen).
    fn buffer_replaced(&mut self, old_cap: i128) {
        if old_cap != 0 && self.types.is_some_and(|t| t.db.secret_used) {
            self.secret_wipes += 1;
        }
    }

    fn vec_op(&mut self, m: &str, vals: &[V]) -> Result<V, Flow> {
        let bug = |t: &str| Flow::Bug(format!("Vec::{m}: {t}"));
        match (m, vals) {
            ("new", [arena]) => Ok(V::Adt(
                0,
                vec![
                    arena.clone(),
                    V::Array(Vec::new()),
                    V::Int(0, IntTy::Usize),
                    V::Int(0, IntTy::Usize),
                ],
            )),
            ("len", [V::Ref(fr, l, path)]) => {
                let mut p = path.clone();
                p.push(Step::Field(2));
                self.get(*fr, *l, &p)
            }
            ("as_slice" | "as_mut_slice", [V::Ref(fr, l, path)]) => {
                let mut p = path.clone();
                p.push(Step::Field(1));
                Ok(V::Ref(*fr, *l, p))
            }
            ("truncate", [V::Ref(fr, l, path), V::Int(n, _)]) => {
                // `len ← min(n, len)`; không bao giờ tăng; `Array` giữ đúng `len` phần tử
                let mut items = path.clone();
                items.push(Step::Field(1));
                let V::Array(mut a) = self.get(*fr, *l, &items)? else {
                    return Err(bug("trường phần tử không phải mảng"));
                };
                let keep = usize::try_from(*n).unwrap_or(usize::MAX).min(a.len());
                a.truncate(keep);
                self.set_at(*fr, *l, &items, V::Array(a))?;
                let mut lp = path.clone();
                lp.push(Step::Field(2));
                self.set_at(*fr, *l, &lp, V::Int(keep as i128, IntTy::Usize))?;
                Ok(V::Unit)
            }
            ("reserve", [V::Ref(fr, l, path), V::Int(n, _)]) => {
                // chỉ ghi nhận dung lượng (thông dịch không có bố cục/giới hạn bộ nhớ)
                let mut cp = path.clone();
                cp.push(Step::Field(3));
                let V::Int(cap, t) = self.get(*fr, *l, &cp)? else {
                    return Err(bug("cap không phải số nguyên"));
                };
                if *n > cap {
                    self.buffer_replaced(cap);
                    self.set_at(*fr, *l, &cp, V::Int(*n, t))?;
                }
                Ok(V::Unit)
            }
            ("push", [V::Ref(fr, l, path), x]) => {
                let mut items = path.clone();
                items.push(Step::Field(1));
                // đẩy TẠI CHỖ: chép cả mảng ra rồi ghi lại làm n lần `push` thành bậc hai
                let a = self.array_mut(*fr, *l, &items)?;
                a.push(x.clone());
                let n = a.len() as i128;
                let mut lp = path.clone();
                lp.push(Step::Field(2));
                self.set_at(*fr, *l, &lp, V::Int(n, IntTy::Usize))?;
                let mut cp = path.clone();
                cp.push(Step::Field(3));
                let V::Int(cap, t) = self.get(*fr, *l, &cp)? else {
                    return Err(bug("cap không phải số nguyên"));
                };
                if n > cap {
                    self.buffer_replaced(cap);
                    self.set_at(*fr, *l, &cp, V::Int((cap * 2).max(4), t))?;
                }
                Ok(V::Unit)
            }
            _ => Err(bug("đối số không đúng dạng")),
        }
    }

    fn lang_ops(&mut self, key: &str, vals: &[V]) -> Result<Option<V>, Flow> {
        // phép bit u32 của prelude (Q9): thân không có MIR; M7 đã chèn Assert `n < 32` ở chỗ gọi nên n ≥ 32 không tới được đây
        if let Some(name) = key.strip_prefix("$prelude::")
            && matches!(
                name,
                "band" | "bor" | "bxor" | "bnot" | "shl" | "shr" | "rotr" | "rotl"
            )
        {
            let get = |i: usize| match vals.get(i) {
                Some(V::Int(x, t)) => Ok((*x as u64 & 0xFFFF_FFFF, *t)),
                _ => Err(Flow::Bug(format!("{name}: đối số không phải số nguyên"))),
            };
            let (a, t) = get(0)?;
            let m = 0xFFFF_FFFFu64;
            let r = match name {
                "bnot" => !a & m,
                "band" | "bor" | "bxor" => {
                    let (b, _) = get(1)?;
                    match name {
                        "band" => a & b,
                        "bor" => a | b,
                        _ => a ^ b,
                    }
                }
                _ => {
                    let (n, _) = get(1)?;
                    if n >= 32 {
                        return Err(Flow::Bug(format!("{name}: n ≥ 32 không có Assert")));
                    }
                    match name {
                        "shl" => (a << n) & m,
                        "shr" => a >> n,
                        "rotr" => ((a >> n) | (a << (32 - n))) & m,
                        _ => ((a << n) | (a >> (32 - n))) & m,
                    }
                }
            };
            return Ok(Some(V::Int(i128::from(r), t)));
        }
        let is = |name: &str| key.contains(name);
        let m = key.rsplit("::").next().unwrap_or("");
        if key.starts_with("$prelude::Vec<") {
            return self.vec_op(m, vals).map(Some);
        }
        if key == "$prelude::root_alloc" && vals.is_empty() {
            // `Cap<Alloc>`: giá trị zero (như codegen `RootCap`); quyền nằm ở việc sở hữu giá trị (D29). Các `root_*` khác cần I/O — thông dịch không hỗ trợ.
            return Ok(Some(V::Adt(
                0,
                vec![V::Adt(0, vec![V::Int(0, IntTy::I32)])],
            )));
        }
        if key.starts_with("$prelude::Secret<") {
            // `Secret<T> { v }`: `new` bọc, `declassify` lấy `v` (ADR-P2-03; S201 do M9 báo)
            return match (key.rsplit("::").next().unwrap_or(""), vals) {
                ("new", [v]) => Ok(Some(V::Adt(0, vec![v.clone()]))),
                ("declassify", [V::Adt(0, f)]) => f
                    .first()
                    .cloned()
                    .map(Some)
                    .ok_or_else(|| Flow::Bug("Secret::declassify: thiếu trường".to_string())),
                _ => Err(Flow::Bug(format!("Secret: thao tác lạ {key}"))),
            };
        }
        if key.starts_with("$prelude::Owned<") {
            return self.owned_op(m, vals).map(Some);
        }
        if key == "$prelude::Option<T0>::is_some" || key == "$prelude::Option<T0>::unwrap" {
            // TCB A (2026-11-30), như codegen `option_op`: `Some` = biến thể 1. `unwrap(None)` không tới được (M7 chứng minh `⊳ self.is_some()`
            // hoặc đã chèn `Assert`) ⇒ `Bug`, như `shl` với n ≥ 32
            let v = match vals {
                [V::Ref(fr, l, p)] if m == "is_some" => self.get(*fr, *l, p)?,
                [v] if m == "unwrap" => v.clone(),
                _ => return Err(Flow::Bug(format!("{key}: đối số không đúng dạng"))),
            };
            return match (m, v) {
                ("is_some", V::Adt(tag, _)) => Ok(Some(V::Bool(tag == 1))),
                ("unwrap", V::Adt(1, mut f)) if f.len() == 1 => {
                    // V3-14a (D13; ADR-P2-13 §13.5, FB-S15a): codegen/GLIR chép `Option<T>` vào ô tạm rồi XOÁ nó iff `secret_used ∧ contains_secret(Option<T>)`
                    // (sau `guard` thẻ và `load`) — đường `None` (`Bug`) không tới điểm xoá; `is_some` đi qua tham chiếu nên không xoá. Kiểu `Option<T>` dựng từ
                    // CHÍNH `TypeDb` (không vị từ tay); không dựng được ⇒ `Bug` (fail-closed, không đếm im lặng).
                    if let Some(t) = self.types
                        && t.db.secret_used
                    {
                        let Some(od) =
                            t.db.adts
                                .iter()
                                .find(|(_, a)| a.lang == Some(gt_types::Lang::Option))
                                .map(|(d, _)| *d)
                        else {
                            return Err(Flow::Bug(
                                "Option::unwrap: không tìm thấy kiểu Option".into(),
                            ));
                        };
                        if t.db
                            .contains_secret(&Ty::Adt(od, self.call_generics.clone()))
                        {
                            self.secret_wipes += 1;
                        }
                    }
                    Ok(f.pop())
                }
                ("unwrap", V::Adt(0, _)) => Err(Flow::Bug(
                    "Option::unwrap trên None không có Assert".to_string(),
                )),
                _ => Err(Flow::Bug(format!("{key}: giá trị không phải Option"))),
            };
        }
        if key.ends_with("core::f64_from_bits")
            && let [V::Int(b, _)] = vals
        {
            return Ok(Some(V::Float(f64::from_bits(*b as u64))));
        }
        if let Some(name) = key.strip_prefix("$prelude::f64::") {
            return Self::f64_op(name, vals).map(Some);
        }
        if key.starts_with("$prelude::Text::") {
            return self.text_op(m, vals).map(Some);
        }
        if key == "$prelude::str::len" || key == "$prelude::str::slice" {
            return self.str_op(m, vals).map(Some);
        }
        if key == "$prelude::str::as_bytes" {
            let s = match vals {
                [V::Str(s)] => s.clone(),
                [V::Ref(fr, l, p)] => match self.get(*fr, *l, p)? {
                    V::Str(s) => s,
                    _ => return Err(Flow::Bug("str::as_bytes: không phải chuỗi".to_string())),
                },
                _ => {
                    return Err(Flow::Bug(
                        "str::as_bytes: đối số không đúng dạng".to_string(),
                    ));
                }
            };
            let bytes = V::Array(
                s.bytes()
                    .map(|b| V::Int(i128::from(b), IntTy::U8))
                    .collect(),
            );
            return Ok(Some(self.leak(bytes)));
        }
        if key == "$prelude::Arena::new"
            || key == "$prelude::Arena::reset"
            || key == "$prelude::Cap<Alloc>::arena"
        {
            // Arena của thông dịch: tay cầm 0, không giới hạn bộ nhớ; `reset` không làm gì (M6 đã bảo đảm không còn tham chiếu vào nội dung).
            // `Cap<Alloc>::arena` = `Arena::new` (như codegen `Intr::ArenaNew`)
            return Ok(Some(if m != "reset" {
                V::Adt(0, vec![V::Int(0, IntTy::I32)])
            } else {
                V::Unit
            }));
        }
        if key == "$prelude::Arena::alloc"
            && let [_, v] = vals
        {
            // công cụ test (NGOÀI TCB): ô mới trong kho khung 0, sống suốt lần chạy (không mô phỏng `reset`: M6 bảo đảm không còn tham chiếu vào nội dung)
            return Ok(Some(self.leak(v.clone())));
        }
        if !(is("Cell") || is("Mutex") || is("Atomic")) {
            return Ok(None);
        }
        if m == "new" {
            return match vals {
                [v] => Ok(Some(V::Adt(0, vec![v.clone()]))),
                _ => Err(Flow::Bug("new: sai số đối số".to_string())),
            };
        }
        let Some(V::Ref(fr, l, path)) = vals.first() else {
            return Err(Flow::Bug(format!(
                "{key}: người nhận không phải tham chiếu"
            )));
        };
        let mut field = path.clone();
        field.push(Step::Field(0));
        let cur = self.get(*fr, *l, &field)?;
        let int_op = |old: &V, d: &V, sub: bool| -> Result<V, Flow> {
            match (old, d) {
                (V::Int(a, t), V::Int(b, _)) => {
                    Ok(V::Int(wrap(if sub { a - b } else { a + b }, *t), *t))
                }
                _ => Err(Flow::Bug(
                    "fetch_add/sub trên giá trị không nguyên".to_string(),
                )),
            }
        };
        match m {
            "get" | "load" => Ok(Some(cur)),
            "set" | "store" => {
                let v = vals
                    .get(1)
                    .cloned()
                    .ok_or(Flow::Bug("thiếu giá trị".to_string()))?;
                self.set_at(*fr, *l, &field, v)?;
                Ok(Some(V::Unit))
            }
            "swap" => {
                let v = vals
                    .get(1)
                    .cloned()
                    .ok_or(Flow::Bug("thiếu giá trị".to_string()))?;
                self.set_at(*fr, *l, &field, v)?;
                Ok(Some(cur))
            }
            "fetch_add" | "fetch_sub" => {
                let d = vals.get(1).ok_or(Flow::Bug("thiếu giá trị".to_string()))?;
                let nv = int_op(&cur, d, m == "fetch_sub")?;
                self.set_at(*fr, *l, &field, nv)?;
                Ok(Some(cur))
            }
            "compare_exchange" => {
                let (Some(want), Some(newv)) = (vals.get(1), vals.get(2)) else {
                    return Err(Flow::Bug("compare_exchange thiếu đối số".to_string()));
                };
                if &cur == want {
                    self.set_at(*fr, *l, &field, newv.clone())?;
                    Ok(Some(V::Adt(0, vec![cur])))
                } else {
                    Ok(Some(V::Adt(1, vec![cur])))
                }
            }
            "with" => {
                // `Mutex::with(&self, f, a)`: chạy `f(&!inner, a)` tại chỗ (khoá giữ trong lời gọi)
                let (Some(V::Fn(fnode, fgen)), Some(arg)) = (vals.get(1), vals.get(2)) else {
                    return Err(Flow::Bug("with: thiếu hàm hoặc đối số".to_string()));
                };
                let Some(wb) = self.mir.bodies.iter().find(|x| x.node == *fnode) else {
                    return Err(Flow::Bug("with: không có thân MIR của hàm".to_string()));
                };
                let inner = V::Ref(*fr, *l, field);
                let env = self.fn_env(*fnode, fgen.clone());
                match self.run_env(wb, vec![inner, arg.clone()], env) {
                    Outcome::Value(v) => Ok(Some(v)),
                    Outcome::Abort(k) => Err(Flow::Abort(k)),
                    Outcome::Exit(c) => Err(Flow::Exit(c)),
                    Outcome::Bug(b) => Err(Flow::Bug(b)),
                    Outcome::OutOfFuel => Err(Flow::Fuel),
                }
            }
            _ => Ok(None),
        }
    }

    fn operand(&mut self, o: &Operand) -> Result<V, Flow> {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                let (fr, l, path) = self.resolve(p)?;
                self.get(fr, l, &path)
            }
            Operand::Const(c) => Ok(match c {
                Const::Int { bits, ty } => V::Int(from_bits(*bits, *ty), *ty),
                Const::Bool(b) => V::Bool(*b),
                Const::Char(c) => V::Char(*c),
                Const::Str(s) => V::Str(s.clone()),
                Const::Unit => V::Unit,
                Const::FnItem { node, generics, .. } => {
                    V::Fn(*node, generics.iter().map(|g| self.sub_env(g)).collect())
                }
                Const::Float { text, .. } => {
                    let t = text.replace('_', "");
                    let t = t.trim_end_matches("f64");
                    match t.parse::<f64>() {
                        Ok(x) => V::Float(x),
                        Err(_) => return Err(Flow::Bug(format!("literal số thực lạ `{text}`"))),
                    }
                }
                // □ tính một lần rồi sao giá trị, ■ chỉ đọc sau khi khởi tạo thành công.
                Const::Item { node, .. } => {
                    if let Some(&slot) = self.statics.get(node) {
                        return self.get(0, slot, &[]);
                    }
                    if let Some(v) = self.consts.get(node) {
                        return Ok(v.clone());
                    }
                    if self.failed_consts.contains(node) {
                        return Err(Flow::Bug("hằng không có giá trị".to_string()));
                    }
                    let Some(cb) = self
                        .mir
                        .bodies
                        .iter()
                        .find(|x| x.node == *node && x.kind == BodyKind::Const)
                    else {
                        return Err(Flow::Bug(format!(
                            "hằng thiếu thân hoặc biến tĩnh chưa khởi tạo: {node:?}"
                        )));
                    };
                    match self.run_env(cb, Vec::new(), (Vec::new(), Vec::new())) {
                        Outcome::Value(v) => {
                            self.consts.insert(*node, v.clone());
                            v
                        }
                        Outcome::Abort(k) => return Err(Flow::Abort(k)),
                        Outcome::Exit(c) => return Err(Flow::Exit(c)),
                        Outcome::Bug(b) => return Err(Flow::Bug(b)),
                        Outcome::OutOfFuel => return Err(Flow::Fuel),
                    }
                }
            }),
        }
    }

    fn rvalue(&mut self, rv: &Rvalue) -> Result<V, Flow> {
        Ok(match rv {
            Rvalue::Use(o) => self.operand(o)?,
            Rvalue::Repeat(o, n) => {
                let v = self.operand(o)?;
                // V4-38 (ADR §20.1 bước 5): `[v; n]` là nguồn khuếch đại duy nhất của thông dịch (30 byte nguồn ⇒ 2^31 nút ≈ 100 GB) ⇒ trần `n · nút(v)` ≤ 2^21
                // (~100 MB); vượt ⇒ hết giới hạn bộ chạy (`RunEnd::Limit`, exit 71 — như hết nhiên liệu), KHÔNG mã lỗi mới
                if n.checked_mul(nodes(&v))
                    .is_none_or(|total| total > MAX_REPEAT_NODES)
                {
                    return Err(Flow::Fuel);
                }
                V::Array(vec![v; *n as usize])
            }
            Rvalue::Ref(_, _, p) => {
                let (fr, l, path) = self.resolve(p)?;
                V::Ref(fr, l, path)
            }
            Rvalue::Len(p) => {
                let (fr, l, path) = self.resolve(p)?;
                V::Int(self.array_len(fr, l, &path)? as i128, IntTy::Usize)
            }
            Rvalue::Discriminant(p) => {
                let (fr, l, path) = self.resolve(p)?;
                match self.get(fr, l, &path)? {
                    V::Adt(v, _) => V::Int(i128::from(v), IntTy::Usize),
                    other => return Err(Flow::Bug(format!("discriminant {other:?}"))),
                }
            }
            Rvalue::Cast(o, t) => cast(self.operand(o)?, t, false)?,
            Rvalue::CastFits(o, t) => {
                let v = self.operand(o)?;
                V::Bool(cast(v, t, true).is_ok())
            }
            Rvalue::UnaryOp(op, o) => match (op, self.operand(o)?) {
                (UnOp::Not, V::Bool(b)) => V::Bool(!b),
                (UnOp::Neg, V::Int(i, t)) => V::Int(wrap(-i, t), t),
                (UnOp::Neg, V::Float(x)) => V::Float(-x),
                (_, o) => return Err(Flow::Bug(format!("unop trên {o:?}"))),
            },
            Rvalue::BinaryOp(op, a, b) => {
                let (x, y) = (self.operand(a)?, self.operand(b)?);
                // FB-S17a: `&str` là `V::Str`; một `V::Ref` trỏ tới `V::Str` (đầu vào biên của test) so BẰNG NỘI DUNG như `str_op`, không theo cấu trúc `V`
                let (x, y) = if matches!(op, BinOp::Eq | BinOp::Ne) {
                    (self.through_str_ref(x)?, self.through_str_ref(y)?)
                } else {
                    (x, y)
                };
                binop(*op, x, y)?
            }
            Rvalue::CheckedBinaryOp(op, a, b) => match (self.operand(a)?, self.operand(b)?) {
                (V::Int(x, IntTy::U128), V::Int(y, _)) => {
                    // u128 lưu bằng bit trong i128: kiểm tràn phải theo số KHÔNG DẤU (FB-18)
                    let (a, b) = (x as u128, y as u128);
                    let (r, over) = match op {
                        BinOp::Add => a.overflowing_add(b),
                        BinOp::Sub => a.overflowing_sub(b),
                        BinOp::Mul => a.overflowing_mul(b),
                        _ => return Err(Flow::Bug("checked op lạ".to_string())),
                    };
                    V::Tuple(vec![V::Int(r as i128, IntTy::U128), V::Bool(over)])
                }
                (V::Int(x, t), V::Int(y, _)) => {
                    let exact = match op {
                        BinOp::Add => x.checked_add(y),
                        BinOp::Sub => x.checked_sub(y),
                        BinOp::Mul => x.checked_mul(y),
                        _ => return Err(Flow::Bug("checked op lạ".to_string())),
                    };
                    match exact {
                        Some(r) if in_range(r, t) => V::Tuple(vec![V::Int(r, t), V::Bool(false)]),
                        Some(r) => V::Tuple(vec![V::Int(wrap(r, t), t), V::Bool(true)]),
                        None => V::Tuple(vec![V::Int(0, t), V::Bool(true)]),
                    }
                }
                (a, b) => return Err(Flow::Bug(format!("checked trên {a:?} {b:?}"))),
            },
            Rvalue::Aggregate(k, ops) => {
                let mut vs = Vec::new();
                for o in ops {
                    vs.push(self.operand(o)?);
                }
                match k {
                    AggregateKind::Tuple => {
                        if vs.is_empty() {
                            V::Unit
                        } else {
                            V::Tuple(vs)
                        }
                    }
                    AggregateKind::Array(_) => V::Array(vs),
                    AggregateKind::Adt(_, var, _) => V::Adt(*var, vs),
                }
            }
        })
    }
}

/// `u128` lưu bằng bit trong `i128` (giá trị ≥ 2^127 là số âm): mọi phép phụ thuộc dấu phải tính trên `u128` (FB-18).
fn binop_u128(op: BinOp, x: u128, y: u128) -> Result<V, Flow> {
    let int = |r: u128| V::Int(r as i128, IntTy::U128);
    Ok(match op {
        BinOp::Add | BinOp::AddWrap => int(x.wrapping_add(y)),
        BinOp::Sub | BinOp::SubWrap => int(x.wrapping_sub(y)),
        BinOp::Mul | BinOp::MulWrap => int(x.wrapping_mul(y)),
        BinOp::Div | BinOp::Rem if y == 0 => {
            return Err(Flow::Bug("chia/% 0 KHÔNG có assert".to_string()));
        }
        BinOp::Div => int(x / y),
        BinOp::Rem => int(x % y),
        BinOp::AddSat => int(x.saturating_add(y)),
        BinOp::SubSat => int(x.saturating_sub(y)),
        BinOp::MulSat => int(x.saturating_mul(y)),
        BinOp::Eq => V::Bool(x == y),
        BinOp::Ne => V::Bool(x != y),
        BinOp::Lt => V::Bool(x < y),
        BinOp::Le => V::Bool(x <= y),
        BinOp::Gt => V::Bool(x > y),
        BinOp::Ge => V::Bool(x >= y),
        other => return Err(Flow::Bug(format!("phép {other:?} trên u128 chưa cài"))),
    })
}

fn binop(op: BinOp, a: V, b: V) -> Result<V, Flow> {
    if let (V::Int(x, IntTy::U128), V::Int(y, _)) = (&a, &b) {
        return binop_u128(op, *x as u128, *y as u128);
    }
    Ok(match (a, b) {
        (V::Int(x, t), V::Int(y, _)) => match op {
            BinOp::Add => V::Int(wrap(x + y, t), t),
            BinOp::Sub => V::Int(wrap(x - y, t), t),
            BinOp::Mul => V::Int(wrap(x.wrapping_mul(y), t), t),
            BinOp::Div => {
                if y == 0 {
                    return Err(Flow::Bug("chia 0 KHÔNG có assert".to_string()));
                }
                V::Int(wrap(x / y, t), t)
            }
            BinOp::Rem => {
                if y == 0 {
                    return Err(Flow::Bug("% 0 KHÔNG có assert".to_string()));
                }
                V::Int(wrap(x % y, t), t)
            }
            BinOp::AddWrap => V::Int(wrap(x.wrapping_add(y), t), t),
            BinOp::SubWrap => V::Int(wrap(x.wrapping_sub(y), t), t),
            BinOp::MulWrap => V::Int(wrap(x.wrapping_mul(y), t), t),
            BinOp::AddSat | BinOp::SubSat | BinOp::MulSat => {
                let r = match op {
                    BinOp::AddSat => x.saturating_add(y),
                    BinOp::SubSat => x.saturating_sub(y),
                    _ => x.saturating_mul(y),
                };
                let lo = t.min_val();
                let hi = i128::try_from(t.max_val()).unwrap_or(i128::MAX);
                V::Int(r.clamp(lo, hi), t)
            }
            BinOp::Eq => V::Bool(x == y),
            BinOp::Ne => V::Bool(x != y),
            BinOp::Lt => V::Bool(x < y),
            BinOp::Le => V::Bool(x <= y),
            BinOp::Gt => V::Bool(x > y),
            BinOp::Ge => V::Bool(x >= y),
            BinOp::BitAnd => return Err(Flow::Bug("BitAnd trên số".to_string())),
        },
        (V::Float(x), V::Float(y)) => match op {
            BinOp::Add => V::Float(x + y),
            BinOp::Sub => V::Float(x - y),
            BinOp::Mul => V::Float(x * y),
            BinOp::Div => V::Float(x / y),
            BinOp::Lt => V::Bool(x < y),
            BinOp::Le => V::Bool(x <= y),
            BinOp::Gt => V::Bool(x > y),
            BinOp::Ge => V::Bool(x >= y),
            BinOp::Eq => V::Bool(x == y),
            BinOp::Ne => V::Bool(x != y),
            _ => return Err(Flow::Bug(format!("phép {op:?} trên số thực"))),
        },
        (V::Bool(x), V::Bool(y)) => match op {
            BinOp::Eq => V::Bool(x == y),
            BinOp::Ne => V::Bool(x != y),
            BinOp::BitAnd => V::Bool(x && y),
            _ => return Err(Flow::Bug("phép bool lạ".to_string())),
        },
        // `char`: so sánh THỨ TỰ theo mã điểm (FB-8: trước đây rơi vào nhánh dưới ⇒ `Flow::Bug`, trong khi LLVM chạy đúng)
        (V::Char(x), V::Char(y)) => match op {
            BinOp::Eq => V::Bool(x == y),
            BinOp::Ne => V::Bool(x != y),
            BinOp::Lt => V::Bool(x < y),
            BinOp::Le => V::Bool(x <= y),
            BinOp::Gt => V::Bool(x > y),
            BinOp::Ge => V::Bool(x >= y),
            _ => return Err(Flow::Bug(format!("phép {op:?} trên char"))),
        },
        (a, b) => match op {
            BinOp::Eq => V::Bool(a == b),
            BinOp::Ne => V::Bool(a != b),
            _ => return Err(Flow::Bug(format!("binop {op:?} trên {a:?} {b:?}"))),
        },
    })
}

/// `strict`: chỉ thành công nếu không mất thông tin (CastFits).
fn cast(v: V, t: &Ty, strict: bool) -> Result<V, Flow> {
    match (v, t) {
        // số nguyên → f64: chính xác khi |x| ≤ 2^53; `strict` (CastFits) chỉ đúng trong miền đó
        (V::Int(x, src), Ty::Float(gt_types::FloatTy::F64)) => {
            // u128 lưu bằng bit: giá trị ≥ 2^127 nằm trong i128 dưới dạng số âm (FB-18)
            let (mag, neg) = if src == IntTy::U128 {
                (x as u128, false)
            } else {
                (x.unsigned_abs(), x < 0)
            };
            if strict && mag > (1u128 << 53) {
                return Err(Flow::Bug("mất thông tin".to_string()));
            }
            let f = mag as f64;
            Ok(V::Float(if neg { -f } else { f }))
        }
        (V::Float(x), Ty::Float(gt_types::FloatTy::F64)) => Ok(V::Float(x)),
        (V::Int(x, src), Ty::Int(to)) => {
            // `in_range` coi mọi giá trị 128 bit là vừa; u128 ≥ 2^127 (bit âm) chỉ vừa u128, và số âm thật không vừa u128 (FB-18)
            let fits = match (src == IntTy::U128 && x < 0, *to == IntTy::U128) {
                (true, to_u) => to_u,
                (false, true) => x >= 0,
                (false, false) => in_range(x, *to),
            };
            if strict && !fits {
                return Err(Flow::Bug("mất thông tin".to_string()));
            }
            Ok(V::Int(wrap(x, *to), *to))
        }
        (V::Bool(b), Ty::Int(to)) => Ok(V::Int(i128::from(b), *to)),
        (V::Char(c), Ty::Int(to)) => {
            if strict && !in_range(i128::from(c), *to) {
                return Err(Flow::Bug("mất thông tin".to_string()));
            }
            Ok(V::Int(wrap(i128::from(c), *to), *to))
        }
        (V::Int(x, _), Ty::Char) => Ok(V::Char(u32::try_from(x).unwrap_or(0))),
        (v, t) => Err(Flow::Bug(format!("ép {v:?} sang {t:?}"))),
    }
}
