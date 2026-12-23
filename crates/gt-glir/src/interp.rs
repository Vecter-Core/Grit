//! Thông dịch GLIR theo mô hình BYTE (Rust thuần, ĐỘC LẬP với gt-mir/gt-glirgen): oracle ngữ nghĩa cho đường hạ MIR→GLIR (ADR-P2-02; thiết kế cố vấn Opus 2026-11-25).
//! Mỗi slot là một vùng byte có cỡ do `layout` (bố cục GLIR) quyết định; con trỏ là `(vùng, offset)` và mang NGUỒN GỐC (provenance) khi nằm trong bộ nhớ.
//! Hành vi KHÔNG xác định trả `Ub` (KHÔNG phải `Abort`) để một bước hạ quên chốt chặn lộ ra: chia 0, `MIN/-1`, dịch ≥ độ rộng, đọc byte chưa ghi, con trỏ ngoài vùng,
//! đọc con trỏ từ byte không phải mảnh con trỏ nguyên vẹn, gọi hàm ngoài module. Chương trình hạ đúng không bao giờ chạm `Ub`.
//! Hàm `declare` (runtime) CHỈ chạy được khi có MÔ HÌNH tham chiếu ở [`runtime_model_sig`] VÀ khai báo của module trùng chữ ký mô hình; ngoài ra ⇒ `Ub`.
use crate::layout::{field_offset, layout};
use crate::{
    BinOp, CastOp, CmpPred, FBinOp, FCmpPred, FUnOp, Func, Inst, Module, Opd, RmwOp, Term, Ty,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// "Vùng" của con trỏ null (`Opd::Null`): không phải chỉ mục vùng nào ⇒ mọi truy cập/tính địa chỉ khác 0 qua nó là `Ub`.
const NULL_REGION: usize = usize::MAX;
// Ngoài mọi Vec<Byte>. Offset là chỉ số hàm, chỉ icall được giải mã.
const FUNCTION_REGION: usize = usize::MAX - 1;

/// Cỡ tối đa (byte) của MỘT slot mà thông dịch chịu cấp; lớn hơn ⇒ `OutOfFuel` (giới hạn tài nguyên của oracle, không phải phán quyết).
pub const MAX_SLOT_BYTES: u64 = 1 << 22;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// giá trị trả về (mẫu bit đã cắt) hoặc `None` nếu `ret void`
    Value(Option<u128>),
    /// giá trị tổng hợp trả về (struct/mảng) dưới dạng byte (`None` = byte chưa ghi/đệm)
    Agg(Vec<Option<u8>>),
    /// con trỏ trả về (chỉ có nghĩa trong cùng một lần chạy: `(vùng, offset)`)
    Ptr(usize, u64),
    /// giá trị tổng hợp trả về GIỮ NGUỒN GỐC con trỏ (chỉ dùng giữa các hàm trong một lần chạy; ở mức cao nhất đổi thành `Agg` hoặc `Ub`)
    Bytes(Vec<Byte>),
    Abort(String),
    /// `call @gritrt_exit(c)` (ADR-P2-13 D1): thoát có kiểm soát với mã `c` (CHƯA kẹp 255 — bộ so `Obs` kẹp)
    Exit(u32),
    Ub(String),
    OutOfFuel,
    /// chương trình HỢP LỆ nhưng ra ngoài mô hình I/O (ADR-P2-13 §1.4): gọi I/O khi không có bộ cố định, đường dẫn ngoài hộp cát, khoá do luồng tạo giữ…
    /// KHÔNG phải `Ub` (không phải lỗi của bước hạ) và KHÔNG BAO GIỜ là khớp: mọi bộ so phải đếm và in nó.
    Unmodeled(String),
}

/// Đối số của hàm GLIR: số nguyên (mẫu bit) hoặc giá trị tổng hợp dạng byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Int(u128),
    Bytes(Vec<Option<u8>>),
    /// con trỏ tới một vùng mới có nội dung ban đầu `bytes` (để thử hàm nhận `&T`/`&!T`)
    Ref(Vec<Option<u8>>),
    /// con trỏ béo `{ptr, len}` tới vùng mới có nội dung `bytes` và độ dài `len` (phần tử) — để thử hàm nhận `&[T]`/`&str`
    Fat(Vec<Option<u8>>, u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Byte {
    Uninit,
    B(u8),
    /// mảnh `k` (0..8) của con trỏ `(vùng, offset)`
    P(usize, u64, u8),
}

/// NaN CHUẨN HOÁ (quiet, dấu +, payload 0): mẫu bit của MỌI NaN do `fbin`/`funop fsqrt` sinh ra trong thông dịch. Hợp đồng GLIR không bảo đảm mẫu bit
/// NaN của phép tính (LLVM cũng không), nên thông dịch chọn MỘT mẫu cố định ⇒ tất định, không phụ thuộc phần cứng chủ.
pub const CANONICAL_NAN: u64 = 0x7ff8_0000_0000_0000;

#[derive(Clone, Debug)]
enum Val {
    Int(u128),
    /// `f64` (mẫu bit IEEE-754 binary64) — tách khỏi `Int` để dùng nhầm số nguyên/số thực là `Ub`
    F(u64),
    Ptr(usize, u64),
    /// giá trị tổng hợp (struct/mảng) dưới dạng byte, kể cả byte chưa ghi
    Agg(Vec<Byte>),
}

fn mask(w: u32) -> u128 {
    if w >= 128 {
        u128::MAX
    } else {
        (1u128 << w) - 1
    }
}

fn sext(v: u128, w: u32) -> i128 {
    if w >= 128 {
        v as i128
    } else if (v >> (w - 1)) & 1 == 1 {
        (v | !mask(w)) as i128
    } else {
        v as i128
    }
}

struct St<'a> {
    functions: &'a [Func],
    f: &'a Func,
    env: BTreeMap<String, Val>,
    /// tên slot → vùng
    slot: BTreeMap<String, usize>,
    mem: &'a mut Vec<Vec<Byte>>,
    /// tên global → vùng (các vùng `< nro` là CHỈ ĐỌC)
    gl: &'a BTreeMap<String, usize>,
    nro: usize,
    /// vùng CHỈ-ĐỌC tạo động (ADR-P2-13 §3.1: đối số dòng lệnh, nội dung tệp/stdin/biến môi trường): ghi vào ⇒ `Ub`
    ro: &'a RefCell<BTreeSet<usize>>,
    /// vùng slot của các khung đã trả về (FB-G2-04): mọi truy cập/tính địa chỉ qua chúng là `Ub` (con trỏ treo vào ngăn xếp)
    freed: &'a RefCell<BTreeSet<usize>>,
    /// tập con của `freed` chỉ để chọn THÔNG BÁO: slot của khung luồng tạo đang bị cấm trong lúc worker `gritrt_spawn` chạy (ADR-P2-13 D5)
    suspended: &'a RefCell<BTreeSet<usize>>,
    /// tập con của `freed` chỉ để chọn THÔNG BÁO: vùng khác của luồng tạo (không đi qua hộp) bị cấm trong lúc worker chạy (FB-S10b)
    foreign: &'a RefCell<BTreeSet<usize>>,
    /// tập con của `freed` chỉ để chọn THÔNG BÁO: vùng đã đi qua hộp sang worker (FB-S10b) — luồng tạo chạm lại ⇒ `Ub`
    moved: &'a RefCell<BTreeSet<usize>>,
    /// căn lề (byte) BẢO ĐẢM của đầu mỗi vùng (xem `Glob::aligns`)
    aligns: &'a RefCell<BTreeMap<usize, u64>>,
}

impl St<'_> {
    fn opd(&self, o: &Opd) -> Result<Val, String> {
        match o {
            Opd::Val(v) => self
                .env
                .get(v)
                .cloned()
                .ok_or_else(|| format!("%{v} chưa có giá trị")),
            Opd::Slot(s) => Ok(Val::Ptr(*self.slot.get(s).ok_or("slot lạ")?, 0)),
            Opd::Global(g) => Ok(Val::Ptr(*self.gl.get(g).ok_or("global lạ")?, 0)),
            Opd::Null => Ok(Val::Ptr(NULL_REGION, 0)),
            Opd::F64(b) => Ok(Val::F(*b)),
            Opd::Func(f) => {
                let i=self.functions.iter().position(|g|g.name==*f && crate::user_function(g)).ok_or_else(||format!("fn @{f} không hợp lệ (bước đệm chỉ hợp lệ làm đối số 0 của gritrt_spawn)"))?;
                Ok(Val::Ptr(FUNCTION_REGION, i as u64))
            }
            Opd::Int(t, n) => Ok(Val::Int(
                (*n as u128) & mask(t.bits().ok_or("hằng không nguyên")?),
            )),
        }
    }
    fn int(&self, o: &Opd) -> Result<u128, String> {
        match self.opd(o)? {
            Val::Int(v) => Ok(v),
            Val::Ptr(..) | Val::Agg(_) | Val::F(_) => Err("cần số nguyên".into()),
        }
    }
    fn flt(&self, o: &Opd) -> Result<f64, String> {
        match self.opd(o)? {
            Val::F(b) => Ok(f64::from_bits(b)),
            Val::Int(_) | Val::Ptr(..) | Val::Agg(_) => Err("cần f64".into()),
        }
    }
    fn ptr(&self, o: &Opd) -> Result<(usize, u64), String> {
        match self.opd(o)? {
            Val::Ptr(a, off) => Ok((a, off)),
            Val::Int(_) | Val::Agg(_) | Val::F(_) => Err("cần con trỏ".into()),
        }
    }
    fn live(&self, a: usize) -> Result<(), String> {
        if a == FUNCTION_REGION {
            return Err("truy cập bộ nhớ qua địa chỉ hàm".into());
        }
        if a >= self.mem.len() {
            return Err("truy cập qua con trỏ null".into());
        }
        if self.suspended.borrow().contains(&a) {
            return Err(
                "worker chạm ngăn xếp luồng tạo (slot của khung đang sống tại điểm spawn)".into(),
            );
        }
        if self.foreign.borrow().contains(&a) {
            return Err(
                "worker chạm vùng của luồng tạo không chuyển qua hộp (Arena/heap/hộp khác của luồng tạo)".into(),
            );
        }
        if self.moved.borrow().contains(&a) {
            return Err(
                "dùng vùng đã chuyển cho worker qua hộp (với luồng tạo coi như đã giải phóng)"
                    .into(),
            );
        }
        if self.freed.borrow().contains(&a) {
            return Err("dùng vùng đã giải phóng (slot của khung đã trả về hoặc Arena đã reset: con trỏ treo)".into());
        }
        Ok(())
    }
    fn range(&self, a: usize, off: u64, n: u64) -> Result<std::ops::Range<usize>, String> {
        self.live(a)?;
        let len = self.mem[a].len() as u64;
        if off.checked_add(n).is_none_or(|e| e > len) {
            return Err(format!("truy cập [{off}, {off}+{n}) ngoài vùng cỡ {len}"));
        }
        Ok(off as usize..(off + n) as usize)
    }
    /// `load`/`store` kiểu `t` tại `(a, off)` phải căn lề theo `t` (như `align` ABI mà codegen gắn cho load/store LLVM; lệch là UB của LLVM): vùng
    /// bảo đảm căn lề ≥ căn lề của `t` và `off` là bội của nó. Bắt bước hạ cấp vùng với căn lề quá nhỏ (vd `gritrt_arena_alloc(…, align 1)` cho `i32`).
    fn aligned(&self, a: usize, off: u64, t: &Ty) -> Result<(), String> {
        let need = layout(t).align.max(1);
        let Some(have) = self.aligns.borrow().get(&a).copied() else {
            return Err("vùng không rõ căn lề".into());
        };
        if have < need || !off.is_multiple_of(need) {
            return Err(format!(
                "truy cập lệch căn lề: cần {need}, vùng căn {have}, offset {off}"
            ));
        }
        Ok(())
    }
    fn read(&self, a: usize, off: u64, t: &Ty) -> Result<Vec<Byte>, String> {
        let n = layout(t).size;
        let r = self.range(a, off, n)?;
        self.aligned(a, off, t)?;
        Ok(self.mem[a][r].to_vec())
    }
    /// đọc số nguyên kiểu `t` tại `p` (căn lề, trong vùng, byte đã ghi) — dùng cho lệnh nguyên tử
    fn load_int(&self, p: &Opd, t: &Ty) -> Result<u128, String> {
        let (a, off) = self.ptr(p)?;
        let w = t.bits().ok_or("lệnh nguyên tử trên kiểu không nguyên")?;
        decode_int(&self.read(a, off, t)?, w)
    }
    fn store_int(&mut self, p: &Opd, t: &Ty, v: u128) -> Result<(), String> {
        let (a, off) = self.ptr(p)?;
        self.aligned(a, off, t)?;
        self.write(a, off, &int_bytes(v, layout(t).size))
    }
    fn write(&mut self, a: usize, off: u64, bytes: &[Byte]) -> Result<(), String> {
        if a < self.nro || self.ro.borrow().contains(&a) {
            return Err("ghi vào vùng chỉ-đọc (global/vùng cố định của runtime)".into());
        }
        let r = self.range(a, off, bytes.len() as u64)?;
        self.mem[a][r].copy_from_slice(bytes);
        Ok(())
    }
}

fn int_bytes(v: u128, n: u64) -> Vec<Byte> {
    (0..n)
        .map(|i| Byte::B(((v >> (8 * i)) & 0xff) as u8))
        .collect()
}

fn decode_int(bs: &[Byte], w: u32) -> Result<u128, String> {
    let mut v = 0u128;
    for (i, b) in bs.iter().enumerate() {
        match b {
            Byte::B(x) => v |= u128::from(*x) << (8 * i),
            Byte::Uninit => return Err("đọc byte chưa ghi".into()),
            Byte::P(..) => return Err("đọc số nguyên từ mảnh con trỏ".into()),
        }
    }
    Ok(v & mask(w))
}

fn decode_ptr(bs: &[Byte]) -> Result<(usize, u64), String> {
    let mut first = None;
    for (i, b) in bs.iter().enumerate() {
        match b {
            Byte::P(a, off, k) if usize::from(*k) == i && first.is_none_or(|f| f == (*a, *off)) => {
                first = Some((*a, *off))
            }
            Byte::Uninit => return Err("đọc con trỏ từ byte chưa ghi".into()),
            _ => return Err("đọc con trỏ từ byte không phải mảnh con trỏ nguyên vẹn".into()),
        }
    }
    first.ok_or_else(|| "con trỏ rỗng".into())
}

fn binop(op: BinOp, w: u32, a: u128, b: u128) -> Result<u128, String> {
    let m = mask(w);
    let (sa, sb) = (sext(a, w), sext(b, w));
    let min = if w >= 128 {
        i128::MIN
    } else {
        -(1i128 << (w - 1))
    };
    Ok(match op {
        BinOp::Add => a.wrapping_add(b) & m,
        BinOp::Sub => a.wrapping_sub(b) & m,
        BinOp::Mul => a.wrapping_mul(b) & m,
        BinOp::UDiv => {
            if b == 0 {
                return Err("udiv cho 0".into());
            }
            a / b
        }
        BinOp::URem => {
            if b == 0 {
                return Err("urem cho 0".into());
            }
            a % b
        }
        BinOp::SDiv => {
            if sb == 0 || (sa == min && sb == -1) {
                return Err("sdiv: chia 0 hoặc MIN/-1".into());
            }
            (sa / sb) as u128 & m
        }
        BinOp::SRem => {
            if sb == 0 || (sa == min && sb == -1) {
                return Err("srem: chia 0 hoặc MIN%-1".into());
            }
            (sa % sb) as u128 & m
        }
        BinOp::And => a & b,
        BinOp::Or => a | b,
        BinOp::Xor => a ^ b,
        BinOp::Shl | BinOp::LShr | BinOp::AShr => {
            if b >= u128::from(w) {
                return Err("dịch ≥ độ rộng".into());
            }
            let s = b as u32;
            match op {
                BinOp::Shl => (a << s) & m,
                BinOp::LShr => a >> s,
                _ => ((sa >> s) as u128) & m,
            }
        }
    })
}

/// kết quả số thực của một phép tính: NaN ⇒ [`CANONICAL_NAN`]; số khác giữ nguyên (Rust `f64` = IEEE-754 binary64, làm tròn hoà về chẵn)
fn fres(x: f64) -> Val {
    Val::F(if x.is_nan() {
        CANONICAL_NAN
    } else {
        x.to_bits()
    })
}

fn fbinop(op: FBinOp, a: f64, b: f64) -> Val {
    fres(match op {
        FBinOp::Add => a + b,
        FBinOp::Sub => a - b,
        FBinOp::Mul => a * b,
        FBinOp::Div => a / b,
    })
}

fn fcmp(p: FCmpPred, a: f64, b: f64) -> bool {
    let uno = a.is_nan() || b.is_nan();
    match p {
        FCmpPred::Oeq => !uno && a == b,
        FCmpPred::Olt => !uno && a < b,
        FCmpPred::Ole => !uno && a <= b,
        FCmpPred::Ogt => !uno && a > b,
        FCmpPred::Oge => !uno && a >= b,
        FCmpPred::Une => uno || a != b,
        FCmpPred::Uno => uno,
    }
}

/// `fptosi` sang `w` bit: cắt về 0; NaN/±∞/ngoài miền có dấu `w` bit ⇒ `Err` (`Ub`: `poison` ở LLVM)
fn fptosi(x: f64, w: u32) -> Result<u128, String> {
    let t = x.trunc();
    let lim = 2f64.powi(w as i32 - 1);
    if !t.is_finite() || t < -lim || t >= lim {
        return Err(format!("fptosi: {x:e} ngoài miền i{w}"));
    }
    Ok((t as i128 as u128) & mask(w))
}

fn cmp(p: CmpPred, w: u32, a: u128, b: u128) -> bool {
    let (sa, sb) = (sext(a, w), sext(b, w));
    match p {
        CmpPred::Eq => a == b,
        CmpPred::Ne => a != b,
        CmpPred::Ult => a < b,
        CmpPred::Ule => a <= b,
        CmpPred::Ugt => a > b,
        CmpPred::Uge => a >= b,
        CmpPred::Slt => sa < sb,
        CmpPred::Sle => sa <= sb,
        CmpPred::Sgt => sa > sb,
        CmpPred::Sge => sa >= sb,
    }
}

/// Chạy `f` với đối số nguyên `args` (mẫu bit; sẽ được cắt theo kiểu tham số). `fuel` = số lệnh tối đa.
#[must_use]
pub fn run(f: &Func, args: &[u128], fuel: u64) -> Outcome {
    let m = Module {
        globals: Vec::new(),
        statics: Vec::new(),
        decls: Vec::new(),
        funcs: vec![f.clone()],
    };
    run_module(&m, &f.name, args, fuel)
}

/// Như `run` nhưng gọi được hàm khác trong `m` (đệ quy tới độ sâu 128, quá ⇒ `OutOfFuel`; hàm `declare` ngoài module ⇒ `Ub`).
#[must_use]
pub fn run_module(m: &Module, name: &str, args: &[u128], fuel: u64) -> Outcome {
    let a: Vec<Arg> = args.iter().map(|x| Arg::Int(*x)).collect();
    run_module_args(m, name, &a, fuel)
}

/// Như `run_module` với đối số có thể là giá trị tổng hợp (không có `Arg::Ref`).
#[must_use]
pub fn run_module_args(m: &Module, name: &str, args: &[Arg], fuel: u64) -> Outcome {
    run_module_refs(m, name, args, fuel).0
}

/// Như `run_module_args`, thêm: với mỗi `Arg::Ref` (theo thứ tự) trả NỘI DUNG cuối của vùng nó trỏ tới (để so với giá trị sau lời gọi của thông dịch MIR).
#[must_use]
pub fn run_module_refs(
    m: &Module,
    name: &str,
    args: &[Arg],
    fuel: u64,
) -> (Outcome, Vec<Vec<Option<u8>>>) {
    let (o, fin, _) = run_module_stats(m, name, args, fuel);
    (o, fin)
}

/// Số liệu mô hình runtime của một lần chạy (để đối chiếu với thông dịch MIR: `secret_wipes()`, `heap_live()`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// số lần gọi `gritrt_secret_wipe`
    pub secret_wipes: u64,
    /// số khối `gritrt_heap_alloc` chưa `gritrt_heap_free` khi kết thúc
    pub heap_live: usize,
}

/// BỘ CỐ ĐỊNH I/O của một lần chạy (ADR-P2-13 §3.2; CHỈ trong test): đầu vào tất định của mô hình I/O. Thông dịch KHÔNG đọc HĐH thật.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IoFixture {
    /// `argv` (KỂ CẢ `argv[0]`)
    pub argv: Vec<Vec<u8>>,
    /// biến môi trường (tên, giá trị) — mô hình `Cap<Env>::var`
    pub env: Vec<(Vec<u8>, Vec<u8>)>,
    /// nội dung stdin (lần `stdin_read` đầu)
    pub stdin: Vec<u8>,
    /// đường dẫn TUYỆT ĐỐI của hộp cát (= thư mục làm việc của exe)
    pub root: Vec<u8>,
    /// tệp có sẵn trong hộp cát: đường dẫn TUYỆT ĐỐI → nội dung
    pub files: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// Quan sát I/O của mô hình sau một lần chạy: byte stdout/stderr (theo thứ tự ghi) và tệp đã ghi (đường dẫn tuyệt đối → nội dung).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IoLog {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub written: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// Trạng thái động của mô hình I/O trong một lần chạy.
#[derive(Default)]
struct IoState {
    log: IoLog,
    /// chỉ số đối số → vùng chỉ-đọc chứa nó (tạo MỘT lần mỗi chỉ số, như `cmdline()` tĩnh của runtime)
    arg_regions: BTreeMap<u64, usize>,
    /// BẢNG tay cầm chung của `stdin_read`/`fs_read`/`fs_open`/`env_var` (đẩy theo thứ tự gọi): tay cầm → vùng chỉ-đọc chứa nội dung (tạo lúc đẩy)
    files: Vec<usize>,
    /// tên biến môi trường → tay cầm đã trao (`env_var` lặp cùng tên cùng giá trị ⇒ cùng tay cầm, V3-39)
    env_handles: BTreeMap<Vec<u8>, usize>,
    /// `stdin_read` đã đẩy stdin của bộ cố định (các lần sau đẩy tệp rỗng)
    stdin_taken: bool,
}

/// Kết quả phân giải một đường dẫn trong hộp cát của mô hình (ADR-P2-13 §3.2).
enum Resolved {
    File(Vec<u8>),
    NotFound,
    Dir,
    /// ngoài mô hình (không đoán hành vi HĐH)
    Unmodeled(&'static str),
}

/// Phân giải `path` trong hộp cát `io.root` (+ tệp đã ghi `written`): tương đối ⇒ `root/path` (riêng "." = `root`); thành phần rỗng/`.`/`..` ⇒ `Unmodeled`;
/// `root` hoặc tiền tố thư mục của một tệp ⇒ thư mục; khớp tệp ⇒ tệp; dưới `root` mà không khớp ⇒ không có; thành phần là TỆP (ENOTDIR) hoặc ngoài `root` ⇒ `Unmodeled`.
fn resolve_path(io: &IoFixture, written: &BTreeMap<Vec<u8>, Vec<u8>>, path: &[u8]) -> Resolved {
    match abs_path(io, path) {
        Ok(full) => resolve_full(io, written, &full),
        Err(why) => Resolved::Unmodeled(why),
    }
}

/// Đường dẫn TUYỆT ĐỐI chuẩn hoá của `path` trong hộp cát (tương đối ⇒ `root/path`; riêng "." = `root`); rỗng/NUL/thành phần rỗng/`.`/`..` ⇒ ngoài mô hình.
fn abs_path(io: &IoFixture, path: &[u8]) -> Result<Vec<u8>, &'static str> {
    if path.is_empty() {
        return Err("đường dẫn rỗng");
    }
    if path.contains(&0) {
        return Err("đường dẫn có NUL");
    }
    // `root` phải TUYỆT ĐỐI (doc `IoFixture::root`); rỗng/tương đối ⇒ không đoán (V4-29: `abs[1..]` panic, ghi giả thành công trên root rỗng)
    if io.root.first() != Some(&b'/') {
        return Err("hộp cát không có thư mục gốc tuyệt đối");
    }
    let abs: Vec<u8> = if path == b"." {
        io.root.clone()
    } else if path[0] == b'/' {
        path.to_vec()
    } else {
        let mut v = io.root.clone();
        v.push(b'/');
        v.extend_from_slice(path);
        v
    };
    let comps: Vec<&[u8]> = abs[1..].split(|c| *c == b'/').collect();
    if comps
        .iter()
        .any(|c| c.is_empty() || *c == b"." || *c == b"..")
    {
        return Err("thành phần đường dẫn rỗng/`.`/`..`");
    }
    let mut full = Vec::new();
    for c in &comps {
        full.push(b'/');
        full.extend_from_slice(c);
    }
    Ok(full)
}

fn resolve_full(io: &IoFixture, written: &BTreeMap<Vec<u8>, Vec<u8>>, full: &[u8]) -> Resolved {
    let file_of = |p: &[u8]| written.get(p).or_else(|| io.files.get(p));
    if full == io.root {
        return Resolved::Dir;
    }
    if let Some(c) = file_of(full) {
        return Resolved::File(c.clone());
    }
    let mut under = io.root.clone();
    under.push(b'/');
    if !full.starts_with(&under) {
        return Resolved::Unmodeled("đường dẫn ngoài hộp cát");
    }
    if is_dir_prefix(io, written, full) {
        return Resolved::Dir;
    }
    // một tiền tố thực sự là TỆP ⇒ ENOTDIR của HĐH (mã lỗi riêng) — không đoán
    for (i, _) in full.iter().enumerate().skip(under.len()) {
        if full[i] == b'/' && file_of(&full[..i]).is_some() {
            return Resolved::Unmodeled("thành phần của đường dẫn là tệp");
        }
    }
    Resolved::NotFound
}

/// `full` là tiền tố thư mục (ngầm định) của một tệp của bộ cố định / đã ghi?
fn is_dir_prefix(io: &IoFixture, written: &BTreeMap<Vec<u8>, Vec<u8>>, full: &[u8]) -> bool {
    let mut dir_prefix = full.to_vec();
    dir_prefix.push(b'/');
    io.files
        .keys()
        .chain(written.keys())
        .any(|k| k.starts_with(&dir_prefix))
}

/// Như `run_module_refs`, thêm [`Stats`].
#[must_use]
pub fn run_module_stats(
    m: &Module,
    name: &str,
    args: &[Arg],
    fuel: u64,
) -> (Outcome, Vec<Vec<Option<u8>>>, Stats) {
    let (o, fin, st, _) = run_module_full(m, name, args, fuel, None);
    (o, fin, st)
}

/// Chạy `name` (không đối số) với MÔ HÌNH I/O theo bộ cố định `io` (ADR-P2-13 D2). Gọi hàm I/O khi KHÔNG có bộ cố định (các hàm `run_module*` khác) ⇒
/// `Outcome::Unmodeled`.
#[must_use]
pub fn run_module_io(
    m: &Module,
    name: &str,
    args: &[u128],
    fuel: u64,
    io: &IoFixture,
) -> (Outcome, Stats, IoLog) {
    let a: Vec<Arg> = args.iter().map(|x| Arg::Int(*x)).collect();
    let (o, _, st, log) = run_module_full(m, name, &a, fuel, Some(io));
    (o, st, log)
}

fn run_module_full(
    m: &Module,
    name: &str,
    args: &[Arg],
    mut fuel: u64,
    io: Option<&IoFixture>,
) -> (Outcome, Vec<Vec<Option<u8>>>, Stats, IoLog) {
    let Some(f) = m.funcs.iter().find(|f| f.name == name) else {
        return (
            Outcome::Ub(format!("không có hàm @{name}")),
            Vec::new(),
            Stats::default(),
            IoLog::default(),
        );
    };
    let mut mem: Vec<Vec<Byte>> = Vec::new();
    // các global chiếm các vùng đầu (chỉ đọc)
    let mut gl: BTreeMap<String, usize> = BTreeMap::new();
    // căn lề bảo đảm của đầu từng vùng: global 1 (chuỗi byte), vùng đối số do người gọi cấp 16 (căn lề tối đa của bố cục GLIR)
    let mut aligns: BTreeMap<usize, u64> = BTreeMap::new();
    for g in &m.globals {
        gl.insert(g.name.clone(), mem.len());
        aligns.insert(mem.len(), 1);
        mem.push(g.bytes.iter().map(|b| Byte::B(*b)).collect());
    }
    let nro = mem.len();
    // static ghi được (ADR-P2-02 Q8): vùng CHƯA GHI (đọc trước khởi tạo ⇒ `Ub`, không phải 0), căn lề theo kiểu, sau các vùng chỉ-đọc
    for st in &m.statics {
        let l = layout(&st.ty);
        if l.size > MAX_SLOT_BYTES {
            return (
                Outcome::OutOfFuel,
                Vec::new(),
                Stats::default(),
                IoLog::default(),
            );
        }
        gl.insert(st.name.clone(), mem.len());
        aligns.insert(mem.len(), l.align.max(1));
        mem.push(vec![Byte::Uninit; l.size as usize]);
    }
    let shared_end = mem.len();
    let mut refs: Vec<usize> = Vec::new();
    let vals: Vec<Val> = args
        .iter()
        .map(|a| match a {
            Arg::Int(x) => Val::Int(*x),
            Arg::Bytes(bs) => {
                Val::Agg(bs.iter().map(|b| b.map_or(Byte::Uninit, Byte::B)).collect())
            }
            Arg::Fat(bs, len) => {
                mem.push(bs.iter().map(|b| b.map_or(Byte::Uninit, Byte::B)).collect());
                let a = mem.len() - 1;
                refs.push(a);
                aligns.insert(a, 16);
                let mut fat: Vec<Byte> = (0..8u8).map(|k| Byte::P(a, 0, k)).collect();
                fat.extend(int_bytes(u128::from(*len), 8));
                Val::Agg(fat)
            }
            Arg::Ref(bs) => {
                mem.push(bs.iter().map(|b| b.map_or(Byte::Uninit, Byte::B)).collect());
                refs.push(mem.len() - 1);
                aligns.insert(mem.len() - 1, 16);
                Val::Ptr(mem.len() - 1, 0)
            }
        })
        .collect();
    let funcs = m.funcs.iter().map(|g| (g.name.as_str(), g)).collect();
    let decls = m
        .decls
        .iter()
        .map(|d| (d.name.as_str(), (d.params.clone(), d.ret.clone())))
        .collect();
    let glob = Glob {
        functions: &m.funcs,
        gl,
        nro,
        shared_end,
        funcs,
        decls,
        freed: RefCell::new(BTreeSet::new()),
        arenas: RefCell::new(Vec::new()),
        heap: RefCell::new(BTreeMap::new()),
        wipes: RefCell::new(0),
        aligns: RefCell::new(aligns),
        ro: RefCell::new(BTreeSet::new()),
        io,
        iost: RefCell::new(IoState::default()),
        boxes: RefCell::new(BTreeMap::new()),
        // vùng `Arg::Ref`/`Arg::Fat` là ngăn xếp của NGƯỜI GỌI hàm vào (FB-S10a): một "khung" đáy luôn sống, bị cấm như slot khi worker chạy
        frames: RefCell::new(refs.iter().map(|r| (*r, r + 1)).collect()),
        suspended: RefCell::new(BTreeSet::new()),
        foreign: RefCell::new(BTreeSet::new()),
        moved: RefCell::new(BTreeSet::new()),
        level: std::cell::Cell::new(0),
        holders: RefCell::new(BTreeMap::new()),
    };
    // khởi tạo static MỘT lần, theo thứ tự, TRƯỚC hàm được gọi (như `gt_entry` gọi hàm khởi tạo trước `main`); thất bại ⇒ kết quả của lần chạy
    let mut out = match init_statics(m, &mut fuel, &mut mem, &glob) {
        Ok(()) => exec(f, &vals, &mut fuel, 0, &mut mem, &glob),
        Err(o) => o,
    };
    if let Outcome::Ptr(a, _) = out
        && glob.freed.borrow().contains(&a)
    {
        out = Outcome::Ub("trả về con trỏ tới slot của khung đã trả về".into());
    }
    if let Outcome::Bytes(bs) = out {
        out = if bs.iter().any(|b| matches!(b, Byte::P(..))) {
            Outcome::Ub("trả về giá trị chứa con trỏ ở mức cao nhất".into())
        } else {
            Outcome::Agg(
                bs.iter()
                    .map(|b| if let Byte::B(x) = b { Some(*x) } else { None })
                    .collect(),
            )
        };
    }
    let fin = refs
        .iter()
        .map(|i| {
            mem[*i]
                .iter()
                .map(|b| match b {
                    Byte::B(x) => Some(*x),
                    _ => None,
                })
                .collect()
        })
        .collect();
    let stats = Stats {
        secret_wipes: *glob.wipes.borrow(),
        heap_live: glob.heap.borrow().len(),
    };
    let log = std::mem::take(&mut glob.iost.borrow_mut().log);
    (out, fin, stats, log)
}

/// Chạy hàm khởi tạo của từng static theo thứ tự `m.statics` và ghi giá trị trả vào vùng của static.
fn init_statics(
    m: &Module,
    fuel: &mut u64,
    mem: &mut Vec<Vec<Byte>>,
    glob: &Glob<'_>,
) -> Result<(), Outcome> {
    for st in &m.statics {
        let Some(f) = glob.funcs.get(st.init.as_str()).copied() else {
            return Err(Outcome::Ub(format!(
                "static @{}: không có hàm khởi tạo",
                st.name
            )));
        };
        if !f.params.is_empty() || f.ret != st.ty {
            return Err(Outcome::Ub(format!(
                "static @{}: hàm khởi tạo sai chữ ký",
                st.name
            )));
        }
        let size = layout(&st.ty).size;
        let bytes: Vec<Byte> = match exec(f, &[], fuel, 0, mem, glob) {
            Outcome::Value(Some(v)) if st.ty.is_int() || st.ty == Ty::F64 => int_bytes(v, size),
            Outcome::Ptr(a, o) if st.ty == Ty::Ptr => (0..8u8).map(|k| Byte::P(a, o, k)).collect(),
            Outcome::Bytes(bs) if bs.len() as u64 == size => bs,
            Outcome::Agg(bs) if bs.len() as u64 == size => {
                bs.iter().map(|b| b.map_or(Byte::Uninit, Byte::B)).collect()
            }
            o @ (Outcome::Abort(_)
            | Outcome::Exit(_)
            | Outcome::Ub(_)
            | Outcome::OutOfFuel
            | Outcome::Unmodeled(_)) => {
                return Err(o);
            }
            other => {
                return Err(Outcome::Ub(format!(
                    "static @{}: giá trị khởi tạo không khớp kiểu ({other:?})",
                    st.name
                )));
            }
        };
        let a = glob.gl[&st.name];
        mem[a] = bytes;
    }
    Ok(())
}

/// Môi trường chung của một lần chạy: tên global → vùng và số vùng chỉ-đọc đứng đầu.
struct Glob<'m> {
    functions: &'m [Func],
    gl: BTreeMap<String, usize>,
    nro: usize,
    /// các vùng `< shared_end` là global + static: CHIA SẺ giữa các luồng (không bao giờ bị cấm/chuyển bởi `gritrt_spawn`)
    shared_end: usize,
    /// chỉ mục tên hàm → hàm (tra callee không tuyến tính theo số hàm của module)
    funcs: BTreeMap<&'m str, &'m Func>,
    /// `declare` của module: tên → (kiểu tham số, kiểu trả)
    decls: BTreeMap<&'m str, (Vec<Ty>, Ty)>,
    freed: RefCell<BTreeSet<usize>>,
    /// mô hình Arena của runtime: tay cầm (chỉ số, như `gritrt_arena_new`) → các vùng đã cấp từ nó (chưa `reset`)
    arenas: RefCell<Vec<Vec<usize>>>,
    /// mô hình heap của runtime (`gritrt_heap_alloc`): vùng của khối còn sống → (cỡ, căn lề) khi cấp
    heap: RefCell<BTreeMap<usize, (u128, u128)>>,
    /// số lần `gritrt_secret_wipe`
    wipes: RefCell<u64>,
    /// vùng → căn lề BẢO ĐẢM của đầu vùng (slot: căn lề kiểu; global: 1; `gritrt_arena_alloc`/`gritrt_heap_alloc`: căn lề yêu cầu; vùng đối số: 16)
    aligns: RefCell<BTreeMap<usize, u64>>,
    /// vùng CHỈ-ĐỌC tạo động (xem `St::ro`)
    ro: RefCell<BTreeSet<usize>>,
    /// bộ cố định I/O của lần chạy (`None` ⇒ mọi lời gọi I/O là `Unmodeled`)
    io: Option<&'m IoFixture>,
    iost: RefCell<IoState>,
    /// mô hình `gritrt_alloc` (ADR-P2-13 §4.1): vùng của hộp → ĐÃ TRAO cho `gritrt_spawn` chưa
    boxes: RefCell<BTreeMap<usize, bool>>,
    /// vùng slot `[đầu, cuối)` của các khung đang sống (ngăn xếp lời gọi), dùng để cấm worker chạm ngăn xếp của luồng tạo
    frames: RefCell<Vec<(usize, usize)>>,
    /// vùng slot của luồng tạo đang bị cấm (tập con của `freed`, xem `St::suspended`)
    suspended: RefCell<BTreeSet<usize>>,
    /// vùng khác của luồng tạo đang bị cấm (tập con của `freed`, xem `St::foreign`)
    foreign: RefCell<BTreeSet<usize>>,
    /// vùng đã chuyển cho worker qua hộp (tập con của `freed`, xem `St::moved`)
    moved: RefCell<BTreeSet<usize>>,
    /// mức spawn hiện tại (0 = `main`, +1 mỗi `gritrt_spawn` đang chạy háo hức)
    level: std::cell::Cell<u32>,
    /// ô khoá `(vùng, offset)` đang giữ → mức spawn của người giữ
    holders: RefCell<BTreeMap<(usize, u64), u32>>,
}

impl Glob<'_> {
    /// vùng `a` chỉ-đọc? (global hoặc vùng cố định tạo động)
    fn is_ro(&self, a: usize) -> bool {
        a < self.nro || self.ro.borrow().contains(&a)
    }
}

/// Chữ ký (tham số, trả về) của các hàm runtime CÓ mô hình tham chiếu trong thông dịch — đúng chữ ký codegen LLVM phát cho `gritrt_*` cùng tên
/// (`runtime/gt-rt`). Hàm `declare` không có ở đây ⇒ gọi tới là `Ub`.
#[must_use]
pub fn runtime_model_sig(name: &str) -> Option<(Vec<Ty>, Ty)> {
    Some(match name {
        "gritrt_arena_new" => (Vec::new(), Ty::I32),
        "gritrt_arena_alloc" => (vec![Ty::I32, Ty::I64, Ty::I64], Ty::Ptr),
        "gritrt_arena_reset" => (vec![Ty::I32], Ty::Void),
        "gritrt_utf8_valid" => (vec![Ty::Ptr, Ty::I64], Ty::I32),
        // ADR-P2-13 §13.2 S17: `&str ==` (FB-C13) — mô hình thuần, không I/O
        "gritrt_bytes_eq" => (vec![Ty::Ptr, Ty::I64, Ty::Ptr, Ty::I64], Ty::I32),
        "gritrt_heap_alloc" => (vec![Ty::I64, Ty::I64], Ty::Ptr),
        "gritrt_heap_free" => (vec![Ty::Ptr, Ty::I64, Ty::I64], Ty::Void),
        "gritrt_secret_wipe" => (vec![Ty::Ptr, Ty::I64], Ty::Void),
        "gritrt_mutex_lock" | "gritrt_mutex_unlock" => (vec![Ty::Ptr], Ty::Void),
        "gritrt_exit" => (vec![Ty::I32], Ty::Void),
        // ADR-P2-13 §4.1 (D4/D5): hộp riêng + spawn háo hức (`gritrt_spawn` được `spawn_call` xử lý vì cần nhiên liệu/độ sâu)
        "gritrt_alloc" => (vec![Ty::I64], Ty::Ptr),
        "gritrt_spawn" => (vec![Ty::Ptr, Ty::Ptr], Ty::Void),
        // ADR-P2-13 §3.1 đợt W1 (ra + đối số dòng lệnh)
        "gritrt_write_str" | "gritrt_ewrite_str" => (vec![Ty::Ptr, Ty::I64], Ty::Void),
        "gritrt_write_u64" | "gritrt_ewrite_u64" => (vec![Ty::I64], Ty::Void),
        "gritrt_arg_count" => (Vec::new(), Ty::I64),
        "gritrt_arg_ptr" => (vec![Ty::I64], Ty::Ptr),
        "gritrt_arg_len" => (vec![Ty::I64], Ty::I64),
        // đợt W2 (vào): stdin, tệp chỉ-đọc, biến môi trường; một BẢNG tay cầm chung (như `files()` của runtime)
        "gritrt_stdin_read" => (Vec::new(), Ty::I32),
        "gritrt_fs_read" | "gritrt_fs_open" | "gritrt_env_var" => (vec![Ty::Ptr, Ty::I64], Ty::I32),
        "gritrt_file_len" => (vec![Ty::I32], Ty::I64),
        "gritrt_file_ptr" => (vec![Ty::I32], Ty::Ptr),
        // đợt W3 (ghi tệp trong hộp cát)
        "gritrt_fs_write" => (vec![Ty::Ptr, Ty::I64, Ty::Ptr, Ty::I64], Ty::I32),
        _ => return None,
    })
}

/// `n` byte tại `(a, off)` như runtime đọc `ffi_bytes`: `n = 0` ⇒ rỗng, KHÔNG đọc con trỏ (kể cả null); ngược lại vùng phải sống, trong biên và mọi
/// byte đã ghi (`Byte::B`) — byte chưa ghi/mảnh con trỏ/ngoài vùng/null/vùng đã giải phóng ⇒ `Err` (thành `Ub` ở nơi gọi).
fn region_bytes(
    mem: &[Vec<Byte>],
    glob: &Glob<'_>,
    a: usize,
    off: u64,
    n: u128,
) -> Result<Vec<u8>, String> {
    if n == 0 {
        return Ok(Vec::new());
    }
    if a >= mem.len() || glob.freed.borrow().contains(&a) {
        return Err("đọc qua con trỏ null/treo".into());
    }
    let end = u64::try_from(n).ok().and_then(|n| off.checked_add(n));
    let Some(bs) = end.and_then(|e| mem[a].get(off as usize..e as usize)) else {
        return Err("đọc ngoài vùng".into());
    };
    bs.iter()
        .map(|b| match b {
            Byte::B(x) => Ok(*x),
            _ => Err("đọc byte chưa ghi/mảnh con trỏ".to_string()),
        })
        .collect()
}

/// Tạo một vùng CHỈ-ĐỌC (căn lề 1) chứa `bytes` và trả chỉ số của nó (ghi vào đó ⇒ `Ub`).
fn new_ro_region(mem: &mut Vec<Vec<Byte>>, glob: &Glob<'_>, bytes: &[u8]) -> usize {
    mem.push(bytes.iter().map(|b| Byte::B(*b)).collect());
    let a = mem.len() - 1;
    glob.ro.borrow_mut().insert(a);
    glob.aligns.borrow_mut().insert(a, 1);
    a
}

/// MÔ HÌNH I/O tất định (ADR-P2-13 D2, §3.1), viết ĐỘC LẬP với `runtime/gt-rt` theo cột "ngữ nghĩa" của `docs/TCB_INTRINSICS.md`. `None` = không phải
/// hàm I/O. Không có bộ cố định ⇒ `Unmodeled`. Chữ ký đã được `runtime_call` kiểm trước khi tới đây.
fn io_call(
    name: &str,
    vals: &[Val],
    mem: &mut Vec<Vec<Byte>>,
    glob: &Glob<'_>,
) -> Option<Result<Option<Val>, Outcome>> {
    let ub = |m: &str| Outcome::Ub(format!("@{name}: {m}"));
    if !matches!(
        name,
        "gritrt_write_str"
            | "gritrt_ewrite_str"
            | "gritrt_write_u64"
            | "gritrt_ewrite_u64"
            | "gritrt_arg_count"
            | "gritrt_arg_ptr"
            | "gritrt_arg_len"
            | "gritrt_stdin_read"
            | "gritrt_fs_read"
            | "gritrt_fs_open"
            | "gritrt_file_len"
            | "gritrt_file_ptr"
            | "gritrt_env_var"
            | "gritrt_fs_write"
    ) {
        return None;
    }
    let Some(io) = glob.io else {
        return Some(Err(Outcome::Unmodeled(format!(
            "@{name}: I/O không có bộ cố định"
        ))));
    };
    Some((|| match (name, vals) {
        // `gritrt_write_str(p, n)`/`gritrt_ewrite_str`: nối `n` byte vào stdout/stderr (runtime ghi rồi xả mỗi lần)
        ("gritrt_write_str" | "gritrt_ewrite_str", [Val::Ptr(a, off), Val::Int(n)]) => {
            let bytes = region_bytes(mem, glob, *a, *off, *n).map_err(|e| ub(&e))?;
            let mut st = glob.iost.borrow_mut();
            if name == "gritrt_write_str" {
                st.log.stdout.extend_from_slice(&bytes);
            } else {
                st.log.stderr.extend_from_slice(&bytes);
            }
            Ok(None)
        }
        // `gritrt_write_u64(n)`/`gritrt_ewrite_u64`: thập phân ASCII của số KHÔNG DẤU
        ("gritrt_write_u64" | "gritrt_ewrite_u64", [Val::Int(n)]) => {
            let text = (*n & u128::from(u64::MAX)).to_string();
            let mut st = glob.iost.borrow_mut();
            if name == "gritrt_write_u64" {
                st.log.stdout.extend_from_slice(text.as_bytes());
            } else {
                st.log.stderr.extend_from_slice(text.as_bytes());
            }
            Ok(None)
        }
        // `gritrt_arg_count()` = `argv.len()` (KỂ CẢ `argv[0]`)
        ("gritrt_arg_count", []) => Ok(Some(Val::Int(io.argv.len() as u128))),
        // `gritrt_arg_ptr(i)`/`gritrt_arg_len(i)`: `i < len` ⇒ vùng CHỈ-ĐỌC chứa `argv[i]` (tạo MỘT lần mỗi `i`) / độ dài; `i ≥ len` ⇒ abort `arg_out_of_range`
        ("gritrt_arg_ptr" | "gritrt_arg_len", [Val::Int(i)]) => {
            let Some(arg) = u64::try_from(*i)
                .ok()
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|k| io.argv.get(k))
            else {
                return Err(Outcome::Abort("arg_out_of_range".into()));
            };
            if name == "gritrt_arg_len" {
                return Ok(Some(Val::Int(arg.len() as u128)));
            }
            let i = *i as u64;
            let known = glob.iost.borrow().arg_regions.get(&i).copied();
            let region = match known {
                Some(r) => r,
                None => {
                    let r = new_ro_region(mem, glob, arg);
                    glob.iost.borrow_mut().arg_regions.insert(i, r);
                    r
                }
            };
            Ok(Some(Val::Ptr(region, 0)))
        }
        // `gritrt_stdin_read()`: lần 1 đẩy stdin của bộ cố định vào BẢNG tệp, các lần sau đẩy tệp rỗng (EOF); trả tay cầm
        ("gritrt_stdin_read", []) => {
            let first = !std::mem::replace(&mut glob.iost.borrow_mut().stdin_taken, true);
            let content: &[u8] = if first { &io.stdin } else { &[] };
            Ok(Some(Val::Int(push_file(mem, glob, content) as u128)))
        }
        // `gritrt_fs_read(p, n)`/`gritrt_fs_open(p, n)`: đẩy nội dung tệp vào bảng, trả tay cầm. `fs_read` abort `io_error` khi đường dẫn không UTF-8/không có/thư mục;
        // `fs_open` trả −3 (không UTF-8), −1 (không có), −4 (thư mục — `read_file_checked` từ chối không-phải-tệp-thường ⇒ `Other`). Ngoài mô hình ⇒ `Unmodeled`.
        ("gritrt_fs_read" | "gritrt_fs_open", [Val::Ptr(a, off), Val::Int(n)]) => {
            let bytes = region_bytes(mem, glob, *a, *off, *n).map_err(|e| ub(&e))?;
            let reading = name == "gritrt_fs_read";
            let fail = |code: i32| {
                if reading {
                    Err(Outcome::Abort("io_error".into()))
                } else {
                    Ok(Some(Val::Int(u128::from(code as u32))))
                }
            };
            if std::str::from_utf8(&bytes).is_err() {
                return fail(-3);
            }
            let found = {
                let st = glob.iost.borrow();
                resolve_path(io, &st.log.written, &bytes)
            };
            match found {
                Resolved::File(c) => Ok(Some(Val::Int(push_file(mem, glob, &c) as u128))),
                Resolved::NotFound => fail(-1),
                Resolved::Dir => fail(-4),
                Resolved::Unmodeled(why) => Err(Outcome::Unmodeled(format!("@{name}: {why}"))),
            }
        }
        // `gritrt_fs_write(p, n, d, dn)` (đợt W3): đường dẫn không UTF-8 ⇒ −3 (KHÔNG đọc `d`, như runtime); trong hộp cát: tệp có ⇒ thay thế, không có mà thư mục cha có
        // (`root` hoặc thư mục ngầm định) ⇒ tạo, thư mục cha không có ⇒ −1, đích là thư mục ⇒ −4 (`EISDIR` ⇒ `Other`); thành công ⇒ 0 và `written[path] = data`.
        // Ngoài hộp cát / `..` / thành phần là tệp ⇒ `Unmodeled` (không ghi gì). Mã −2 (quyền) không mô hình hoá.
        (
            "gritrt_fs_write",
            [
                Val::Ptr(a, off),
                Val::Int(n),
                Val::Ptr(d, doff),
                Val::Int(dn),
            ],
        ) => {
            let pbytes = region_bytes(mem, glob, *a, *off, *n).map_err(|e| ub(&e))?;
            if std::str::from_utf8(&pbytes).is_err() {
                return Ok(Some(Val::Int(u128::from(-3i32 as u32))));
            }
            let data = region_bytes(mem, glob, *d, *doff, *dn).map_err(|e| ub(&e))?;
            let full = abs_path(io, &pbytes)
                .map_err(|why| Outcome::Unmodeled(format!("@{name}: {why}")))?;
            let mut st = glob.iost.borrow_mut();
            let status = match resolve_full(io, &st.log.written, &full) {
                Resolved::File(_) => 0i32,
                Resolved::Dir => -4,
                Resolved::Unmodeled(why) => {
                    return Err(Outcome::Unmodeled(format!("@{name}: {why}")));
                }
                Resolved::NotFound => {
                    let parent = &full[..full.iter().rposition(|c| *c == b'/').unwrap_or(0)];
                    if parent == io.root.as_slice() || is_dir_prefix(io, &st.log.written, parent) {
                        0
                    } else {
                        -1
                    }
                }
            };
            if status == 0 {
                st.log.written.insert(full, data);
            }
            Ok(Some(Val::Int(u128::from(status as u32))))
        }
        // `gritrt_file_len(h)`/`gritrt_file_ptr(h)`: tay cầm hợp lệ ⇒ độ dài / vùng chỉ-đọc của nội dung (MỘT vùng mỗi tay cầm); tay cầm lạ ⇒ abort `io_error`
        ("gritrt_file_len" | "gritrt_file_ptr", [Val::Int(h)]) => {
            let region = usize::try_from(*h)
                .ok()
                .and_then(|k| glob.iost.borrow().files.get(k).copied());
            let Some(region) = region else {
                return Err(Outcome::Abort("io_error".into()));
            };
            if name == "gritrt_file_len" {
                Ok(Some(Val::Int(mem[region].len() as u128)))
            } else {
                Ok(Some(Val::Ptr(region, 0)))
            }
        }
        // `gritrt_env_var(p, n)`: tên không UTF-8/rỗng/có `=`/NUL hoặc không có trong bộ cố định ⇒ −1; có ⇒ tay cầm trong CÙNG bảng (giá trị chuyển lossy như
        // `to_string_lossy`), nhớ theo tên: gọi lặp cùng tên cùng giá trị ⇒ cùng tay cầm
        ("gritrt_env_var", [Val::Ptr(a, off), Val::Int(n)]) => {
            let absent = Ok(Some(Val::Int(u128::from(-1i32 as u32))));
            let bytes = region_bytes(mem, glob, *a, *off, *n).map_err(|e| ub(&e))?;
            if std::str::from_utf8(&bytes).is_err()
                || bytes.is_empty()
                || bytes.contains(&b'=')
                || bytes.contains(&0)
            {
                return absent;
            }
            let Some((_, value)) = io.env.iter().rev().find(|(k, _)| *k == bytes) else {
                return absent;
            };
            let s = String::from_utf8_lossy(value).into_owned().into_bytes();
            let cached = glob.iost.borrow().env_handles.get(&bytes).copied();
            if let Some(h) = cached {
                let region = glob.iost.borrow().files[h];
                if mem[region]
                    .iter()
                    .map(|b| match b {
                        Byte::B(x) => Some(*x),
                        _ => None,
                    })
                    .eq(s.iter().map(|x| Some(*x)))
                {
                    return Ok(Some(Val::Int(h as u128)));
                }
            }
            let h = push_file(mem, glob, &s);
            glob.iost.borrow_mut().env_handles.insert(bytes, h);
            Ok(Some(Val::Int(h as u128)))
        }
        _ => Err(ub("đối số sai dạng")),
    })())
}

/// Đẩy `content` vào BẢNG tay cầm (một vùng chỉ-đọc, tạo lúc đẩy; tệp rỗng ⇒ vùng 0 byte, con trỏ vẫn hợp lệ) và trả tay cầm mới.
fn push_file(mem: &mut Vec<Vec<Byte>>, glob: &Glob<'_>, content: &[u8]) -> usize {
    let region = new_ro_region(mem, glob, content);
    let mut st = glob.iost.borrow_mut();
    st.files.push(region);
    st.files.len() - 1
}

/// Mô hình tham chiếu của một hàm runtime (bộ nhớ Arena KHÔNG giới hạn, như thông dịch MIR; hết bộ nhớ thật ⇒ abort chỉ kiểm trên exe):
/// `arena_new` ⇒ tay cầm mới (0, 1, … như runtime); `arena_alloc(h, size, align)` ⇒ vùng MỚI `size` byte chưa ghi (tay cầm lạ hoặc `align` không phải
/// luỹ thừa 2 ≤ 4096 ⇒ `Ub`: runtime abort, bước hạ đúng không bao giờ gây ra); `arena_reset(h)` ⇒ mọi vùng cấp từ `h` thành ĐÃ GIẢI PHÓNG (truy cập sau ⇒ `Ub`).
fn runtime_call(
    name: &str,
    vals: &[Val],
    mem: &mut Vec<Vec<Byte>>,
    glob: &Glob<'_>,
) -> Result<Option<Val>, Outcome> {
    let ub = |m: &str| Outcome::Ub(format!("@{name}: {m}"));
    let (Some(want), Some(have)) = (runtime_model_sig(name), glob.decls.get(name)) else {
        return Err(ub("gọi hàm ngoài module không có mô hình runtime"));
    };
    if want != *have {
        return Err(ub("`declare` sai chữ ký so với runtime"));
    }
    if name == "gritrt_utf8_valid" {
        // `gritrt_utf8_valid(p, n)`: n = 0 ⇒ 1 (không đọc p, kể cả null); ngược lại 1 ⇔ n byte tại p là UTF-8 hợp lệ (RFC 3629, như
        // `std::str::from_utf8` của runtime). Byte chưa ghi/mảnh con trỏ/ngoài vùng/vùng đã giải phóng ⇒ `Ub`.
        let [Val::Ptr(a, off), Val::Int(n)] = vals else {
            return Err(ub("đối số phải là (ptr, i64)"));
        };
        let bytes = region_bytes(mem, glob, *a, *off, *n).map_err(|e| ub(&e))?;
        return Ok(Some(Val::Int(u128::from(
            std::str::from_utf8(&bytes).is_ok(),
        ))));
    }
    if name == "gritrt_bytes_eq" {
        // `gritrt_bytes_eq(ap, an, bp, bn)` (FB-C13; ADR-P2-13 §13.2 S17), viết lại theo cột ngữ nghĩa của `docs/TCB_INTRINSICS.md`, KHÔNG liên kết `gt-rt`:
        // `an ≠ bn` ⇒ 0 và KHÔNG đọc con trỏ; `an = 0` ⇒ 1 và KHÔNG đọc (null hợp lệ); ngược lại đọc `an` byte mỗi bên (byte chưa ghi/mảnh con trỏ/
        // ngoài vùng/null/vùng đã giải phóng ⇒ `Ub`) và trả 1 ⇔ bằng nhau. Mô hình CHẶT hơn runtime ở hai chỗ (ADR-P2-13 §14.4; chỉ có thể làm ĐỎ, không làm xanh giả, vì `Ub` là thất bại ở mọi bộ so): (i) null với `n > 0`: runtime `ffi_bytes` ⇒ `None` ⇒ 0 (V3-39), mô hình `Ub`; (ii) `n > isize::MAX`: runtime trả 0, mô hình `Ub` (Grit không tạo được, CHƯA KIỂM.)
        let [Val::Ptr(a, ao), Val::Int(an), Val::Ptr(b, bo), Val::Int(bn)] = vals else {
            return Err(ub("đối số phải là (ptr, i64, ptr, i64)"));
        };
        if an != bn {
            return Ok(Some(Val::Int(0)));
        }
        if *an == 0 {
            return Ok(Some(Val::Int(1)));
        }
        let x = region_bytes(mem, glob, *a, *ao, *an).map_err(|e| ub(&e))?;
        let y = region_bytes(mem, glob, *b, *bo, *bn).map_err(|e| ub(&e))?;
        return Ok(Some(Val::Int(u128::from(x == y))));
    }
    if let Some(r) = io_call(name, vals, mem, glob) {
        return r;
    }
    match (name, vals) {
        // `gritrt_exit(c)` (ADR-P2-13 D1): kết thúc cả lần chạy với mã `c` (32 bit); chạm tới là kết quả, không phải lỗi
        ("gritrt_exit", [Val::Int(c)]) => return Err(Outcome::Exit((*c & 0xFFFF_FFFF) as u32)),
        // `gritrt_heap_free(p, size, align)`: `p` phải là ĐẦU một khối heap còn sống cấp với ĐÚNG (size, align) (runtime trả cho allocator với
        // `Layout` đó — sai là UB của Rust); khối thành đã giải phóng (truy cập/trả lần hai sau ⇒ `Ub`)
        ("gritrt_heap_free", [Val::Ptr(a, off), Val::Int(size), Val::Int(align)]) => {
            let mut heap = glob.heap.borrow_mut();
            // khối đã chuyển cho worker / của luồng tạo đang bị cấm: không còn thuộc người gọi (FB-S10b)
            if glob.moved.borrow().contains(a) {
                return Err(ub("trả khối đã chuyển cho worker qua hộp"));
            }
            if *off != 0 || heap.get(a) != Some(&(*size, *align)) || glob.freed.borrow().contains(a)
            {
                return Err(ub(
                    "trả khối không phải đầu khối heap còn sống cùng (cỡ, căn lề)",
                ));
            }
            heap.remove(a);
            glob.freed.borrow_mut().insert(*a);
            return Ok(None);
        }
        // `gritrt_secret_wipe(p, n)`: ghi 0 lên n byte tại p (vùng còn sống, ghi được, trong biên) và ĐẾM (như `secret_wipes` của thông dịch MIR)
        ("gritrt_secret_wipe", [Val::Ptr(a, off), Val::Int(n)]) => {
            if *a >= mem.len() || glob.is_ro(*a) || glob.freed.borrow().contains(a) {
                return Err(ub("xoá qua con trỏ null/treo/chỉ-đọc"));
            }
            let end = u64::try_from(*n).ok().and_then(|n| off.checked_add(n));
            let Some(bs) = end.and_then(|e| mem[*a].get_mut(*off as usize..e as usize)) else {
                return Err(ub("xoá ngoài vùng"));
            };
            bs.fill(Byte::B(0));
            *glob.wipes.borrow_mut() += 1;
            return Ok(None);
        }
        // `gritrt_mutex_lock/unlock(p)`: ô khoá 8 byte căn lề 8 (như runtime Linux: 0 = mở, 1 = giữ). Mô hình TUẦN TỰ một luồng: khoá ô đang giữ
        // = tự khoá chết (E0502 cấm), mở ô đang mở = sai cặp ⇒ `Ub`; ô chưa ghi/ngoài vùng/treo/chỉ-đọc/lệch căn lề ⇒ `Ub`
        ("gritrt_mutex_lock" | "gritrt_mutex_unlock", [Val::Ptr(a, off)]) => {
            let (want, set) = if name == "gritrt_mutex_lock" {
                (0, 1)
            } else {
                (1, 0)
            };
            if *a >= mem.len() || glob.is_ro(*a) || glob.freed.borrow().contains(a) {
                return Err(ub("ô khoá null/treo/chỉ-đọc"));
            }
            let al = glob.aligns.borrow().get(a).copied();
            if al.is_none_or(|al| al < 8) || !off.is_multiple_of(8) {
                return Err(ub("ô khoá lệch căn lề 8"));
            }
            let Some(cell) = off
                .checked_add(8)
                .and_then(|e| mem[*a].get_mut(*off as usize..e as usize))
            else {
                return Err(ub("ô khoá ngoài vùng"));
            };
            let level = glob.level.get();
            match decode_int(cell, 64) {
                // mở khoá ô do luồng KHÁC giữ (mức khác; mọi ô đang giữ thuộc luồng còn sống nhờ luật "worker kết thúc khi còn giữ khoá"
                // ⇒ `Ub`) phá loại trừ tương hỗ ở exe — runtime không kiểm chủ (FB-S10c)
                Ok(1) if set == 0 && glob.holders.borrow().get(&(*a, *off)) != Some(&level) => {
                    return Err(ub("mở khoá ô không do luồng này giữ"));
                }
                Ok(v) if v == want => {
                    cell.copy_from_slice(&int_bytes(set, 8));
                    if set == 1 {
                        glob.holders.borrow_mut().insert((*a, *off), level);
                    } else {
                        glob.holders.borrow_mut().remove(&(*a, *off));
                    }
                    return Ok(None);
                }
                // ô do luồng tạo (mức thấp hơn) giữ: ở exe worker CHỜ luồng tạo; lịch háo hức không mô hình được — hợp lệ nhưng ngoài mô hình (ADR-P2-13 D5)
                Ok(_)
                    if name == "gritrt_mutex_lock"
                        && glob
                            .holders
                            .borrow()
                            .get(&(*a, *off))
                            .is_some_and(|h| *h < level) =>
                {
                    return Err(Outcome::Unmodeled(format!(
                        "@{name}: khoá do luồng tạo giữ — lịch háo hức không mô hình được"
                    )));
                }
                Ok(_) => return Err(ub("khoá đang giữ (khoá chết) hoặc mở khoá chưa giữ")),
                Err(e) => return Err(ub(&e)),
            }
        }
        (
            "gritrt_heap_free"
            | "gritrt_secret_wipe"
            | "gritrt_mutex_lock"
            | "gritrt_mutex_unlock"
            | "gritrt_exit",
            _,
        ) => {
            return Err(ub("đối số sai dạng"));
        }
        _ => {}
    }
    let ints: Vec<u128> = vals
        .iter()
        .map(|v| match v {
            Val::Int(x) => Ok(*x),
            Val::Ptr(..) | Val::Agg(_) | Val::F(_) => Err(ub("đối số không phải số nguyên")),
        })
        .collect::<Result<_, _>>()?;
    if ints.len() != want.0.len() {
        return Err(ub("sai số đối số"));
    }
    let mut arenas = glob.arenas.borrow_mut();
    let handle = |h: u128| -> Result<usize, Outcome> {
        usize::try_from(h)
            .ok()
            .filter(|k| *k < arenas.len())
            .ok_or_else(|| ub("tay cầm Arena không tồn tại"))
    };
    match name {
        "gritrt_arena_new" => {
            arenas.push(Vec::new());
            Ok(Some(Val::Int((arenas.len() - 1) as u128)))
        }
        "gritrt_arena_alloc" => {
            let k = handle(ints[0])?;
            let (size, align) = (ints[1], ints[2]);
            if !align.is_power_of_two() || align > 4096 {
                return Err(ub("căn lề không hợp lệ"));
            }
            if size > u128::from(MAX_SLOT_BYTES) {
                return Err(Outcome::OutOfFuel);
            }
            mem.push(vec![Byte::Uninit; size as usize]);
            arenas[k].push(mem.len() - 1);
            glob.aligns.borrow_mut().insert(mem.len() - 1, align as u64);
            Ok(Some(Val::Ptr(mem.len() - 1, 0)))
        }
        "gritrt_heap_alloc" => {
            let (size, align) = (ints[0], ints[1]);
            if !align.is_power_of_two() || align > 4096 {
                return Err(ub("căn lề không hợp lệ"));
            }
            if size > u128::from(MAX_SLOT_BYTES) {
                return Err(Outcome::OutOfFuel);
            }
            mem.push(vec![Byte::Uninit; size as usize]);
            glob.heap.borrow_mut().insert(mem.len() - 1, (size, align));
            glob.aligns.borrow_mut().insert(mem.len() - 1, align as u64);
            Ok(Some(Val::Ptr(mem.len() - 1, 0)))
        }
        // `gritrt_alloc(n)` (ADR-P2-13 §4.1): vùng MỚI `n` byte CHƯA GHI, căn lề 16 (như runtime), ghi vào `boxes` (chưa trao)
        "gritrt_alloc" => {
            if ints[0] > u128::from(MAX_SLOT_BYTES) {
                return Err(Outcome::OutOfFuel);
            }
            mem.push(vec![Byte::Uninit; ints[0] as usize]);
            let r = mem.len() - 1;
            glob.aligns.borrow_mut().insert(r, 16);
            glob.boxes.borrow_mut().insert(r, false);
            Ok(Some(Val::Ptr(r, 0)))
        }
        "gritrt_arena_reset" => {
            let k = handle(ints[0])?;
            // giải phóng THẬT: bỏ khỏi tập "đang cấm" để `spawn_call` không hồi sinh vùng khi worker xong (FB-S10b)
            for r in &arenas[k] {
                glob.suspended.borrow_mut().remove(r);
                glob.foreign.borrow_mut().remove(r);
            }
            glob.freed.borrow_mut().extend(arenas[k].drain(..));
            Ok(None)
        }
        _ => Err(ub("không có mô hình runtime")),
    }
}

/// Các vùng tới được từ `roots` qua mảnh con trỏ (`Byte::P`), không đi vào vùng `stop` (vùng gốc bị `stop` cũng bị bỏ).
fn closure(
    mem: &[Vec<Byte>],
    roots: impl IntoIterator<Item = usize>,
    stop: impl Fn(usize) -> bool,
) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut work: Vec<usize> = roots.into_iter().collect();
    while let Some(r) = work.pop() {
        if r >= mem.len() || seen.contains(&r) || stop(r) {
            continue;
        }
        seen.insert(r);
        for b in &mem[r] {
            if let Byte::P(q, _, _) = b {
                work.push(*q);
            }
        }
    }
    seen
}

/// Vùng NGĂN XẾP của luồng đang chạy: slot của mọi khung đang sống + vùng Arena (tham chiếu `&'a` không `Send`).
fn stack_regions(glob: &Glob<'_>) -> BTreeSet<usize> {
    glob.frames
        .borrow()
        .iter()
        .flat_map(|&(s, e)| s..e)
        .chain(glob.arenas.borrow().iter().flatten().copied())
        .collect()
}

/// Vùng CHIA SẺ giữa các luồng: global/static (`< shared_end`) và mọi vùng còn sống tới được từ chúng qua con trỏ (vd khối heap do `■ Mutex` giữ).
/// KHÔNG đi vào và không đi qua vùng NGĂN XẾP (`stack`) hay HỘP (`boxes`): con trỏ từ static tới chúng không biến chúng thành chia sẻ — worker chạm ⇒ `Ub`
/// (FB-S14a, duyệt ADR-P2-13 §12 (4)).
fn shared_closure(mem: &[Vec<Byte>], glob: &Glob<'_>, stack: &BTreeSet<usize>) -> BTreeSet<usize> {
    closure(mem, 0..glob.shared_end, |r| {
        r >= glob.shared_end
            && (glob.freed.borrow().contains(&r)
                || stack.contains(&r)
                || glob.boxes.borrow().contains_key(&r))
    })
}

/// `call void @gritrt_spawn(fn @t, p)` (ADR-P2-13 §4.1 "Ngữ nghĩa tham chiếu" + D5): chạy `@t(p)` NGAY tới hết ở mức spawn +1 (MỘT thứ tự xen kẽ hợp lệ; không chứng minh gì
/// về đa luồng). `p` phải là `(hộp, 0)` của một hộp `gritrt_alloc` CHƯA trao và còn sống; trong lúc worker chạy, slot của MỌI khung đang sống (luồng tạo,
/// tổ tiên, người gọi hàm vào), vùng Arena và mọi vùng khác của luồng tạo KHÔNG đi qua hộp bị cấm; worker xong ⇒ hộp và mọi vùng đi qua hộp thành không
/// dùng được với luồng tạo (duyệt diff S10/S11: FB-S10a/b); worker kết thúc khi còn giữ khoá ⇒ `Ub` (FB-S10c). Kết quả không phải `Value(None)` của
/// worker là kết quả của cả lần chạy.
fn spawn_call(
    st: &mut St<'_>,
    cargs: &[Opd],
    fuel: &mut u64,
    depth: u32,
    glob: &Glob<'_>,
) -> Result<(), Outcome> {
    let ub = |m: &str| Outcome::Ub(format!("@gritrt_spawn: {m}"));
    let (Some(want), Some(have)) = (
        runtime_model_sig("gritrt_spawn"),
        glob.decls.get("gritrt_spawn"),
    ) else {
        return Err(ub("gọi hàm ngoài module không có mô hình runtime"));
    };
    if want != *have {
        return Err(ub("`declare` sai chữ ký so với runtime"));
    }
    let [Opd::Func(target), arg] = cargs else {
        return Err(ub(
            "đối số 0 phải là hằng `fn @bước_đệm` (và có đúng 2 đối số)",
        ));
    };
    let Some(g) = glob.funcs.get(target.as_str()).copied() else {
        return Err(ub("bước đệm không có trong module"));
    };
    let Val::Ptr(a, off) = st.opd(arg).map_err(|e| ub(&e))? else {
        return Err(ub("đối số 1 phải là con trỏ"));
    };
    match glob.boxes.borrow_mut().get_mut(&a) {
        Some(handed) if off == 0 && !*handed => *handed = true,
        _ => {
            return Err(ub(
                "đối số spawn không phải hộp riêng (đầu một hộp `gritrt_alloc` chưa trao)",
            ));
        }
    }
    // hộp chưa trao nhưng đã đi qua hộp khác sang worker (hoặc đang bị cấm) không trao lại được (FB-S10b)
    st.live(a).map_err(|e| ub(&e))?;
    // Phân vùng tại điểm spawn (ADR-P2-13 D5 + duyệt S10/S11): CHIA SẺ = global/static + mọi vùng tới được từ chúng qua con trỏ + vùng chỉ-đọc;
    // NGĂN XẾP = slot của mọi khung đang sống + vùng của người gọi hàm vào + vùng Arena (tham chiếu `&'a` không `Send`); CHUYỂN = hộp + vùng tới
    // được từ hộp qua con trỏ, không đi qua CHIA SẺ/NGĂN XẾP. Mọi vùng sống khác của luồng tạo bị cấm trong lúc worker chạy; xong ⇒ CHUYỂN thành
    // không dùng được với luồng tạo (trừ phần worker đã gửi vào CHIA SẺ).
    let stack = stack_regions(glob);
    let shared = shared_closure(st.mem, glob, &stack);
    let given = closure(st.mem, [a], |r| {
        glob.freed.borrow().contains(&r)
            || glob.is_ro(r)
            || shared.contains(&r)
            || stack.contains(&r)
    });
    let mut taken = Vec::new();
    {
        let mut freed = glob.freed.borrow_mut();
        let mut sus = glob.suspended.borrow_mut();
        let mut foreign = glob.foreign.borrow_mut();
        for r in glob.shared_end..st.mem.len() {
            if glob.is_ro(r) || shared.contains(&r) || given.contains(&r) || !freed.insert(r) {
                continue;
            }
            if stack.contains(&r) {
                sus.insert(r);
            } else {
                foreign.insert(r);
            }
            taken.push(r);
        }
    }
    let level = glob.level.get();
    glob.level.set(level + 1);
    let out = exec(g, &[Val::Ptr(a, 0)], fuel, depth + 1, st.mem, glob);
    glob.level.set(level);
    {
        let mut freed = glob.freed.borrow_mut();
        let mut sus = glob.suspended.borrow_mut();
        let mut foreign = glob.foreign.borrow_mut();
        // chỉ mở lại vùng VẪN đang bị cấm (vùng worker đã giải phóng thật — Arena reset — giữ nguyên đã giải phóng)
        for r in taken {
            if sus.remove(&r) || foreign.remove(&r) {
                freed.remove(&r);
            }
        }
    }
    let shared_after = shared_closure(st.mem, glob, &stack_regions(glob));
    {
        let mut freed = glob.freed.borrow_mut();
        let mut moved = glob.moved.borrow_mut();
        for r in given {
            if !shared_after.contains(&r) && freed.insert(r) {
                moved.insert(r);
            }
        }
    }
    if matches!(out, Outcome::Value(None)) && glob.holders.borrow().values().any(|h| *h > level) {
        return Err(ub("worker kết thúc khi còn giữ khoá"));
    }
    match out {
        Outcome::Value(None) => Ok(()),
        o @ (Outcome::Abort(_)
        | Outcome::Exit(_)
        | Outcome::Ub(_)
        | Outcome::OutOfFuel
        | Outcome::Unmodeled(_)) => Err(o),
        other => Err(ub(&format!(
            "bước đệm trả giá trị ({other:?}) thay vì void"
        ))),
    }
}

/// Chạy một khung; khi khung kết thúc (bất kể kết quả) các vùng slot của nó bị đánh dấu đã giải phóng (FB-G2-04).
fn exec(
    f: &Func,
    args: &[Val],
    fuel: &mut u64,
    depth: u32,
    mem: &mut Vec<Vec<Byte>>,
    glob: &Glob<'_>,
) -> Outcome {
    let base = mem.len();
    glob.frames.borrow_mut().push((base, base + f.slots.len()));
    let out = exec_frame(f, args, fuel, depth, mem, glob);
    glob.frames.borrow_mut().pop();
    // `exec_frame` cấp slot của khung NGAY SAU `base` (trước mọi lời gọi con)
    let end = (base + f.slots.len()).min(mem.len());
    glob.freed.borrow_mut().extend(base..end);
    out
}

fn exec_frame(
    f: &Func,
    args: &[Val],
    fuel: &mut u64,
    depth: u32,
    mem: &mut Vec<Vec<Byte>>,
    glob: &Glob<'_>,
) -> Outcome {
    let mut st = St {
        functions: glob.functions,
        f,
        env: BTreeMap::new(),
        slot: BTreeMap::new(),
        mem,
        gl: &glob.gl,
        nro: glob.nro,
        ro: &glob.ro,
        freed: &glob.freed,
        suspended: &glob.suspended,
        foreign: &glob.foreign,
        moved: &glob.moved,
        aligns: &glob.aligns,
    };
    if args.len() != f.params.len() {
        return Outcome::Ub("sai số đối số".into());
    }
    for ((n, t), a) in f.params.iter().zip(args) {
        let v = match (t, a) {
            (t, Val::Int(x)) if t.is_int() => Val::Int(x & mask(t.bits().unwrap_or(128))),
            // `f64`: người gọi ngoài truyền mẫu bit (`Arg::Int`), lời gọi trong module truyền `Val::F`
            (Ty::F64, Val::Int(x)) if *x <= u128::from(u64::MAX) => Val::F(*x as u64),
            (Ty::F64, Val::F(x)) => Val::F(*x),
            (Ty::Struct(_) | Ty::Array(..), Val::Agg(bs)) if bs.len() as u64 == layout(t).size => {
                Val::Agg(bs.clone())
            }
            (Ty::Ptr, Val::Ptr(a, o)) => Val::Ptr(*a, *o),
            _ => return Outcome::Ub("tham số không khớp kiểu".into()),
        };
        st.env.insert(n.clone(), v);
    }
    for (n, t) in &f.slots {
        let size = layout(t).size;
        if size > MAX_SLOT_BYTES {
            return Outcome::OutOfFuel;
        }
        st.slot.insert(n.clone(), st.mem.len());
        st.mem.push(vec![Byte::Uninit; size as usize]);
        st.aligns
            .borrow_mut()
            .insert(st.mem.len() - 1, layout(t).align.max(1));
    }
    let ub = |m: String| Outcome::Ub(m);
    let mut cur = 0usize;
    let mut prev: Option<usize> = None;
    loop {
        let b = &st.f.blocks[cur];
        // phi chạy đồng thời theo khối tiền nhiệm
        let mut phis: Vec<(String, Val)> = Vec::new();
        for i in &b.insts {
            if let Inst::Phi { d, ins, .. } = i {
                let Some(p) = prev else {
                    return ub("phi ở khối vào".into());
                };
                let Some((v, _)) = ins.iter().find(|(_, bn)| *bn == st.f.blocks[p].name) else {
                    return ub("phi thiếu nguồn".into());
                };
                match st.opd(v) {
                    Ok(x) => phis.push((d.clone(), x)),
                    Err(e) => return ub(e),
                }
            }
        }
        for (d, v) in phis {
            st.env.insert(d, v);
        }
        for i in &b.insts {
            if *fuel == 0 {
                return Outcome::OutOfFuel;
            }
            *fuel -= 1;
            if let Inst::Call { d, args: cargs, .. } | Inst::ICall { d, args: cargs, .. } = i {
                if depth >= 128 {
                    return Outcome::OutOfFuel;
                }
                if matches!(i,Inst::Call{callee,..} if callee=="gritrt_spawn")
                    && !glob.funcs.contains_key("gritrt_spawn")
                {
                    if let Err(o) = spawn_call(&mut st, cargs, fuel, depth, glob) {
                        return o;
                    }
                    continue;
                }
                let target_fn = if let Inst::ICall {
                    params: ps,
                    target,
                    ret,
                    ..
                } = i
                {
                    let Some(target) = target else {
                        return ub("icall thiếu chữ ký hoặc đích".into());
                    };
                    let Ok(Val::Ptr(FUNCTION_REGION, index)) = st.opd(target) else {
                        return ub("icall cần địa chỉ hàm".into());
                    };
                    let Some(g) = usize::try_from(index)
                        .ok()
                        .and_then(|k| glob.functions.get(k))
                    else {
                        return ub("icall ngoài module".into());
                    };
                    if !crate::user_function(g) || !crate::signature_matches(g, ps, ret) {
                        return ub("icall sai đích hoặc chữ ký".into());
                    }
                    Some(g)
                } else if let Inst::Call { callee, .. } = i {
                    glob.funcs.get(callee.as_str()).copied()
                } else {
                    return ub("lệnh gọi sai".into());
                };
                let mut vals = Vec::new();
                for a in cargs {
                    match st.opd(a) {
                        Ok(v) => vals.push(v),
                        Err(e) => return ub(e),
                    }
                }
                let Some(g) = target_fn else {
                    let Inst::Call { callee, .. } = i else {
                        return ub("icall thiếu thân".into());
                    };
                    match runtime_call(callee, &vals, st.mem, glob) {
                        Ok(v) => {
                            if let (Some(d), Some(v)) = (d, v) {
                                st.env.insert(d.clone(), v);
                            }
                        }
                        Err(o) => return o,
                    }
                    continue;
                };
                match exec(g, &vals, fuel, depth + 1, st.mem, glob) {
                    Outcome::Value(v) => {
                        if let (Some(d), Some(v)) = (d, v) {
                            let v = if g.ret == Ty::F64 {
                                Val::F(v as u64)
                            } else {
                                Val::Int(v)
                            };
                            st.env.insert(d.clone(), v);
                        }
                    }
                    Outcome::Ptr(a, o) => {
                        if let Some(d) = d {
                            st.env.insert(d.clone(), Val::Ptr(a, o));
                        }
                    }
                    Outcome::Bytes(bs) => {
                        if let Some(d) = d {
                            st.env.insert(d.clone(), Val::Agg(bs));
                        }
                    }
                    Outcome::Agg(bs) => {
                        if let Some(d) = d {
                            let bytes =
                                bs.iter().map(|b| b.map_or(Byte::Uninit, Byte::B)).collect();
                            st.env.insert(d.clone(), Val::Agg(bytes));
                        }
                    }
                    other => return other,
                }
                continue;
            }
            let r: Result<(), String> = (|| {
                match i {
                    Inst::ICall { .. } | Inst::Phi { .. } | Inst::Call { .. } => {}

                    Inst::Bin { d, op, ty, a, b } => {
                        let w = ty.bits().ok_or("bin không nguyên")?;
                        let v = binop(*op, w, st.int(a)?, st.int(b)?)?;
                        st.env.insert(d.clone(), Val::Int(v));
                    }
                    Inst::ICmp { d, pred, ty, a, b } => {
                        let v = if *ty == Ty::Ptr {
                            let (pa, pb) = (st.ptr(a)?, st.ptr(b)?);
                            match pred {
                                CmpPred::Eq => pa == pb,
                                CmpPred::Ne => pa != pb,
                                _ => return Err("so sánh thứ tự trên con trỏ".into()),
                            }
                        } else {
                            let w = ty.bits().ok_or("icmp không nguyên")?;
                            cmp(*pred, w, st.int(a)?, st.int(b)?)
                        };
                        st.env.insert(d.clone(), Val::Int(u128::from(v)));
                    }
                    // lệnh nguyên tử: thông dịch TUẦN TỰ (một luồng) ⇒ như load/store thường; thứ tự bộ nhớ không ảnh hưởng kết quả
                    Inst::AtomicLoad { d, ty, ptr, .. } => {
                        let v = st.load_int(ptr, ty)?;
                        st.env.insert(d.clone(), Val::Int(v));
                    }
                    Inst::AtomicStore { ty, val, ptr, .. } => {
                        let v = st.int(val)?;
                        st.store_int(ptr, ty, v)?;
                    }
                    Inst::AtomicRmw {
                        d,
                        op,
                        ty,
                        ptr,
                        val,
                        ..
                    } => {
                        let w = ty.bits().ok_or("atomicrmw không nguyên")?;
                        let (old, x) = (st.load_int(ptr, ty)?, st.int(val)?);
                        let new = match op {
                            RmwOp::Xchg => x,
                            RmwOp::Add => old.wrapping_add(x) & mask(w),
                            RmwOp::Sub => old.wrapping_sub(x) & mask(w),
                        };
                        st.store_int(ptr, ty, new)?;
                        st.env.insert(d.clone(), Val::Int(old));
                    }
                    Inst::CmpXchg {
                        d,
                        ty,
                        ptr,
                        cmp,
                        new,
                        ..
                    } => {
                        let (old, c, n) = (st.load_int(ptr, ty)?, st.int(cmp)?, st.int(new)?);
                        // ghi lại cả khi thất bại: LLVM coi `cmpxchg` luôn là truy cập ghi (vùng chỉ-đọc ⇒ Ub)
                        st.store_int(ptr, ty, if old == c { n } else { old })?;
                        st.env.insert(d.clone(), Val::Int(old));
                    }
                    Inst::FBin { d, op, a, b, .. } => {
                        let v = fbinop(*op, st.flt(a)?, st.flt(b)?);
                        st.env.insert(d.clone(), v);
                    }
                    Inst::FUn { d, op, v, .. } => {
                        let x = st.flt(v)?;
                        let r = match op {
                            // lật ĐÚNG bit dấu (kể cả NaN: không chuẩn hoá)
                            FUnOp::Neg => Val::F(x.to_bits() ^ (1u64 << 63)),
                            FUnOp::Sqrt => fres(x.sqrt()),
                        };
                        st.env.insert(d.clone(), r);
                    }
                    Inst::FCmp { d, pred, a, b, .. } => {
                        let v = fcmp(*pred, st.flt(a)?, st.flt(b)?);
                        st.env.insert(d.clone(), Val::Int(u128::from(v)));
                    }
                    Inst::Select { d, c, a, b, .. } => {
                        let v = if st.int(c)? & 1 == 1 {
                            st.opd(a)?
                        } else {
                            st.opd(b)?
                        };
                        st.env.insert(d.clone(), v);
                    }
                    Inst::Cast { d, op, from, v, to } => {
                        // nguồn số nguyên: mẫu bit cắt theo độ rộng nguồn (`from` không nguyên ⇒ lỗi)
                        let src = |st: &St| -> Result<(u128, u32), String> {
                            let wf = from.bits().ok_or("cast: nguồn không nguyên")?;
                            Ok((st.int(v)? & mask(wf), wf))
                        };
                        let wt = || to.bits().ok_or("cast: đích không nguyên");
                        let r = match op {
                            CastOp::Trunc => Val::Int(src(&st)?.0 & mask(wt()?)),
                            CastOp::ZExt => Val::Int(src(&st)?.0),
                            CastOp::SExt => {
                                let (x, wf) = src(&st)?;
                                Val::Int((sext(x, wf) as u128) & mask(wt()?))
                            }
                            // `i128 as f64`/`u128 as f64` của Rust: làm tròn hoà về chẵn (như `sitofp`/`uitofp`)
                            CastOp::SIToFP => {
                                let (x, wf) = src(&st)?;
                                fres(sext(x, wf) as f64)
                            }
                            CastOp::UIToFP => fres(src(&st)?.0 as f64),
                            CastOp::FPToSI => Val::Int(fptosi(st.flt(v)?, wt()?)?),
                            CastOp::BitCast if *from == Ty::F64 => {
                                Val::Int(u128::from(st.flt(v)?.to_bits()))
                            }
                            CastOp::BitCast => {
                                Val::F(u64::try_from(src(&st)?.0).map_err(|_| "bitcast: > 64 bit")?)
                            }
                        };
                        st.env.insert(d.clone(), r);
                    }
                    Inst::Load { d, ty, ptr } => {
                        let (a, off) = st.ptr(ptr)?;
                        let bs = st.read(a, off, ty)?;
                        let v = match ty {
                            Ty::Ptr => {
                                let (pa, po) = decode_ptr(&bs)?;
                                Val::Ptr(pa, po)
                            }
                            t if t.is_int() => Val::Int(decode_int(&bs, t.bits().unwrap_or(128))?),
                            Ty::F64 => Val::F(decode_int(&bs, 64)? as u64),
                            Ty::Struct(_) | Ty::Array(..) => Val::Agg(bs),
                            _ => return Err("load kiểu không hỗ trợ".into()),
                        };
                        st.env.insert(d.clone(), v);
                    }
                    Inst::Store { ty, val, ptr } => {
                        let (a, off) = st.ptr(ptr)?;
                        let bytes = match (ty, st.opd(val)?) {
                            (Ty::Ptr, Val::Ptr(pa, po)) => {
                                (0..8u8).map(|k| Byte::P(pa, po, k)).collect()
                            }
                            (t, Val::Int(v)) if t.is_int() => int_bytes(v, layout(t).size),
                            (Ty::F64, Val::F(b)) => int_bytes(u128::from(b), 8),
                            (Ty::Struct(_) | Ty::Array(..), Val::Agg(bs))
                                if bs.len() as u64 == layout(ty).size =>
                            {
                                bs
                            }
                            _ => return Err("store: kiểu/giá trị không khớp".into()),
                        };
                        st.write(a, off, &bytes)?;
                        st.aligned(a, off, ty)?;
                    }
                    Inst::FieldPtr { d, ty, ptr, idx } => {
                        let (a, off) = st.ptr(ptr)?;
                        st.live(a)?;
                        let fo = field_offset(ty, *idx).ok_or("fieldptr ngoài struct")?;
                        let total = layout(ty).size;
                        if off
                            .checked_add(total)
                            .is_none_or(|e| e > st.mem[a].len() as u64)
                        {
                            return Err("fieldptr: struct vượt vùng".into());
                        }
                        st.env.insert(d.clone(), Val::Ptr(a, off + fo));
                    }
                    Inst::IndexPtr { d, elem, ptr, idx } => {
                        let (a, off) = st.ptr(ptr)?;
                        let i = sext(st.int(idx)?, 64);
                        let n = i128::from(layout(elem).size) * i;
                        // `gep inbounds null, 0` là hợp lệ ở LLVM (con trỏ của slice rỗng `{null, 0}` từ `Vec`): độ dời 0 giữ null
                        if a == NULL_REGION && n == 0 {
                            st.env.insert(d.clone(), Val::Ptr(a, off));
                            return Ok(());
                        }
                        st.live(a)?;
                        let no = i128::from(off) + n;
                        if no < 0 || no > st.mem[a].len() as i128 {
                            return Err("indexptr ra ngoài vùng".into());
                        }
                        st.env.insert(d.clone(), Val::Ptr(a, no as u64));
                    }
                }
                Ok(())
            })();
            if let Err(e) = r {
                return ub(e);
            }
        }
        let next = |n: &str| st.f.blocks.iter().position(|x| x.name == n);
        match &b.term {
            Term::Br(t) => {
                let Some(n) = next(t) else {
                    return ub("đích lạ".into());
                };
                prev = Some(cur);
                cur = n;
            }
            Term::CondBr(c, t, e) => {
                let v = match st.int(c) {
                    Ok(v) => v,
                    Err(e) => return ub(e),
                };
                let Some(n) = next(if v & 1 == 1 { t } else { e }) else {
                    return ub("đích lạ".into());
                };
                prev = Some(cur);
                cur = n;
            }
            Term::Ret(None) => return Outcome::Value(None),
            Term::Ret(Some((t, v))) => {
                if *t == Ty::Ptr {
                    return match st.opd(v) {
                        Ok(Val::Ptr(a, o)) => Outcome::Ptr(a, o),
                        Ok(_) => ub("ret ptr không phải con trỏ".into()),
                        Err(e) => ub(e),
                    };
                }
                if matches!(t, Ty::Struct(_) | Ty::Array(..)) {
                    return match st.opd(v) {
                        Ok(Val::Agg(bs)) => Outcome::Bytes(bs),
                        Ok(_) => ub("ret tổng hợp không phải giá trị tổng hợp".into()),
                        Err(e) => ub(e),
                    };
                }
                if *t == Ty::F64 {
                    return match st.flt(v) {
                        Ok(x) => Outcome::Value(Some(u128::from(x.to_bits()))),
                        Err(e) => ub(e),
                    };
                }
                let w = t.bits().unwrap_or(128);
                return match st.int(v) {
                    Ok(x) => Outcome::Value(Some(x & mask(w))),
                    Err(e) => ub(e),
                };
            }
            Term::Abort(k) => return Outcome::Abort(k.clone()),
        }
        if *fuel == 0 {
            return Outcome::OutOfFuel;
        }
        *fuel -= 1;
    }
}
