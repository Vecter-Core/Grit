//! Phân tích luồng trên MIR (ADR-025 §2–§5): khoảng + zone, widening/narrowing tại đầu vòng lặp, sinh Obligation tại mỗi `Assert`
//! rồi nhờ `Prover` giải. KHÔNG tạo check mới: chỉ quyết định XOÁ hay GIỮ `Assert` của M5.
//!
//! Soundness (tóm tắt, chi tiết ở ADR-025 §3 và §12):
//! * mọi local từng bị mượn `&!` (bảng `Body.borrows` của M5) KHÔNG được theo dõi — ghi qua bí danh không thể làm sai quan hệ;
//! * một `Def` (định nghĩa của biến tạm) chỉ được dùng khi mọi biến nó tham chiếu chưa bị gán lại (nhãn phiên bản theo VỊ TRÍ);
//! * quan hệ zone chỉ được tạo/giữ qua phép gán tuyến tính đơn vị mà kết quả toán học vừa kiểu (đường tràn đã abort);
//! * sau một `Assert` thành công, trạng thái được thu hẹp bằng chính mục tiêu (đường thất bại abort tức thì, D3).
use crate::env::Env;
use crate::int::I256;
use crate::interval::{B, Interval, Tri, Ty};
use crate::ir::{
    Budget, Checkability, ObKind, Obligation, Prop, Prover, Term, VarDecl, VarId, Verdict,
};
use gt_mir::{
    AssertKind, BasicBlock, BinOp, Body, BorrowKind, Const, Local, LocalKind, Operand, PlaceElem,
    Rvalue, Statement, StatementKind, Terminator, TerminatorKind, UnOp,
};
use gt_types::Ty as GTy;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Số biến tối đa được cấp zone mỗi hàm (ADR-025 §12): vượt thì giữ các biến đầu theo thứ tự cố định và phát GHI CHÚ N0605.
pub const ZONE_MAX_VARS: usize = 24;
/// R9 §6: số chỗ zone thêm (ngoài ngân sách) cho độ dài `Vec` theo dõi được và độ dài lát nối với chúng.
const VEC_EXTRA_MAX: usize = 8;
/// ADR-M8-12: số chỗ zone thêm (ngoài ngân sách) cho độ dài của lát nằm trong trường và các trường số nguyên cùng chỗ.
const FIELD_EXTRA_MAX: usize = 8;
/// Trần số lần xử lý khối (D20, đo bằng BƯỚC): vượt ⇒ bỏ mọi quan hệ và chạy lại; vẫn vượt ⇒ mọi nghĩa vụ là `Unknown`.
/// Miền id biến độc lập với số local của thân (để mệnh đề hợp đồng dùng chung giữa hàm và thân hợp đồng của nó):
/// `[0, LEN_BASE)` giá trị nguyên của local; `LEN_BASE + l` độ dài lát của gốc `l`; `BOOL_BASE + l` nguyên tử bool của local `l`;
/// `OPAQUE_BASE + k` nguyên tử không diễn giải được.
pub const LEN_BASE: u32 = 1 << 20;
pub const BOOL_BASE: u32 = 2 << 20;
pub const OPAQUE_BASE: u32 = 3 << 20;
/// nguyên tử không diễn giải được của MỘT hợp đồng (đánh số toàn chương trình, tăng dần)
pub const CONTRACT_OPAQUE_BASE: u32 = 4 << 20;
/// nguyên tử của hợp đồng sau khi thế vào một điểm gọi/thoát (duy nhất theo (khối, nguyên tử), tất định)
pub const SITE_BASE: u32 = 5 << 20;
/// nghĩa vụ hợp đồng không biểu diễn được: một nguyên tử riêng cho mỗi (khối, chỉ số hợp đồng)
pub const UNREP_BASE: u32 = 6 << 20;
/// biến BÓNG (ảnh chụp giá trị lúc vào đầu vòng lặp, M8): `GHOST_BASE + id biến gốc`
pub const GHOST_BASE: u32 = 1 << 28;
/// số biến bóng tối đa mỗi thân (ngoài `ZONE_MAX_VARS`); vượt thì các biến thừa không có bóng ⇒ biến thể không chứng minh được (E0702/E0701). Giới hạn THẬT của
/// biến thể là `ZONE_MAX_VARS` (24): biến thể cần quan hệ zone của chính biến gốc, chỉ 24 biến đầu (ưu tiên biến của biến thể) vào zone ⇒ đặt bằng 24 cho khớp (đo 2026-10-15)
pub const GHOST_MAX_VARS: usize = 24;
/// vị từ thuần một đối số trên một local (vd `is_some(&x)`): `PRED_BASE + chỉ_số_vị_từ·1024 + local`
pub const PRED_BASE: u32 = 7 << 20;
/// Kiểm kê GĐ1 (2026-11-30): giá trị NGUYÊN của một TRƯỜNG của local `l`: `FIELD_BASE + l·256 + deref·128 + f` — `deref = 0`: `l.f` (local
/// theo giá trị), `deref = 1`: `(*l).f` (`l` là tham chiếu `&`/`&!`, KHÔNG con trỏ thô). Chỉ một tầng trường, `f < 64`. Chỉ cho local KHÔNG bị
/// mượn `&!` (`aliased`): khi đó trường chỉ đổi qua câu lệnh ghi vào CHÍNH local đó (gán cả local, gán qua phép chiếu, đích lời gọi,
/// StorageLive/Dead, Wipe) — mọi chỗ đó QUÊN mọi biến trường của local (`forget_fields`). Trường kiểu nguyên không có mutability bên trong.
/// ADR-M8-12: `f + FIELD_LEN` là độ dài của lát/`str` mà trường `f` (kiểu `&[T]`/`&str`) trỏ tới; nó cũng chỉ đổi khi trường bị ghi.
/// Dải nằm trên dải biến bóng (`GHOST_BASE + id < FIELD_BASE`) và xa mọi dải nguyên tử.
pub const FIELD_BASE: u32 = 1 << 29;
/// số trường tối đa có biến; `f + FIELD_LEN` với `f < FIELD_LEN` là biến độ dài của trường `f`
const FIELD_LEN: u32 = 64;
/// số local tối đa có biến trường (giữ `FIELD_BASE + l·256 + 255 < 2^30`)
const FIELD_MAX_LOCAL: usize = 1 << 21;

/// Biến giá trị nguyên của (local, qua deref?, chỉ số trường); `None` ngoài miền (không theo dõi — fail-closed: thiếu thông tin, không sai).
#[must_use]
pub fn field_var(l: usize, deref: bool, f: u32) -> Option<VarId> {
    (f < FIELD_LEN).then(|| field_slot(l, deref, f))?
}

/// Biến độ dài của lát mà trường `f` trỏ tới (ADR-M8-12).
#[must_use]
pub fn field_len_var(l: usize, deref: bool, f: u32) -> Option<VarId> {
    (f < FIELD_LEN).then(|| field_slot(l, deref, f + FIELD_LEN))?
}

/// `slot` là số cuối mà `field_of` trả về.
fn field_slot(l: usize, deref: bool, slot: u32) -> Option<VarId> {
    (l < FIELD_MAX_LOCAL && slot < 2 * FIELD_LEN)
        .then(|| FIELD_BASE + ((l as u32) << 8) + (u32::from(deref) << 7) + slot)
}

/// Giải mã biến trường: `(local, deref, trường)`.
#[must_use]
pub fn field_of(v: VarId) -> Option<(usize, bool, u32)> {
    if !(FIELD_BASE..FIELD_BASE + ((FIELD_MAX_LOCAL as u32) << 8)).contains(&v) {
        return None;
    }
    let o = v - FIELD_BASE;
    Some(((o >> 8) as usize, (o >> 7) & 1 == 1, o & 127))
}
/// A2 bước 2: số sự kiện tuyến tính tối đa giữ ở một điểm chương trình (vượt ⇒ bỏ sự kiện MỚI; chỉ mất độ chính xác)
pub const MAX_FACTS: usize = 16;
/// Số nút tối đa của biểu thức trong một định nghĩa `defs` (xem chú thích ở nơi tạo `new_def`).
const MAX_DEF_NODES: usize = 32;

fn term_nodes(t: &Term) -> usize {
    match t {
        Term::Int(_) | Term::Var(_) => 1,
        Term::Add(a, b) | Term::Sub(a, b) | Term::Mul(a, b) => {
            1 + term_nodes(a).saturating_add(term_nodes(b))
        }
        Term::Neg(a) => 1 + term_nodes(a),
        Term::Uf(_, args) => args
            .iter()
            .fold(1usize, |n, a| n.saturating_add(term_nodes(a))),
    }
}

pub const MAX_BLOCK_STEPS: u64 = 400_000;
/// ADR-M8-05: quá số bước này mà chưa hội tụ thì đầu vòng lặp chuyển sang widening chặt trên MỌI cạnh vào.
const STALL_STEPS: u64 = 20_000;

/// số ô nguyên tử "nghĩa vụ không biểu diễn được" cho mỗi khối (ô cuối dành cho nghĩa vụ không gắn hợp đồng)
pub const UNREP_SLOTS: usize = 32;
/// số khối tối đa của một thân để các nguyên tử `unrep` nằm TRỌN trong `[UNREP_BASE, PRED_BASE)` (không trùng nguyên tử vị từ; FB-C26)
pub const UNREP_MAX_BLOCKS: usize = ((PRED_BASE - UNREP_BASE) as usize) / UNREP_SLOTS;

/// Nguyên tử riêng của nghĩa vụ không biểu diễn được ở (khối `bb`, hợp đồng `idx`; `idx = UNREP_SLOTS-1` là ô dành riêng): ĐƠN ÁNH và nằm trong
/// `[UNREP_BASE, PRED_BASE)`; `None` nếu ngoài miền. (Trước FB-C26: `bb*1024 + idx.min(1023)` tràn sang `PRED_BASE` khi bb ≥ 1024.)
#[must_use]
pub fn unrep_atom_id(bb: usize, idx: usize) -> Option<VarId> {
    if bb >= UNREP_MAX_BLOCKS || idx >= UNREP_SLOTS {
        return None;
    }
    u32::try_from(bb * UNREP_SLOTS + idx)
        .ok()
        .map(|k| UNREP_BASE + k)
}

/// Kết cục của một nghĩa vụ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Discharged {
        prover: &'static str,
        cert: String,
    },
    /// chắc chắn sai trên mọi đường tới được
    DefinitelyFalse,
    /// giữ `Assert` (kiểm được lúc chạy) + ghi chú
    Lowered {
        note: &'static str,
    },
    /// không kiểm được lúc chạy mà chưa giải (D25)
    Rejected {
        why: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    pub node: gt_ast::NodeId,
    pub ob: Obligation,
    pub status: Status,
    /// chỗ phải chèn lệnh gọi hợp đồng + `Assert` khi `status` là `Lowered` (chỉ `Pre`/`Post`)
    pub insert: Option<Insert>,
    /// kiểm hợp đồng lúc chạy sẽ chèn nếu nghĩa vụ ĐÃ chứng minh nhưng vẫn kiểm được lúc chạy: chỉ chế độ `--checks=all` dùng (giữ mọi check)
    pub proven_insert: Option<Insert>,
    /// (đầu vòng, ứng viên) của nghĩa vụ biến thể; `None` cho nghĩa vụ khác
    pub tag: Option<(u32, u32)>,
}

/// Chèn kiểm hợp đồng lúc chạy (driver áp lên MIR đã tối ưu).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Insert {
    /// trước `Call` ở cuối khối `block`: gọi thân `⊳` với bản sao các đối số rồi `Assert`
    Pre {
        block: u32,
        contract: gt_ast::NodeId,
        generics: Vec<GTy>,
        args: Vec<Operand>,
    },
    /// trước `Return` ở cuối khối `block`: gọi thân `⊲` với `(_1.._n, _0)` rồi `Assert`
    Post {
        block: u32,
        contract: gt_ast::NodeId,
        params: usize,
    },
}

/// Một hợp đồng đã trích thành mệnh đề trên tham số (cùng chỉ số local với hàm; `⊲` có thêm `result` ở chỉ số cuối).
#[derive(Clone, Debug)]
pub struct ContractProp {
    /// NodeId của thân hợp đồng (= id hợp đồng trong AST)
    pub node: gt_ast::NodeId,
    pub key: String,
    /// `None`: không biểu diễn được (vòng lặp, lời gọi, biến tạm không định nghĩa…)
    pub prop: Option<Prop>,
    pub arg_count: usize,
    /// tham số `i` (1-based, chỉ số `i-1`) sao chép được (kiểu Copy) — cần để gọi thân hợp đồng lúc chạy
    pub arg_copy: Vec<bool>,
    /// thân hợp đồng có thành phần không kiểm được lúc chạy (lượng từ không biên)
    pub unchecked: Option<String>,
    /// thân hợp đồng có vòng lặp (lượng từ có biên): ghi chú N0903 thay cho N0901/N0902
    pub has_loop: bool,
    /// biến TRƯỜNG của tham số mà mệnh đề nhắc tới, kèm kiểu nguyên (để hàm sở hữu khai báo khi giả thiết `⊳` lúc vào)
    pub field_tys: Vec<(VarId, Ty)>,
}

/// Một ứng viên biến thể cho một vòng lặp (M8): `term` giảm nghiêm ngặt qua mỗi cạnh lùi và `0 ≤ term` ở đầu vòng đang tiếp tục.
#[derive(Clone, Debug)]
pub struct LoopSpec {
    /// khối đầu vòng (đích của cạnh lùi)
    pub head: u32,
    /// chỉ số ứng viên (một vòng `while` có thể có nhiều ứng viên từ các vế `∧`; chỉ cần MỘT ứng viên qua)
    pub cand: u32,
    /// biến thể: biểu thức tuyến tính theo `Var(local)` / `Var(LEN_BASE + local)` / biến trường (`field_var`)
    pub term: Term,
    /// các biến của `term` (cần biến bóng)
    pub vars: Vec<VarId>,
    /// `true`: do người dùng viết `↓` (hỏng ⇒ E0702); `false`: tự suy từ điều kiện (hỏng ⇒ E0701)
    pub given: bool,
    pub node: gt_ast::NodeId,
    pub span: (u32, u32),
}

/// Thông tin toàn chương trình cho phân tích một thân.
#[derive(Clone, Debug, Default)]
pub struct ProgInfo {
    /// Chỉ M8 điền bảng này cho các hằng nguyên đã kiểm trong vòng lặp.
    pub loop_constants: BTreeMap<String, BTreeMap<gt_ast::NodeId, i128>>,
    pub keys: BTreeMap<gt_ast::NodeId, String>,
    /// theo NodeId của HÀM
    pub pre: BTreeMap<gt_ast::NodeId, Vec<ContractProp>>,
    pub post: BTreeMap<gt_ast::NodeId, Vec<ContractProp>>,
    /// hàm có `⊳` được ĐẢM BẢO kiểm ở mọi lời gọi (chỉ gọi trực tiếp: không thoát qua `FnItem`, không phải thành viên impl của trait)
    pub assume_pre: BTreeSet<gt_ast::NodeId>,
    /// tổng số nguyên tử hợp đồng đã cấp (để đánh số `SITE_BASE`)
    pub contract_atoms: u32,
    /// hàm được mô hình hoá như vị từ không diễn giải (thuần, một đối số, trả `bool`) → chỉ số vị từ
    pub pure_preds: BTreeMap<gt_ast::NodeId, u32>,
    /// theo khoá thân: từng local có kiểu Copy (theo ràng buộc đa hình của hàm)
    pub local_copy: BTreeMap<String, Vec<bool>>,
    /// (khối, thứ tự đối số) của các lời gọi mà đối số là một chỗ có phép chiếu (`s.b`, `*r`, `xs[i]`) kiểu `Copy`
    pub copy_args: BTreeMap<String, BTreeSet<(usize, usize)>>,
    /// theo khoá thân: ứng viên biến thể của từng vòng lặp (M8)
    pub loops: BTreeMap<String, Vec<LoopSpec>>,
    /// biến thể `↓` của hàm (theo NodeId hàm): biểu thức theo `Var(chỉ số tham số)` (M8, đệ quy)
    pub fn_variant: BTreeMap<gt_ast::NodeId, Term>,
    /// ADR-M8-01: ở lời gọi đệ quy đòi `≤` thay vì `<`. Chỉ M8 bật, cho lượt phân tích thứ hai của thân có lời gọi không chứng minh được `<`.
    pub variant_weak: bool,
    /// hàm → số hiệu thành phần liên thông mạnh đệ quy (chỉ hàm đệ quy)
    pub scc: BTreeMap<gt_ast::NodeId, usize>,
    /// R9 §8 (nghiên cứu, rỗng trừ khi bật `set_ret_summary`): khoảng giá trị trả về của hàm nguyên không đệ quy, theo NodeId hàm.
    /// Chỉ dùng ở lời gọi trực tiếp `Callee::Fn` tới đúng hàm đó.
    pub ret_iv: BTreeMap<gt_ast::NodeId, Interval>,
    /// R9 §8: hậu thứ tự của đồ thị gọi (hàm được gọi đứng trước bên gọi); bộ kiểm độc lập duyệt theo thứ tự này để xác nhận tóm
    /// tắt của hàm được gọi trước khi dùng nó. Rỗng trừ khi bật `set_ret_summary`.
    pub ret_order: Vec<gt_ast::NodeId>,
}

#[derive(Clone, Debug, Default)]
pub struct BodyReport {
    pub key: String,
    pub judged: Vec<Judged>,
    /// khối có `Assert` được xoá (chứng minh được)
    pub discharged_blocks: BTreeSet<u32>,
    /// biến zone bị bỏ do vượt `ZONE_MAX_VARS` (N0605)
    pub zone_dropped: Vec<String>,
    /// hết ngân sách bước: quan hệ bị bỏ (N0605)
    pub budget_exhausted: bool,
    /// ICE: bộ kiểm hậu-điểm-cố-định thất bại
    pub ice: Option<String>,
    /// narrowing bị bỏ vì không qua kiểm hậu-điểm-cố-định
    pub narrowing_rejected: bool,
    /// KHẲNG ĐỊNH TƯỜNG MINH (M7 → M8): đầu vòng lặp (chỉ số khối) có biến thể mà KHÔNG có cạnh lùi khả thi tới nó (vòng lặp chạy tối đa một lượt). Chỉ khi đầu vòng
    /// nằm ở đây thì tập nghĩa vụ biến thể RỖNG mới được gt-term coi là hợp lệ; rỗng mà không có khẳng định ⇒ từ chối (ADR: tập rỗng/bị cắt không phải bằng chứng).
    pub no_back_edge_heads: BTreeSet<u32>,
}

/// CHỈ TEST (cơ chế chèn lỗi như `set_select_impl_first_for_test`): nuốt MỌI nghĩa vụ biến thể (mô phỏng "nghĩa vụ bị mất/cắt") để kiểm gt-term KHÔNG coi tập rỗng là đã chứng minh.
static DROP_VARIANT_FOR_TEST: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn set_drop_variant_obligations_for_test(on: bool) {
    DROP_VARIANT_FOR_TEST.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §1 (nghiên cứu, MẶC ĐỊNH TẮT): sau `q ← x / c` (c hằng ≥ 2, x ≥ 0) thêm hai sự kiện tuyến tính chặt `c·q ≤ x ≤ c·q + c − 1`.
/// Zone chỉ giữ hệ số đơn vị nên trước đây mất. Xem `docs/research/R9_SURVEY_KEPT_CHECKS.md` §5, §7.
static DIV_FACTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bật/tắt R9 §1 (chỉ cho thử nghiệm).
pub fn set_div_facts(on: bool) {
    DIV_FACTS.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §2 (NGHIÊN CỨU, mặc định TẮT): ghi qua con trỏ `(*s)[i] ← v` / `(*s).f ← v` KHÔNG gán lại chính `s` (độ dài nằm trong con trỏ béo `s`,
/// không nằm trong vùng được trỏ). Trước đây mọi `Assign` đều tăng `assigns[s]`, nên tham số lát bị ghi qua `*s` mất tư cách "gốc không bao giờ
/// bị gán lại" ⇒ tái mượn `&*s` (vd. đối số của `s.len()`) nhận nguyên tử độ dài RIÊNG, không nối được với `len(*s)` của check chỉ số.
/// Bật: chỉ đếm phép gán vào local TRẦN (đúng như chú thích của `assigns` nói) khi tìm gốc tái mượn. Xem `docs/research/R9_SURVEY_KEPT_CHECKS.md` §8.
/// VẪN TẮT mặc định (2026-12-20): bật cờ này (một mình cũng vậy) thì vòng Fisher–Yates của `lib/random` (`shuffle`) bị E0702 oan; xem
/// `docs/research/R9_SURVEY_KEPT_CHECKS.md` §14.
static DEREF_WRITE_LEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bật/tắt R9 §2 (chỉ cho thử nghiệm).
pub fn set_deref_write_len(on: bool) {
    DEREF_WRITE_LEN.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §3 (NGHIÊN CỨU, MẶC ĐỊNH BẬT từ 2026-12-20, anh Giang duyệt): `v := y + r` với `r` là tổng các biến khác (hệ số ±1) và hằng. Zone chỉ biểu diễn `v − y ≤ c` với hằng
/// `c`, nên trước đây phép gán nhiều biến làm `v` mất mọi quan hệ (vd. `mid ≔ lo + w` quên `mid ≥ lo + 1` dù `w ≥ 1`). Bật: với từng biến
/// `y` hệ số +1 trong vế phải (và `v` không có mặt ở vế phải) thêm `v − y ∈ khoảng(r)` (tuyến tính hoá theo khoảng, Miné 2006). Giá trị là
/// số học toán học (đường tràn đã abort) và `r` dùng khoảng của trạng thái TRƯỚC phép gán ⇒ chỉ thêm sự thật đúng. Xem `R9_SURVEY_KEPT_CHECKS.md` §9.
/// MẶC ĐỊNH BẬT từ 2026-12-20 (anh Giang duyệt); tắt bằng setter để đo/đối chứng.
static SUM_REL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Bật/tắt R9 §3 (chỉ cho thử nghiệm).
pub fn set_sum_rel(on: bool) {
    SUM_REL.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §3 có đang bật không.
#[must_use]
pub fn sum_rel_on() -> bool {
    SUM_REL.load(std::sync::atomic::Ordering::SeqCst)
}

/// R9 §3b (NGHIÊN CỨU, MẶC ĐỊNH BẬT từ 2026-12-20, anh Giang duyệt): thế biểu thức nhiều biến vừa gán vào sự kiện (xem `subst_fact`).
/// MẶC ĐỊNH BẬT từ 2026-12-20 (anh Giang duyệt); tắt bằng setter để đo/đối chứng.
static FACT_SUBST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Bật/tắt R9 §3b (chỉ cho thử nghiệm).
pub fn set_fact_subst(on: bool) {
    FACT_SUBST.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §5 (NGHIÊN CỨU, MẶC ĐỊNH BẬT từ 2026-12-20, anh Giang duyệt): gấp hằng logic trong mục tiêu nghĩa vụ trước khi chứng minh (xem `Prop::folded`). Tiền điều
/// kiện `a ∧ b ∧ c ∧ d` hạ qua `∧` ngắn mạch thành `(¬a ∧ false) ∨ ...`; với 4 vế, phủ định của nó có 2·3·4·4 = 96 ca DNF > `MAX_CASES` = 64
/// nên kernel không dịch được và nghĩa vụ bị hạ thành N0901 dù giả thiết suy ra mục tiêu. Dạng gấp tương đương ⇒ không đổi tính đúng đắn.
/// MẶC ĐỊNH BẬT từ 2026-12-20 (anh Giang duyệt); tắt bằng setter để đo/đối chứng.
static GOAL_FOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Bật/tắt R9 §5 (chỉ cho thử nghiệm).
pub fn set_goal_fold(on: bool) {
    GOAL_FOLD.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §6 (NGHIÊN CỨU, mặc định TẮT): theo dõi độ dài của một `Vec` cục bộ qua `Vec::new`/`push`/`reserve`/`truncate`/`len` và nối nó với
/// độ dài lát của `as_slice`/`as_mut_slice`. `Vec` luôn bị mượn `&!` khi `push` nên trước đây độ dài bị bỏ hoàn toàn; hai `Vec` được
/// `push` song song không chứng minh được bằng nhau. Chỉ theo dõi `Vec` mà MỌI lần xuất hiện nằm trong mẫu cú pháp đóng (xem
/// `vec_len_scan`): được tạo đúng một lần bằng `Vec::new`, và mọi tham chiếu tới nó là biến tạm gán một lần chỉ dùng làm đối số đầu của
/// một phép `Vec` đã mô hình hoá. Ngoài mẫu ⇒ không theo dõi (fail-closed). Độ dài là `LEN_BASE + v`, chỉ sống trong zone (không sự kiện).
/// VẪN TẮT mặc định (2026-12-20): bật thì sắp xếp mảng RỖNG bị E0603 oan (`s.len()` gọi qua tái mượn không nối với độ dài
/// `Vec` mà `as_slice` truyền sang, nên thân vòng `j < s.len()` tưởng tới được); xem `R9_SURVEY_KEPT_CHECKS.md` §14.
static VEC_LEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bật/tắt R9 §6 (chỉ cho thử nghiệm).
pub fn set_vec_len(on: bool) {
    VEC_LEN.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Cờ R9 §6 đang bật? (bộ kiểm độc lập `gt-invcheck` dùng để bật mô hình độ dài `Vec` của RIÊNG nó)
#[must_use]
pub fn vec_len_on() -> bool {
    VEC_LEN.load(std::sync::atomic::Ordering::SeqCst)
}

/// R9 §6b (NGHIÊN CỨU, MẶC ĐỊNH BẬT từ 2026-12-20, anh Giang duyệt): phép hợp `Env::join` đưa cận suy từ khoảng (`x − y ≤ hi(x) − lo(y)`) vào zone của mỗi phía trước khi
/// hợp, để `x = y` sống qua đầu vòng khi cả hai được khởi tạo bằng hằng riêng rẽ (`μx ≔ 0; μy ≔ 0`, hai `Vec::new`). Chỉ thêm sự thật đúng.
/// MẶC ĐỊNH BẬT từ 2026-12-20 (anh Giang duyệt); tắt bằng setter để đo/đối chứng.
static JOIN_IV: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Bật/tắt R9 §6b (chỉ cho thử nghiệm).
pub fn set_join_iv(on: bool) {
    JOIN_IV.store(on, std::sync::atomic::Ordering::SeqCst);
}

#[must_use]
pub fn join_iv_on() -> bool {
    JOIN_IV.load(std::sync::atomic::Ordering::Relaxed)
}

/// R9 §8: tóm tắt khoảng giá trị trả về của hàm (MẶC ĐỊNH BẬT từ 2026-12-20, anh Giang duyệt).
/// MẶC ĐỊNH BẬT từ 2026-12-20 (anh Giang duyệt); tắt bằng setter để đo/đối chứng.
static RET_SUMMARY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Bật/tắt R9 §8 (chỉ cho thử nghiệm).
pub fn set_ret_summary(on: bool) {
    RET_SUMMARY.store(on, std::sync::atomic::Ordering::SeqCst);
}

#[must_use]
pub fn ret_summary_on() -> bool {
    RET_SUMMARY.load(std::sync::atomic::Ordering::Relaxed)
}

/// R9 §7: thu gọn biểu thức tuyến tính quá cỡ thành `c ± v₁ ± …` thay vì bỏ định nghĩa (MẶC ĐỊNH BẬT từ 2026-12-20, anh Giang duyệt).
/// MẶC ĐỊNH BẬT từ 2026-12-20 (anh Giang duyệt); tắt bằng setter để đo/đối chứng.
static LIN_COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Bật/tắt R9 §7 (chỉ cho thử nghiệm).
pub fn set_lin_compact(on: bool) {
    LIN_COMPACT.store(on, std::sync::atomic::Ordering::SeqCst);
}

#[must_use]
pub fn lin_compact_on() -> bool {
    LIN_COMPACT.load(std::sync::atomic::Ordering::Relaxed)
}

/// R9 §7: một số hạng sắp quá cỡ (`> MAX_DEF_NODES / 2` nút) mà tuyến tính (`env::lin`: hệ số ±1, ≤ 4 biến, hằng `I256`
/// cộng có kiểm tràn) được dựng lại thành `c ± v₁ ± …`. Bằng nhau trên ℤ nên mọi định nghĩa/flag dựng từ nó giữ nguyên nghĩa;
/// không tuyến tính hay cờ tắt ⇒ trả lại nguyên vẹn (rồi bị bỏ như trước nếu quá cỡ).
fn compact_term(t: Term) -> Term {
    if !lin_compact_on() || term_nodes(&t) <= MAX_DEF_NODES / 2 {
        return t;
    }
    let Some(l) = crate::env::lin(&t) else {
        return t;
    };
    let mut out = Term::Int(l.c);
    for (s, v) in l.vars {
        out = if s > 0 {
            Term::add(out, Term::Var(v))
        } else {
            Term::sub(out, Term::Var(v))
        };
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VecOp {
    New,
    Push,
    Reserve,
    Len,
    AsSlice,
    Truncate,
}

fn vec_op_of(key: &str) -> Option<VecOp> {
    let rest = key.strip_prefix("$prelude::Vec<")?;
    match rest.rsplit("::").next()? {
        "new" => Some(VecOp::New),
        "push" => Some(VecOp::Push),
        "reserve" => Some(VecOp::Reserve),
        "len" => Some(VecOp::Len),
        "as_slice" | "as_mut_slice" => Some(VecOp::AsSlice),
        "truncate" => Some(VecOp::Truncate),
        _ => None,
    }
}

fn place_locals(p: &gt_mir::Place, out: &mut Vec<usize>) {
    out.push(p.local.index());
    for e in &p.projection {
        match e {
            PlaceElem::Index(l) => out.push(l.index()),
            PlaceElem::Subslice { from, to } => {
                out.push(from.index());
                if let Some(t) = to {
                    out.push(t.index());
                }
            }
            _ => {}
        }
    }
}

fn op_locals(o: &Operand, out: &mut Vec<usize>) {
    if let Operand::Copy(p) | Operand::Move(p) = o {
        place_locals(p, out);
    }
}

fn rv_locals(rv: &Rvalue, out: &mut Vec<usize>) {
    match rv {
        Rvalue::Use(o)
        | Rvalue::Repeat(o, _)
        | Rvalue::Cast(o, _)
        | Rvalue::CastFits(o, _)
        | Rvalue::UnaryOp(_, o) => op_locals(o, out),
        Rvalue::Ref(_, _, p) | Rvalue::Len(p) | Rvalue::Discriminant(p) => place_locals(p, out),
        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
            op_locals(a, out);
            op_locals(b, out);
        }
        Rvalue::Aggregate(_, os) => os.iter().for_each(|o| op_locals(o, out)),
    }
}

fn assert_locals(k: &gt_mir::AssertKind, out: &mut Vec<usize>) {
    use gt_mir::AssertKind as K;
    match k {
        K::Overflow(_, a, b) => {
            op_locals(a, out);
            op_locals(b, out);
        }
        K::OverflowNeg(a) | K::DivisionByZero(a) | K::RemainderByZero(a) => op_locals(a, out),
        K::IndexOutOfBounds { len, index } => {
            op_locals(len, out);
            op_locals(index, out);
        }
        K::SliceRange { from, to, len } => {
            op_locals(from, out);
            op_locals(to, out);
            op_locals(len, out);
        }
        K::CastLossy { value, .. } => op_locals(value, out),
        K::Precondition | K::Postcondition | K::Invariant | K::Fuel => {}
    }
}

/// R9 §6: các `Vec` cục bộ theo dõi được độ dài và biến tạm tham chiếu tới chúng (tạm → `Vec`). Rỗng khi cờ tắt.
fn vec_len_scan(
    body: &Body,
    ops: &BTreeMap<gt_ast::NodeId, VecOp>,
) -> (BTreeSet<usize>, BTreeMap<usize, usize>) {
    let mut vecs = BTreeSet::new();
    let mut refs = BTreeMap::new();
    if !VEC_LEN.load(std::sync::atomic::Ordering::SeqCst) {
        return (vecs, refs);
    }
    let op_of = |c: &gt_mir::Callee| match c {
        gt_mir::Callee::Fn { node, .. } => ops.get(node).copied(),
        _ => None,
    };
    let nl = body.locals.len();
    // ứng viên: đích trần của đúng một lời gọi `Vec::new`, không phải tham số
    let mut news = vec![0u32; nl];
    for bb in &body.blocks {
        if let Some(Terminator {
            kind: TerminatorKind::Call { callee, dest, .. },
            ..
        }) = &bb.terminator
            && op_of(callee) == Some(VecOp::New)
            && dest.projection.is_empty()
        {
            news[dest.local.index()] += 1;
        }
    }
    let mut cand: BTreeSet<usize> = (0..nl)
        .filter(|&l| news[l] == 1 && !matches!(body.locals[l].kind, LocalKind::Arg(_)))
        .collect();
    // biến tạm `t = &v` / `&!v` (place trần), mỗi tạm được ghi đúng một lần trong cả thân
    let mut writes = vec![0u32; nl];
    for bb in &body.blocks {
        for st in &bb.statements {
            if let StatementKind::Assign(p, rv) = &st.kind {
                writes[p.local.index()] += 1;
                if p.projection.is_empty()
                    && let Rvalue::Ref(_, _, q) = rv
                    && q.projection.is_empty()
                    && cand.contains(&q.local.index())
                {
                    refs.insert(p.local.index(), q.local.index());
                }
            }
        }
        if let Some(Terminator {
            kind: TerminatorKind::Call { dest, .. },
            ..
        }) = &bb.terminator
        {
            writes[dest.local.index()] += 1;
        }
    }
    let mut bad: BTreeSet<usize> = BTreeSet::new();
    for (t, v) in &refs {
        if writes[*t] != 1 || matches!(body.locals[*t].kind, LocalKind::Arg(_)) {
            bad.insert(*v);
        }
    }
    let watched = |l: usize| cand.contains(&l) || refs.contains_key(&l);
    // mọi lần xuất hiện khác của `v` hoặc tạm của nó ⇒ `v` không theo dõi
    let flag = |ls: &[usize], bad: &mut BTreeSet<usize>| {
        for l in ls {
            if cand.contains(l) {
                bad.insert(*l);
            } else if let Some(v) = refs.get(l) {
                bad.insert(*v);
            }
        }
    };
    for bb in &body.blocks {
        for st in &bb.statements {
            let mut ls = Vec::new();
            match &st.kind {
                StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_)
                | StatementKind::Nop => {}
                StatementKind::FakeRead(_, p) => {
                    if !(p.projection.is_empty() && cand.contains(&p.local.index())) {
                        place_locals(p, &mut ls);
                    }
                }
                StatementKind::Wipe(p) => place_locals(p, &mut ls),
                StatementKind::Assign(p, rv) => {
                    let is_ref = p.projection.is_empty()
                        && matches!(rv, Rvalue::Ref(_, _, q) if q.projection.is_empty()
                            && refs.get(&p.local.index()) == Some(&q.local.index()));
                    if !is_ref {
                        place_locals(p, &mut ls);
                        rv_locals(rv, &mut ls);
                    }
                }
            }
            flag(&ls, &mut bad);
        }
        let Some(term) = &bb.terminator else { continue };
        let mut ls = Vec::new();
        match &term.kind {
            TerminatorKind::Goto(_) | TerminatorKind::Return | TerminatorKind::Unreachable => {}
            TerminatorKind::SwitchInt { discr, .. } => op_locals(discr, &mut ls),
            TerminatorKind::Assert { cond, kind, .. } => {
                op_locals(cond, &mut ls);
                assert_locals(kind, &mut ls);
            }
            TerminatorKind::Drop { place, .. } => {
                if !(place.projection.is_empty() && watched(place.local.index())) {
                    place_locals(place, &mut ls);
                }
            }
            TerminatorKind::Call {
                callee, args, dest, ..
            } => {
                if let gt_mir::Callee::Value(o) = callee {
                    op_locals(o, &mut ls);
                }
                let op = op_of(callee);
                let new_dest = op == Some(VecOp::New)
                    && dest.projection.is_empty()
                    && cand.contains(&dest.local.index());
                if !new_dest {
                    place_locals(dest, &mut ls);
                }
                for (i, a) in args.iter().enumerate() {
                    let recv = i == 0
                        && matches!(op, Some(o) if o != VecOp::New)
                        && matches!(a, Operand::Copy(p) | Operand::Move(p)
                            if p.projection.is_empty() && refs.contains_key(&p.local.index()));
                    if !recv {
                        op_locals(a, &mut ls);
                    }
                }
            }
        }
        flag(&ls, &mut bad);
    }
    cand.retain(|v| !bad.contains(v));
    refs.retain(|_, v| cand.contains(v));
    vecs.extend(cand);
    (vecs, refs)
}

/// R3-a §7 (NGHIÊN CỨU, mặc định TẮT, chỉ cho CÔNG CỤ ĐO `r3a_infer`): giả thiết của nghĩa vụ kèm thêm khoảng và cận zone giữa biến của mục
/// tiêu và các THAM SỐ (giá trị nguyên, độ dài lát). Mặc định `hyps_for` chỉ giữ cận giữa các biến của mục tiêu, nên quan hệ kiểu
/// `k < a.len()` (a là tham số) bị cắt khi mục tiêu là `k < b.len()`, và suy ngược không thấy được `a.len() ≤ b.len()`. Chỉ THÊM sự thật
/// đúng của trạng thái M7 ⇒ không đổi tính đúng đắn; có thể làm nghĩa vụ to hơn.
static ABDUCT_PARAMS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bật/tắt R3-a §7 (chỉ cho công cụ đo).
pub fn set_abduct_params(on: bool) {
    ABDUCT_PARAMS.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// R9 §1 có đang bật không.
#[must_use]
pub fn div_facts_on() -> bool {
    DIV_FACTS.load(std::sync::atomic::Ordering::SeqCst)
}

/// R3-a (CHỈ ĐỂ ĐO, tắt mặc định): coi tiền điều kiện có đối số `&!` (cả local, không chiếu) là kiểm
/// được lúc chạy, như thể điểm gọi mượn lại chung (`&`) đối số đó để gọi hợp đồng. Chưa hạ thật:
/// bật cờ này chỉ để đếm số check sẽ bớt, KHÔNG dùng để sinh mã.
static UNIQUE_PRE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bật/tắt cờ đo R3-a cho đối số `&!` (chỉ cho thử nghiệm).
pub fn set_unique_pre(on: bool) {
    UNIQUE_PRE.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// Cờ đo R3-a cho đối số `&!` có đang bật không.
#[must_use]
pub fn unique_pre_on() -> bool {
    UNIQUE_PRE.load(std::sync::atomic::Ordering::SeqCst)
}

fn ity(t: &GTy) -> Option<Ty> {
    match t {
        GTy::Int(it) => Some(Ty::new(it.bits(), it.signed())),
        _ => None,
    }
}

fn i256_of_bits(bits: u128, ty: gt_types::IntTy) -> I256 {
    // `Const::Int.bits` là mẫu bit bù hai đã cắt theo độ rộng
    if ty.signed() {
        let w = ty.bits();
        if w == 128 {
            I256::from_i128(bits as i128)
        } else if (bits >> (w - 1)) & 1 == 1 {
            I256::from_i128(bits as i128 - (1i128 << w))
        } else {
            I256::from_u128(bits)
        }
    } else {
        I256::from_u128(bits)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Def {
    Int {
        t: Term,
    },
    Bool {
        p: Prop,
    },
    Chk {
        res: Term,
        flag: Prop,
    },
    /// biến tạm là `&x` (tham chiếu chia sẻ tới local trần `x`)
    RefOf(usize),
    /// biến TẠM là tham chiếu lát dài `t` (ADR-M8-12): `x.d.len()` mượn `x.d` vào một tạm chết ngay sau lời gọi, nguyên tử độ dài của tạm chết theo
    Len {
        t: Term,
    },
}

impl Def {
    /// local mà định nghĩa tham chiếu (qua biến, nguyên tử độ dài hay nguyên tử bool)
    fn locals(&self) -> Vec<usize> {
        let mut vs = Vec::new();
        let mut at = Vec::new();
        match self {
            Def::Int { t } | Def::Len { t } => t.vars(&mut vs),
            Def::Bool { p } => p.vars(&mut vs, &mut at),
            Def::Chk { res, flag } => {
                res.vars(&mut vs);
                flag.vars(&mut vs, &mut at);
            }
            Def::RefOf(l) => return vec![*l],
        }
        vs.extend(at);
        vs.iter().filter_map(|v| Ctx::stamp_local(*v)).collect()
    }
}

/// Định nghĩa không đổi sau khi ghi, nên các trạng thái dùng chung: chép trạng thái chỉ chép con trỏ, không chép biểu thức dài.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Defs {
    map: BTreeMap<usize, Arc<DefNode>>,
    /// local → số định nghĩa đang nhắc nó. `purge` chạy ở MỖI phép gán; local không ai nhắc thì khỏi duyệt cả bảng (FB-QUAD-1: hàm dài chậm bậc hai).
    uses: BTreeMap<usize, usize>,
}

/// Một định nghĩa kèm các local nó nhắc (tính một lần lúc ghi).
#[derive(Debug, PartialEq, Eq)]
struct DefNode {
    def: Def,
    locals: Box<[usize]>,
}

impl Defs {
    fn get(&self, l: &usize) -> Option<&Def> {
        self.map.get(l).map(|d| &d.def)
    }

    fn insert(&mut self, l: usize, d: Def) {
        let locals = d.locals().into_boxed_slice();
        self.put(l, Arc::new(DefNode { def: d, locals }));
    }

    fn put(&mut self, l: usize, node: Arc<DefNode>) {
        self.remove(&l);
        for x in &node.locals {
            *self.uses.entry(*x).or_insert(0) += 1;
        }
        self.map.insert(l, node);
    }

    fn remove(&mut self, l: &usize) {
        let Some(old) = self.map.remove(l) else {
            return;
        };
        for x in &old.locals {
            if let Some(n) = self.uses.get_mut(x) {
                *n -= 1;
                if *n == 0 {
                    self.uses.remove(x);
                }
            }
        }
    }

    /// khoá của các định nghĩa nhắc tới `l`
    fn mentioning(&self, l: usize) -> Vec<usize> {
        if !self.uses.contains_key(&l) {
            return Vec::new();
        }
        self.map
            .iter()
            .filter(|(_, d)| d.locals.contains(&l))
            .map(|(k, _)| *k)
            .collect()
    }

    fn iter(&self) -> impl Iterator<Item = (&usize, &Def)> {
        self.map.iter().map(|(l, d)| (l, &d.def))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct AState {
    env: Env,
    /// điều kiện đường đi (chỉ ghi khi `Ctx.record_pc`, dùng để trích mệnh đề hợp đồng)
    pc: Vec<Prop>,
    /// A2 bước 2 (ADR-P2-05): mệnh đề số học tuyến tính ĐÚNG tại điểm này mà khoảng/zone không giữ được (điều kiện nhánh, assert, hợp đồng).
    /// Chỉ nhắc local nguyên không bị mượn `&!` (và độ dài slice của chúng); bị xoá cùng lúc với `defs` khi một local nó nhắc bị gán lại/hết sống;
    /// điểm hợp/mở rộng = GIAO (đúng ở mọi đường tới).
    facts: Vec<Arc<Prop>>,
    /// `defs[l]` = biểu thức toán học bằng giá trị HIỆN TẠI của `l`; bị xoá ngay khi một local nó tham chiếu bị gán lại
    defs: Defs,
}

impl AState {
    fn merge_meta(&self, o: &AState, env: Env, synth: bool) -> AState {
        // một định nghĩa đúng ở CẢ HAI trạng thái thì đúng ở trạng thái hợp
        let mut defs = Defs::default();
        for (k, d) in &self.defs.map {
            if o.defs.map.get(k) == Some(d) {
                defs.put(*k, d.clone());
            }
        }
        // cờ bool có định nghĩa KHÁC nhau ở hai đường (lối tắt `a ∧ b` / `a ∨ b`) ⇒ thử dựng một định nghĩa đúng ở CẢ HAI;
        // chỉ ở phép HỢP, không ở widening (widening phải bảo đảm dừng: định nghĩa ở đầu vòng chỉ được rụng, không được lớn lên)
        if synth {
            for (k, d) in self.defs.iter() {
                if let (Def::Bool { p: p1 }, Some(Def::Bool { p: p2 })) = (d, o.defs.get(k))
                    && p1 != p2
                    && let Some(pd) = synth_bool_def(self, o, *k, p1, p2)
                {
                    defs.insert(*k, Def::Bool { p: pd });
                }
                // vòng lặp: lượt đầu biết `x = n` nên ghi `n - 1`, lượt sau ghi `x - 1`. Giữ dạng đúng ở CẢ HAI phía (dạng cũ trước, để ổn định)
                if let Some(e) = o.defs.get(k)
                    && e != d
                    && !defs.map.contains_key(k)
                {
                    if value_def_equiv(&o.env, e, d) {
                        defs.insert(*k, d.clone());
                    } else if value_def_equiv(&self.env, d, e) {
                        defs.insert(*k, e.clone());
                    }
                }
            }
        }
        let facts = self
            .facts
            .iter()
            .filter(|f| o.facts.contains(f))
            .cloned()
            .collect();
        AState {
            env,
            pc: Vec::new(),
            facts,
            defs,
        }
    }

    fn join(&self, o: &AState) -> AState {
        self.join_with(o, true)
    }

    fn join_with(&self, o: &AState, tighten: bool) -> AState {
        if self.env.is_dead() {
            return o.clone();
        }
        if o.env.is_dead() {
            return self.clone();
        }
        self.merge_meta(o, self.env.join_with(&o.env, tighten), true)
    }

    fn widen(&self, new: &AState, th: &[I256], tighten: bool) -> AState {
        if self.env.is_dead() {
            return new.clone();
        }
        if new.env.is_dead() {
            return self.clone();
        }
        self.merge_meta(new, self.env.widen_with(&new.env, th, tighten), false)
    }
}

/// `st` bảo đảm `l ⇔ p` khi `l` có định nghĩa `Def::Bool q` ở `st` và môi trường chứng được `q ⇒ p` lẫn `¬q ⇒ ¬p`.
fn bool_def_equiv(st: &AState, l: usize, p: &Prop) -> bool {
    let Some(Def::Bool { p: q }) = st.defs.get(&l) else {
        return false;
    };
    if q == p {
        return true;
    }
    for pos in [true, false] {
        let mut e = st.env.clone();
        e.assume(q, pos);
        if e.is_dead() {
            continue;
        }
        if e.eval_prop(p) != if pos { Tri::Yes } else { Tri::No } {
            return false;
        }
    }
    true
}

/// Dưới `env`, một giá trị có định nghĩa `have` (`Int`/`Chk`) cũng có định nghĩa `want`: cùng giá trị, và cờ tràn chắc chắn giống nhau.
fn value_def_equiv(env: &Env, have: &Def, want: &Def) -> bool {
    let same =
        |a: &Term, b: &Term| a == b || env.eval_prop(&Prop::Eq(a.clone(), b.clone())) == Tri::Yes;
    match (have, want) {
        (Def::Int { t: a }, Def::Int { t: b }) | (Def::Len { t: a }, Def::Len { t: b }) => {
            same(a, b)
        }
        (Def::Chk { res: a, flag: p }, Def::Chk { res: b, flag: q }) => {
            let known = env.eval_prop(p);
            same(a, b) && (p == q || known != Tri::Maybe && known == env.eval_prop(q))
        }
        // `Bool` có phép so riêng (`bool_def_equiv`); hai loại khác nhau không bao giờ là một định nghĩa
        (
            Def::Int { .. } | Def::Chk { .. } | Def::Bool { .. } | Def::RefOf(_) | Def::Len { .. },
            _,
        ) => false,
    }
}

/// `out` bảo đảm định nghĩa `d` của `l`: bằng hệt, hoặc (định nghĩa bool) tương đương dưới môi trường của `out`.
fn def_holds(out: &AState, l: usize, d: &Def) -> bool {
    let Some(x) = out.defs.get(&l) else {
        return false;
    };
    std::ptr::eq(x, d)
        || x == d
        || matches!(d, Def::Bool { p } if bool_def_equiv(out, l, p))
        || value_def_equiv(&out.env, x, d)
}

/// Dựng định nghĩa chung cho cờ `l` từ hai định nghĩa khác nhau `p1` (ở `a`) và `p2` (ở `b`), dùng các "lính gác" là định nghĩa bool
/// GIỐNG HỆT ở cả hai trạng thái (điều kiện lối tắt, vd `_5 = i < n`). Mỗi ứng viên được KIỂM ở cả hai trạng thái (`bool_def_equiv`).
fn synth_bool_def(a: &AState, b: &AState, l: usize, p1: &Prop, p2: &Prop) -> Option<Prop> {
    let mut guards: Vec<Prop> = Vec::new();
    for (k, d) in a.defs.iter() {
        if *k != l
            && let Def::Bool { p: g } = d
            && b.defs.get(k) == Some(d)
            && !guards.contains(g)
        {
            guards.push(g.clone());
        }
    }
    // p1/p2 trước: điểm hợp lặp lại với trạng thái cũ phải ỔN ĐỊNH (giữ nguyên định nghĩa cũ nếu nó vẫn đúng ở trạng thái mới)
    let mut cands: Vec<Prop> = vec![p1.clone(), p2.clone()];
    for g in &guards {
        for x in [p1, p2] {
            for gg in [g.clone(), g.clone().not()] {
                cands.push(syn_and(gg.clone(), x.clone()));
                cands.push(syn_or(gg, x.clone()));
            }
        }
    }
    cands.push(syn_or(p1.clone(), p2.clone()));
    cands.push(syn_and(p1.clone(), p2.clone()));
    let mut seen: Vec<Prop> = Vec::new();
    for c in cands {
        if prop_size(&c) > SYNTH_MAX_NODES || seen.contains(&c) {
            continue;
        }
        if bool_def_equiv(a, l, &c) && bool_def_equiv(b, l, &c) {
            return Some(c);
        }
        seen.push(c);
    }
    None
}

/// Cỡ tối đa của một định nghĩa bool dựng ở điểm hợp (bảo đảm điểm cố định dừng: số định nghĩa có thể là hữu hạn).
const SYNTH_MAX_NODES: usize = 12;

fn prop_size(p: &Prop) -> usize {
    match p {
        Prop::And(v) | Prop::Or(v) => 1 + v.iter().map(prop_size).sum::<usize>(),
        Prop::Not(q) => 1 + prop_size(q),
        Prop::Forall(_, q) | Prop::Exists(_, q) => 1 + prop_size(q),
        _ => 1,
    }
}

fn syn_and(x: Prop, y: Prop) -> Prop {
    match (&x, &y) {
        (Prop::False, _) | (_, Prop::False) => Prop::False,
        _ if x == y => x,
        _ => Prop::and(vec![x, y]),
    }
}

fn syn_or(x: Prop, y: Prop) -> Prop {
    match (x, y) {
        (Prop::True, _) | (_, Prop::True) => Prop::True,
        (Prop::False, z) | (z, Prop::False) => z,
        (x, y) if x == y => x,
        (x, y) => {
            let mut v = Vec::new();
            for z in [x, y] {
                match z {
                    Prop::Or(w) => v.extend(w),
                    z => v.push(z),
                }
            }
            Prop::Or(v)
        }
    }
}

struct Ctx<'a> {
    /// GÓI 8 S0g(i): đặt khi một nguyên tử "không biểu diễn được" ra ngoài miền (≥ UNREP_SLOTS-1 hợp đồng trên một lời gọi). Thân khi đó được báo ICE (E9901) thay vì panic.
    unrep_ice: std::cell::Cell<bool>,
    body: &'a Body,
    nl: usize,
    itys: Vec<Option<Ty>>,
    /// bị mượn `&!` ở đâu đó ⇒ không theo dõi
    aliased: Vec<bool>,
    zvars: Vec<VarId>,
    zone_dropped: Vec<String>,
    slice_atom: BTreeMap<usize, VarId>,
    array_len: BTreeMap<usize, u64>,
    thresholds: Vec<I256>,
    rpo: Vec<BasicBlock>,
    rpo_pos: Vec<usize>,
    len_callee: BTreeSet<gt_ast::NodeId>,
    /// R9 §6: phép `Vec` đã mô hình hoá, `Vec` theo dõi được độ dài (biến `LEN_BASE + v`), tạm tham chiếu → `Vec`
    vec_ops: BTreeMap<gt_ast::NodeId, VecOp>,
    vec_len: BTreeSet<usize>,
    vec_ref: BTreeMap<usize, usize>,
    /// đích TẠM của `/`, `%` số nguyên (ADR-M8-08)
    quotients: BTreeSet<usize>,
    info: &'a ProgInfo,
    record_pc: bool,
    /// đầu vòng → [(biến gốc, biến bóng)] (M8)
    ghosts: BTreeMap<usize, Vec<(VarId, VarId)>>,
    /// đầu vòng → ứng viên biến thể
    specs: BTreeMap<usize, Vec<LoopSpec>>,
    /// số lần gán tĩnh của mỗi local (không tính ràng buộc tham số)
    assigns: Vec<u32>,
    /// biến trường được theo dõi (khai báo ở `init`) và kiểu nguyên của chúng; theo local sở hữu
    fvars: BTreeMap<VarId, Ty>,
    fvars_of: BTreeMap<usize, Vec<VarId>>,
}

fn loc_id(block: usize, stmt: usize) -> u32 {
    (block as u32)
        .saturating_mul(2048)
        .saturating_add(stmt as u32 + 1)
        .min(u32::MAX - 1)
}

impl<'a> Ctx<'a> {
    fn new(body: &'a Body, info: &'a ProgInfo, use_zone: bool) -> Ctx<'a> {
        let keys = &info.keys;
        let nl = body.locals.len();
        let itys: Vec<Option<Ty>> = body.locals.iter().map(|d| ity(&d.ty)).collect();
        let mut aliased = vec![false; nl];
        // chính BIẾN `l` bị mượn `&!l` (place trần, không qua `*`): con trỏ có thể ghi đè cả tham chiếu lát `l` (đổi độ dài). Tái mượn `&!*l`/`&!(*l)[i]`
        // chỉ mượn phần ĐƯỢC TRỎ nên không đổi độ dài của chính `l` (độ dài nằm trong con trỏ béo, không nằm trong vùng được trỏ).
        let mut self_borrowed = vec![false; nl];
        for b in &body.borrows {
            if b.kind == BorrowKind::Unique {
                aliased[b.place.local.index()] = true;
                if b.place.projection.is_empty() {
                    self_borrowed[b.place.local.index()] = true;
                }
            }
        }
        // địa chỉ của local có thể lộ ra qua con trỏ thô/hàm; MIR M5 chỉ lộ qua `Ref`: mọi `Ref` Unique đã ở trên
        let mut slice_atom = BTreeMap::new();
        let mut array_len = BTreeMap::new();
        // số lần gán tĩnh của mỗi local (Assign vào local trần + đích của Call); tham số = 0 lần gán thêm
        let mut assigns = vec![0u32; nl];
        // R9 §2: số lần gán vào local TRẦN (không qua `*`/trường), chỉ dùng để tìm gốc tái mượn khi cờ bật
        let mut rebinds = vec![0u32; nl];
        let mut reborrow: BTreeMap<usize, usize> = BTreeMap::new();
        for bb in &body.blocks {
            for st in &bb.statements {
                if let StatementKind::Assign(p, rv) = &st.kind {
                    assigns[p.local.index()] += 1;
                    if p.projection.is_empty() {
                        rebinds[p.local.index()] += 1;
                    }
                    if p.projection.is_empty() {
                        match rv {
                            Rvalue::Ref(_, _, q)
                                if matches!(q.projection.as_slice(), [PlaceElem::Deref]) =>
                            {
                                reborrow.insert(p.local.index(), q.local.index());
                            }
                            Rvalue::Use(Operand::Copy(q) | Operand::Move(q))
                                if q.projection.is_empty() =>
                            {
                                reborrow.insert(p.local.index(), q.local.index());
                            }
                            _ => {}
                        }
                    }
                }
            }
            if let Some(Terminator {
                kind: TerminatorKind::Call { dest, .. },
                ..
            }) = &bb.terminator
            {
                assigns[dest.local.index()] += 1;
                rebinds[dest.local.index()] += 1;
            }
        }
        let root_count: &[u32] = if DEREF_WRITE_LEN.load(std::sync::atomic::Ordering::SeqCst) {
            &rebinds
        } else {
            &assigns
        };
        let is_slice_ref = |i: usize| matches!(&body.locals[i].ty, GTy::Ref(_, inner) if matches!(**inner, GTy::Slice(_) | GTy::Str));
        let is_arg = |i: usize| matches!(body.locals[i].kind, LocalKind::Arg(_));
        // gốc của một tham chiếu lát: đi theo chuỗi tái mượn chỉ khi mỗi mắt xích được gán đúng một lần và gốc là tham số KHÔNG BAO GIỜ bị gán lại
        let root_of = |i: usize| -> usize {
            let mut cur = i;
            for _ in 0..nl {
                match reborrow.get(&cur) {
                    // tham số có thêm một lần gán ngầm (giá trị lúc vào) nên KHÔNG phải mắt xích đơn-gán
                    // FB-OBLIG-LEN-1: mắt xích bị mượn `&!` có thể đã trỏ sang lát khác qua con trỏ (ghi qua con trỏ không tính là một lần gán)
                    Some(&r)
                        if root_count[cur] == 1
                            && !is_arg(cur)
                            && !self_borrowed[cur]
                            && is_slice_ref(r) =>
                    {
                        cur = r;
                    }
                    _ => break,
                }
            }
            // R9 §6 (chỉ khi cờ bật): gốc là local KHÔNG phải tham số, gán đúng một lần (thường là đích của `as_slice`) cũng được dùng
            // chung nguyên tử, để `s.len()` (đối số là bản tái mượn `&*s`) và `s[i]` (độ dài `*s`) cùng một biến. Không chung thì §6
            // biết độ dài của `*s` mà phép so `i < s.len()` lại không biết ⇒ E0603 oan trong nhánh chết (llvm_sort n = 0).
            let vec_root = VEC_LEN.load(std::sync::atomic::Ordering::SeqCst)
                && !is_arg(cur)
                && root_count[cur] == 1;
            if cur != i && !(is_arg(cur) && root_count[cur] == 0) && !vec_root {
                i
            } else {
                cur
            }
        };
        for (i, d) in body.locals.iter().enumerate() {
            match &d.ty {
                GTy::Ref(_, inner) if matches!(**inner, GTy::Slice(_) | GTy::Str) => {
                    // V3-12e: local (hoặc gốc) bị mượn `&!` có thể bị ghi qua con trỏ ⇒ độ dài không được theo dõi (fail-closed)
                    let root = root_of(i);
                    if !self_borrowed[i] && !self_borrowed[root] {
                        slice_atom.insert(i, LEN_BASE + root as VarId);
                    }
                }
                GTy::Ref(_, inner) => {
                    if let GTy::Array(_, n) = &**inner {
                        array_len.insert(i, *n);
                    }
                }
                GTy::Array(_, n) => {
                    array_len.insert(i, *n);
                }
                _ => {}
            }
        }
        // chọn biến zone: tham số, biến người dùng (int, theo dõi được), rồi nguyên tử độ dài; theo thứ tự chỉ số
        let mut cand: Vec<(VarId, String)> = Vec::new();
        for (i, d) in body.locals.iter().enumerate() {
            let is_named = matches!(d.kind, LocalKind::Arg(_) | LocalKind::User { .. });
            if is_named && itys[i].is_some() && !aliased[i] {
                cand.push((i as VarId, Self::lname(body, i)));
            }
        }
        let mut seen_atoms = BTreeSet::new();
        for (l, a) in &slice_atom {
            if seen_atoms.insert(*a) {
                cand.push((
                    *a,
                    format!("len({})", Self::lname(body, (*a - LEN_BASE) as usize)),
                ));
            }
            let _ = l;
        }
        // chỉ các hàm mà THÂN NÀY gọi: duyệt cả bảng `keys` ở mỗi thân là bậc hai theo số hàm (FB-QUAD-2)
        let mut callees: BTreeSet<gt_ast::NodeId> = BTreeSet::new();
        for bb in &body.blocks {
            if let Some(Terminator {
                kind:
                    TerminatorKind::Call {
                        callee: gt_mir::Callee::Fn { node, .. },
                        ..
                    },
                ..
            }) = &bb.terminator
            {
                callees.insert(*node);
            }
        }
        let vec_ops: BTreeMap<gt_ast::NodeId, VecOp> = callees
            .iter()
            .filter_map(|n| Some((*n, vec_op_of(keys.get(n)?)?)))
            .collect();
        let (vec_len, vec_ref) = vec_len_scan(body, &vec_ops);

        // biến của biến thể vòng lặp (M8) xếp TRƯỚC trong ngân sách zone, để hàm nhiều tham số không làm mất biến cần chứng minh
        let prio: BTreeSet<VarId> = info
            .loops
            .get(&body.key)
            .into_iter()
            .flatten()
            .flat_map(|sp| sp.vars.iter().copied())
            .collect();
        cand.sort_by_key(|(v, _)| !prio.contains(v));
        let mut quotients: BTreeSet<usize> = BTreeSet::new();
        for st in body.blocks.iter().flat_map(|bb| &bb.statements) {
            if let StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::Div | BinOp::Rem, ..)) =
                &st.kind
                && p.projection.is_empty()
                && matches!(body.locals[p.local.index()].kind, LocalKind::Temp)
            {
                quotients.insert(p.local.index());
            }
        }
        let mut zvars = Vec::new();
        let mut zone_dropped = Vec::new();
        for (v, n) in cand {
            if use_zone && zvars.len() < ZONE_MAX_VARS {
                zvars.push(v);
            } else if use_zone {
                zone_dropped.push(n);
            }
        }
        // GÓI 12: biến TẠM giữ kết quả `/` hay `%` số nguyên nhận chỗ zone CHỈ khi còn ngân sách SAU mọi biến có tên (không bao giờ đẩy
        // biến người dùng ra), để quan hệ `t ≤ a`, `t < a`, `t < b` (xem `div_rem_facts`) truyền qua bao đóng sang biến được gán `x ← t`.
        if use_zone {
            for bb in &body.blocks {
                for st in &bb.statements {
                    if let StatementKind::Assign(p, Rvalue::BinaryOp(BinOp::Div | BinOp::Rem, ..)) =
                        &st.kind
                    {
                        let l = p.local.index();
                        let v = l as VarId;
                        if p.projection.is_empty()
                            && matches!(body.locals[l].kind, LocalKind::Temp)
                            && itys[l].is_some()
                            && !aliased[l]
                            && zvars.len() < ZONE_MAX_VARS
                            && !zvars.contains(&v)
                        {
                            zvars.push(v);
                        }
                    }
                }
            }
        }
        // R9 §6: độ dài `Vec` theo dõi được và độ dài lát mà `as_slice`/`as_mut_slice` trả về nhận chỗ zone NGOÀI ngân sách (tối đa
        // VEC_EXTRA_MAX), vì hàm dùng `Vec` thường đã đầy ngân sách bởi biến có tên và nguyên tử độ dài lát; không đẩy biến nào ra.
        if use_zone && !vec_len.is_empty() {
            let mut extra: Vec<VarId> = vec_len.iter().map(|v| LEN_BASE + *v as VarId).collect();
            for bb in &body.blocks {
                if let Some(Terminator {
                    kind:
                        TerminatorKind::Call {
                            callee: gt_mir::Callee::Fn { node, .. },
                            args,
                            dest,
                            ..
                        },
                    ..
                }) = &bb.terminator
                    && vec_ops.get(node) == Some(&VecOp::AsSlice)
                    && dest.projection.is_empty()
                    && matches!(args.first(), Some(Operand::Copy(p) | Operand::Move(p))
                        if p.projection.is_empty() && vec_ref.contains_key(&p.local.index()))
                    && let Some(a) = slice_atom.get(&dest.local.index())
                {
                    extra.push(*a);
                }
            }
            let mut added = 0;
            for a in extra {
                if added < VEC_EXTRA_MAX && !zvars.contains(&a) {
                    zvars.push(a);
                    added += 1;
                }
            }
        }
        let (fvars, fvars_of) = Self::collect_fields(body, info, &aliased);
        // ADR-M8-13: giá trị trả về của hàm có `⊲`, ngoài ngân sách: `result ≤ s.len()` phải sống qua lúc biến cục bộ được trả về hết sống.
        if use_zone && itys[0].is_some() && !aliased[0] && info.post.contains_key(&body.node) {
            zvars.push(0);
        }
        // ADR-M8-12: độ dài lát trong trường, rồi trường số nguyên của cùng chỗ (`x.i < x.d.len()` ⇒ `x.d[x.i]` trong biên); cũng ngoài ngân sách.
        if use_zone {
            let (mut lens, mut ints): (Vec<VarId>, Vec<(VarId, usize, bool)>) = Default::default();
            let mut of_len: BTreeSet<(usize, bool)> = BTreeSet::new();
            for v in fvars.keys() {
                if let Some((l, d, f)) = field_of(*v) {
                    if f >= FIELD_LEN {
                        lens.push(*v);
                        of_len.insert((l, d));
                    } else {
                        ints.push((*v, l, d));
                    }
                }
            }
            ints.retain(|(_, l, d)| of_len.contains(&(*l, *d)));
            let ints = ints.into_iter().map(|(v, _, _)| v);
            zvars.extend(lens.into_iter().chain(ints).take(FIELD_EXTRA_MAX));
        }
        // biến bóng cho biến thể của vòng lặp (M8): thêm vào zone ngoài ZONE_MAX_VARS
        let mut ghosts: BTreeMap<usize, Vec<(VarId, VarId)>> = BTreeMap::new();
        let mut specs: BTreeMap<usize, Vec<LoopSpec>> = BTreeMap::new();
        let mut ghost_count = 0usize;
        for sp in info.loops.get(&body.key).into_iter().flatten() {
            specs.entry(sp.head as usize).or_default().push(sp.clone());
            let g = ghosts.entry(sp.head as usize).or_default();
            for v in &sp.vars {
                if !g.iter().any(|(o, _)| o == v) && ghost_count < GHOST_MAX_VARS {
                    // V3-12a: biến bóng RIÊNG cho từng (đầu vòng, biến gốc): hai vòng lồng dùng chung biến gốc không được ghi đè bản chụp của nhau
                    let gv = GHOST_BASE + ghost_count as VarId;
                    ghost_count += 1;
                    g.push((*v, gv));
                    // trường không nằm trong ngân sách zone chung; biến thể cần quan hệ `s.n - i`
                    if use_zone && field_of(*v).is_some() && !zvars.contains(v) {
                        zvars.push(*v);
                    }
                    // mỗi biến bóng chỉ MỘT lần trong zone (hai vòng có thể dùng chung biến gốc)
                    if use_zone && !zvars.contains(&gv) {
                        zvars.push(gv);
                    }
                }
            }
        }
        // ngưỡng widening: hằng xuất hiện trong thân + 0, ±1 + cận kiểu
        let mut th: BTreeSet<I256> = BTreeSet::new();
        for z in [-1i128, 0, 1] {
            th.insert(I256::from_i128(z));
        }
        for t in itys.iter().flatten().copied() {
            th.insert(t.min());
            th.insert(t.max());
        }
        for bb in &body.blocks {
            let mut ops: Vec<&Operand> = Vec::new();
            for s in &bb.statements {
                if let StatementKind::Assign(_, rv) = &s.kind {
                    match rv {
                        Rvalue::Use(o) => ops.push(o),
                        Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
                            ops.push(a);
                            ops.push(b);
                        }
                        _ => {}
                    }
                }
            }
            for o in ops {
                if let Operand::Const(Const::Int { bits, ty }) = o {
                    let c = i256_of_bits(*bits, *ty);
                    th.insert(c);
                    if let Some(p) = c.checked_add(I256::from_i128(1)) {
                        th.insert(p);
                    }
                    if let Some(m) = c.checked_sub(I256::from_i128(1)) {
                        th.insert(m);
                    }
                }
            }
        }
        for t in fvars.values().copied() {
            th.insert(Ty::min(t));
            th.insert(Ty::max(t));
        }
        let rpo = gt_dataflow_rpo(body);
        let mut rpo_pos = vec![usize::MAX; body.blocks.len()];
        for (i, b) in rpo.iter().enumerate() {
            rpo_pos[b.index()] = i;
        }
        Ctx {
            unrep_ice: std::cell::Cell::new(false),
            body,
            nl,
            itys,
            aliased,
            zvars,
            zone_dropped,
            slice_atom,
            array_len,
            thresholds: th.into_iter().collect(),
            rpo,
            rpo_pos,
            len_callee: callees
                .into_iter()
                .filter(|n| {
                    matches!(
                        keys.get(n).map(String::as_str),
                        Some("$prelude::[T0]::len" | "$prelude::str::len")
                    )
                })
                .collect(),
            vec_ops,
            vec_len,
            quotients,
            vec_ref,
            info,
            record_pc: false,
            assigns,
            ghosts,
            specs,
            fvars,
            fvars_of,
        }
    }

    /// Biến trường của một chỗ: `l.f` / `(*l).f` (`l` là tham chiếu, không con trỏ thô) có kiểu nguyên, `l` không bị mượn `&!`. Trường kiểu
    /// `&[T]`/`&str` cho biến ĐỘ DÀI của nó (ADR-M8-12).
    fn place_field(body: &Body, aliased: &[bool], p: &gt_mir::Place) -> Option<(VarId, Ty)> {
        let l = p.local.index();
        if aliased.get(l).copied().unwrap_or(true) {
            return None;
        }
        let (deref, f, t) = match p.projection.as_slice() {
            [PlaceElem::Field(f, t)] => Some((false, *f, t)),
            [PlaceElem::Deref, PlaceElem::Field(f, t)]
                if matches!(body.locals[l].ty, GTy::Ref(..)) =>
            {
                Some((true, *f, t))
            }
            _ => None,
        }?;
        if matches!(t, GTy::Ref(_, i) if matches!(**i, GTy::Slice(_) | GTy::Str)) {
            return Some((field_len_var(l, deref, f)?, Ty::new(64, false)));
        }
        Some((field_var(l, deref, f)?, ity(t)?))
    }

    /// ADR-M8-12: biến độ dài của lát mà trường `p` trỏ tới, khi nó được theo dõi.
    fn field_len(&self, p: &gt_mir::Place) -> Option<Term> {
        let (v, _) = Self::place_field(self.body, &self.aliased, p)?;
        let (_, _, f) = field_of(v)?;
        (f >= FIELD_LEN && self.fvars.contains_key(&v)).then_some(Term::Var(v))
    }

    /// Kiểm kê GĐ1: biến trường cần khai báo — mọi chỗ trường nguyên ĐƯỢC ĐỌC trong thân, trường của đích một `Aggregate` (struct/tuple dựng
    /// tại chỗ), và trường tham số mà `⊳`/`⊲` của CHÍNH hàm này nhắc tới (giả thiết lúc vào).
    fn collect_fields(
        body: &Body,
        info: &ProgInfo,
        aliased: &[bool],
    ) -> (BTreeMap<VarId, Ty>, BTreeMap<usize, Vec<VarId>>) {
        let mut out: BTreeMap<VarId, Ty> = BTreeMap::new();
        // biến tạm nhận `CheckedBinaryOp` (`(kết quả, tràn)`): trường đã có định nghĩa `Chk` riêng; KHÔNG cấp biến trường (đo 2026-12-01:
        // cấp thêm làm `std::end_after_last_non_ws` mất chứng minh biến thể — E0702 — vì định nghĩa `Chk` bị bỏ ở điểm hợp còn biến trường thì không)
        let mut checked: BTreeSet<usize> = BTreeSet::new();
        for bb in &body.blocks {
            for st in &bb.statements {
                if let StatementKind::Assign(dst, Rvalue::CheckedBinaryOp(..)) = &st.kind {
                    checked.insert(dst.local.index());
                }
            }
        }
        let visit = |o: &Operand, out: &mut BTreeMap<VarId, Ty>| {
            if let Operand::Copy(p) | Operand::Move(p) = o
                && !checked.contains(&p.local.index())
                && let Some((v, t)) = Self::place_field(body, aliased, p)
            {
                out.insert(v, t);
            }
        };
        // `len(x.d)`, `&*x.d`, `&x.d[a..b]`: đọc độ dài của lát trong trường
        let visit_len = |p: &gt_mir::Place, out: &mut BTreeMap<VarId, Ty>| {
            let mut whole = &p.projection[..];
            if let Some((PlaceElem::Subslice { .. }, rest)) = whole.split_last() {
                whole = rest;
            }
            if let Some((PlaceElem::Deref, field)) = whole.split_last() {
                let field = gt_mir::Place {
                    local: p.local,
                    projection: field.to_vec(),
                };
                out.extend(Self::place_field(body, aliased, &field));
            }
        };
        for bb in &body.blocks {
            for st in &bb.statements {
                let StatementKind::Assign(dst, rv) = &st.kind else {
                    continue;
                };
                match rv {
                    Rvalue::Ref(_, _, p) | Rvalue::Len(p) => visit_len(p, &mut out),
                    Rvalue::Use(o)
                    | Rvalue::Repeat(o, _)
                    | Rvalue::Cast(o, _)
                    | Rvalue::CastFits(o, _)
                    | Rvalue::UnaryOp(_, o) => visit(o, &mut out),
                    Rvalue::BinaryOp(_, a, b) | Rvalue::CheckedBinaryOp(_, a, b) => {
                        visit(a, &mut out);
                        visit(b, &mut out);
                    }
                    Rvalue::Aggregate(kind, ops) => {
                        for o in ops {
                            visit(o, &mut out);
                        }
                        let l = dst.local.index();
                        let whole = dst.projection.is_empty()
                            && !aliased.get(l).copied().unwrap_or(true)
                            && matches!(
                                kind,
                                gt_mir::AggregateKind::Tuple | gt_mir::AggregateKind::Adt(_, 0, _)
                            );
                        if whole {
                            for (i, o) in ops.iter().enumerate() {
                                let ty = match o {
                                    Operand::Const(Const::Int { ty, .. }) => Some(GTy::Int(*ty)),
                                    Operand::Const(_) => None,
                                    Operand::Copy(p) | Operand::Move(p) => {
                                        gt_mir::types::place_ty(body, p)
                                    }
                                };
                                if let (Some(t), Ok(f)) =
                                    (ty.as_ref().and_then(ity), u32::try_from(i))
                                    && let Some(v) = field_var(l, false, f)
                                {
                                    out.insert(v, t);
                                }
                            }
                        }
                    }
                    Rvalue::Discriminant(_) => {}
                }
            }
            if let Some(t) = &bb.terminator {
                match &t.kind {
                    TerminatorKind::Call { args, .. } => {
                        for o in args {
                            visit(o, &mut out);
                        }
                    }
                    TerminatorKind::SwitchInt { discr, .. } => visit(discr, &mut out),
                    TerminatorKind::Assert { cond, .. } => visit(cond, &mut out),
                    _ => {}
                }
            }
        }
        if body.kind == gt_mir::BodyKind::Fn {
            let own = info
                .pre
                .get(&body.node)
                .into_iter()
                .chain(info.post.get(&body.node))
                .flatten();
            for cp in own {
                for (v, t) in &cp.field_tys {
                    if let Some((l, _, _)) = field_of(*v)
                        && (1..=body.arg_count).contains(&l)
                        && !aliased.get(l).copied().unwrap_or(true)
                    {
                        out.insert(*v, *t);
                    }
                }
            }
        }
        let mut by: BTreeMap<usize, Vec<VarId>> = BTreeMap::new();
        for v in out.keys() {
            if let Some((l, _, _)) = field_of(*v) {
                by.entry(l).or_default().push(*v);
            }
        }
        (out, by)
    }

    /// QUÊN mọi biến trường của `l` (local vừa bị ghi, toàn bộ hoặc qua phép chiếu) và mọi định nghĩa/sự kiện nhắc tới chúng.
    fn forget_fields(&self, st: &mut AState, l: usize) {
        if let Some(vs) = self.fvars_of.get(&l) {
            for v in vs {
                st.env.forget(*v);
            }
            self.purge(st, l);
        }
    }

    /// Quên biến trường mà lần ghi `p` (sâu hơn một trường) có thể đổi. ADR-M8-12: `l.f[i]`, `l.f.g` chỉ đổi `f`; `(*l.f)[i]` với `f` là tham
    /// chiếu ghi vào chỗ `f` trỏ tới, không phải ô nhớ của `l`. Phép chiếu khác (con trỏ thô, `Deref` thứ hai, biến thể enum) ⇒ `false`:
    /// nơi gọi quên tất cả.
    fn forget_written(&self, st: &mut AState, p: &gt_mir::Place) -> bool {
        let l = p.local.index();
        let mut proj = &p.projection[..];
        if let ([PlaceElem::Deref, rest @ ..], GTy::Ref(..)) = (proj, &self.body.locals[l].ty) {
            proj = rest;
        }
        let deref = proj.len() < p.projection.len();
        if let [PlaceElem::Field(f, t), rest @ ..] = proj {
            let inside = |r: &[PlaceElem]| {
                r.iter()
                    .all(|e| matches!(e, PlaceElem::Field(..) | PlaceElem::Index(_)))
            };
            if inside(rest) {
                let mine = [field_var(l, deref, *f), field_len_var(l, deref, *f)];
                for v in mine.into_iter().flatten() {
                    st.env.forget(v);
                }
                self.purge(st, l);
                return true;
            }
            if let ([PlaceElem::Deref, rest @ ..], GTy::Ref(..)) = (rest, t)
                && inside(rest)
            {
                self.purge(st, l);
                return true;
            }
        }
        false
    }

    /// ADR-M8-12: `t` chỉ nhắc biến trường ĐANG ở trong zone (hoặc là hằng). Định nghĩa `Def::Len` thay biến của `n ≔ x.d.len()` bằng `t`;
    /// thay bằng một biến ngoài zone (vd `len(data)` của hàm đã hết ngân sách) làm mất mọi quan hệ của `n` (capstone `csvstat`, `kvstore`).
    fn only_zone_fields(&self, t: &Term) -> bool {
        let mut vs = Vec::new();
        t.vars(&mut vs);
        // không dùng zone (`zvars` rỗng: trích hợp đồng, hết ngân sách) thì không có quan hệ nào để mất
        vs.iter()
            .all(|v| field_of(*v).is_some() && (self.zvars.is_empty() || self.zvars.contains(v)))
    }

    fn lname(body: &Body, i: usize) -> String {
        match &body.locals[i].kind {
            LocalKind::User { name, .. } => name.clone(),
            LocalKind::Arg(Some(n)) => n.clone(),
            LocalKind::Arg(None) => "self".into(),
            LocalKind::Temp => format!("_{i}"),
            LocalKind::Return => "_0".into(),
        }
    }

    fn var_name(&self, v: VarId) -> String {
        if let Some((l, d, f)) = field_of(v) {
            let base = Self::lname(self.body, l.min(self.nl.saturating_sub(1)));
            let base = if d { format!("(*{base})") } else { base };
            return match f.checked_sub(FIELD_LEN) {
                Some(f) => format!("len({base}.{f})"),
                None => format!("{base}.{f}"),
            };
        }
        if v < LEN_BASE {
            Self::lname(self.body, v as usize)
        } else if v < BOOL_BASE {
            format!("len({})", Self::lname(self.body, (v - LEN_BASE) as usize))
        } else {
            format!("a{v}")
        }
    }

    fn tracked(&self, l: usize) -> bool {
        self.itys[l].is_some() && !self.aliased[l]
    }

    /// Local là biến của một biến thể `↓`/biến thể suy ra. Biến bóng chụp CHÍNH local này ở đầu vòng, nên
    /// local bất biến không được mang định nghĩa thay nó bằng biểu thức khác (vd biến trường `p.0`, không có chỗ trong zone): nếu không,
    /// điều kiện vòng được viết theo biểu thức đó và quan hệ với biến bóng bị mất (E0702 oan, KNOWN_LIMITATIONS 2026-12-03). Bỏ định
    /// nghĩa chỉ làm mất sự kiện (local vẫn được gán giá trị trong môi trường), không thêm sự kiện nào.
    /// Biến cờ bool người dùng KHẢ BIẾN (`μgo ≔ i < n; … go ← i < n`) được mang `Def::Bool` như biến tạm.
    /// Đúng đắn: định nghĩa bị xoá khi một local nó nhắc bị gán lại (`purge`) và khi chính `dst` bị gán lại; `prop_of` vẫn bỏ bool bị mượn `&!`.
    fn bool_flag_def_ok(&self, dst: usize, d: &Def) -> bool {
        let decl = &self.body.locals[dst];
        matches!(decl.kind, LocalKind::User { .. })
            && matches!(decl.ty, GTy::Bool)
            && !self.aliased[dst]
            && matches!(d, Def::Bool { .. })
    }

    fn is_variant_var(&self, l: usize) -> bool {
        let v = l as VarId;
        self.specs.values().flatten().any(|sp| sp.vars.contains(&v))
    }

    fn bool_atom(&self, l: usize) -> VarId {
        BOOL_BASE + l as VarId
    }

    /// local mà một biến (hoặc nguyên tử độ dài) phụ thuộc, để đóng dấu phiên bản.
    fn stamp_local(v: VarId) -> Option<usize> {
        if let Some((l, _, _)) = field_of(v) {
            return Some(l);
        }
        if v < LEN_BASE {
            Some(v as usize)
        } else if v < BOOL_BASE {
            Some((v - LEN_BASE) as usize)
        } else if v < OPAQUE_BASE {
            Some((v - BOOL_BASE) as usize)
        } else if v >= PRED_BASE {
            Some(((v - PRED_BASE) % 1024) as usize)
        } else {
            None
        }
    }

    /// xoá mọi định nghĩa tham chiếu tới `l` (vừa bị gán lại / hết sống)
    fn purge(&self, st: &mut AState, l: usize) {
        for k in st.defs.mentioning(l) {
            st.defs.remove(&k);
        }
        st.facts.retain(|f| !self.fact_locals(f).contains(&l));
    }

    /// local mà một sự kiện nhắc tới (`None` ⇒ sự kiện nhắc thứ không phải local nguyên được theo dõi ⇒ không giữ)
    fn fact_locals_opt(&self, p: &Prop) -> Option<Vec<usize>> {
        let mut vs = Vec::new();
        let mut at = Vec::new();
        p.vars(&mut vs, &mut at);
        if !at.is_empty() {
            return None;
        }
        let mut ls = Vec::new();
        for v in vs {
            let l = if v < LEN_BASE {
                v as usize
            } else if v < BOOL_BASE {
                (v - LEN_BASE) as usize
            } else {
                return None;
            };
            if l >= self.nl || self.aliased[l] {
                return None;
            }
            ls.push(l);
        }
        ls.sort_unstable();
        ls.dedup();
        Some(ls)
    }

    fn fact_locals(&self, p: &Prop) -> Vec<usize> {
        self.fact_locals_opt(p).unwrap_or_default()
    }

    /// Ghi `p` (hoặc `¬p`) là sự kiện nếu nó là số học thuần trên ≥ 2 local được theo dõi, hoặc là `≠` (khoảng không biểu diễn được).
    fn add_fact(&self, st: &mut AState, p: &Prop, val: bool) {
        if st.env.is_dead() || st.facts.len() >= MAX_FACTS {
            return;
        }
        let Some(ls) = self.fact_locals_opt(p) else {
            return;
        };
        let p = if val { p.clone() } else { p.clone().not() };
        let ne =
            matches!(p, Prop::Ne(..)) || matches!(&p, Prop::Not(q) if matches!(**q, Prop::Eq(..)));
        if ls.is_empty() || (ls.len() < 2 && !ne) || st.facts.iter().any(|f| **f == p) {
            return;
        }
        st.facts.push(Arc::new(p));
    }

    fn init(&self) -> AState {
        let mut env = Env::new(&self.zvars);
        for (i, t) in self.itys.iter().enumerate() {
            if let Some(t) = t {
                env.declare(i as VarId, *t);
            }
        }
        for a in self.slice_atom.values() {
            env.declare(*a, Ty::new(64, false));
        }
        for v in &self.vec_len {
            env.declare(LEN_BASE + *v as VarId, Ty::new(64, false));
        }
        for (v, t) in &self.fvars {
            env.declare(*v, *t);
        }
        for (v, g) in self.ghosts.values().flatten() {
            let ty = if field_of(*v).is_some() {
                self.fvars.get(v).copied()
            } else if *v >= LEN_BASE {
                Some(Ty::new(64, false))
            } else {
                self.itys.get(*v as usize).copied().flatten()
            };
            // kiểu nguyên KHÔNG biết ⇒ KHÔNG khai báo (biến chưa khai báo có khoảng `top`, không giả định gì); trước đây mặc định `u64` khai báo
            // "không âm" cho một biến có thể có dấu = giả thiết không có cơ sở (fail-open)
            if let Some(ty) = ty {
                env.declare(*g, ty);
            }
        }
        // `⊳` được đảm bảo kiểm ở mọi lời gọi ⇒ giả thiết cho cả thân
        if self.body.kind == gt_mir::BodyKind::Fn && self.info.assume_pre.contains(&self.body.node)
        {
            for cp in self.info.pre.get(&self.body.node).into_iter().flatten() {
                if let Some(p) = &cp.prop {
                    env.assume(p, true);
                }
            }
        }
        let mut st = AState {
            env,
            pc: Vec::new(),
            facts: Vec::new(),
            defs: Defs::default(),
        };
        if self.body.kind == gt_mir::BodyKind::Fn && self.info.assume_pre.contains(&self.body.node)
        {
            for cp in self.info.pre.get(&self.body.node).into_iter().flatten() {
                if let Some(p) = &cp.prop {
                    self.add_fact(&mut st, p, true);
                }
            }
        }
        st
    }

    // ------------------------------------------------------------------ toán hạng

    fn const_int(c: &Const) -> Option<I256> {
        match c {
            Const::Int { bits, ty } => Some(i256_of_bits(*bits, *ty)),
            _ => None,
        }
    }

    /// Biểu thức TOÁN HỌC của một toán hạng nguyên tại trạng thái `st` (đã thay biến tạm bằng định nghĩa còn hợp lệ).
    fn term_of(&self, st: &AState, op: &Operand) -> Option<Term> {
        match op {
            Operand::Const(Const::Item {
                node,
                ty: GTy::Int(_),
            }) => self
                .info
                .loop_constants
                .get(&self.body.key)?
                .get(node)
                .copied()
                .map(Term::int),
            Operand::Const(c) => Self::const_int(c).map(Term::Int),
            Operand::Copy(p) | Operand::Move(p) => {
                let l = p.local.index();
                match p.projection.as_slice() {
                    [] => {
                        if !self.tracked(l) {
                            return None;
                        }
                        if let Some(Def::Int { t }) = st.defs.get(&l) {
                            return Some(t.clone());
                        }
                        Some(Term::Var(l as VarId))
                    }
                    [PlaceElem::Field(0, _)]
                        if matches!(st.defs.get(&l), Some(Def::Chk { .. })) =>
                    {
                        match st.defs.get(&l) {
                            Some(Def::Chk { res, .. }) => Some(res.clone()),
                            _ => None,
                        }
                    }
                    // Kiểm kê GĐ1: trường nguyên của local không bị mượn `&!` (biến trường; bị quên ở mọi lần ghi vào local)
                    _ => {
                        let (v, _) = Self::place_field(self.body, &self.aliased, p)?;
                        let (_, _, f) = field_of(v)?;
                        (f < FIELD_LEN && self.fvars.contains_key(&v)).then_some(Term::Var(v))
                    }
                }
            }
        }
    }

    fn prop_of(&self, st: &AState, op: &Operand) -> Option<Prop> {
        match op {
            Operand::Const(Const::Bool(b)) => Some(if *b { Prop::True } else { Prop::False }),
            Operand::Const(_) => None,
            Operand::Copy(p) | Operand::Move(p) => {
                let l = p.local.index();
                match p.projection.as_slice() {
                    [] => {
                        // V3-12e: bool bị mượn `&!` có thể bị ghi qua con trỏ ⇒ không theo dõi
                        if !matches!(self.body.locals[l].ty, GTy::Bool) || self.aliased[l] {
                            return None;
                        }
                        if let Some(Def::Bool { p: pr }) = st.defs.get(&l) {
                            return Some(pr.clone());
                        }
                        Some(Prop::Atom(self.bool_atom(l)))
                    }
                    [PlaceElem::Field(1, _)] => match st.defs.get(&l) {
                        Some(Def::Chk { flag, .. }) => Some(flag.clone()),
                        _ => None,
                    },
                    _ => None,
                }
            }
        }
    }

    fn len_term(&self, st: &AState, place: &gt_mir::Place) -> Option<Term> {
        let l = place.local.index();
        let _ = st;
        match place.projection.as_slice() {
            // `*s` với `s: &[T]`/`&![T]`
            [PlaceElem::Deref] => {
                if let Some(a) = self.slice_atom.get(&l) {
                    return Some(Term::Var(*a));
                }
                self.array_len
                    .get(&l)
                    .map(|n| Term::Int(I256::from_u128(u128::from(*n))))
            }
            [] => self
                .array_len
                .get(&l)
                .map(|n| Term::Int(I256::from_u128(u128::from(*n)))),
            // `x.a` là mảng: độ dài nằm ở kiểu
            [.., PlaceElem::Field(_, GTy::Array(_, n))] => {
                Some(Term::Int(I256::from_u128(u128::from(*n))))
            }
            // `*x.d`
            [field @ .., PlaceElem::Deref] => self.field_len(&gt_mir::Place {
                local: place.local,
                projection: field.to_vec(),
            }),
            _ => None,
        }
    }

    fn own_len_atom(&self, l: usize) -> Option<VarId> {
        self.slice_atom
            .get(&l)
            .copied()
            .filter(|a| *a == LEN_BASE + l as VarId)
    }

    /// ADR-M8-07: độ dài của tham chiếu lát mà `rv` tạo ra: tái mượn `&*x`, lát con `&x[a..b]` (biên đã được `Assert` ⇒ `b − a`), sao chép
    /// hay ép `&[T; N]` thành `&[T]`. `None`: không biết.
    fn ref_len(&self, st: &AState, rv: &Rvalue) -> Option<Term> {
        // tái mượn/chép THẲNG một tham số lát: để nguyên như cũ (chung nguyên tử qua `root_of`, hoặc cờ nghiên cứu R9 §2)
        let slice_param = |l: gt_mir::Local| {
            self.slice_atom.contains_key(&l.index())
                && matches!(self.body.local(l).kind, LocalKind::Arg(_))
        };
        let whole = |q: &gt_mir::Place| {
            let l = q.local.index();
            if !q.projection.is_empty() || slice_param(q.local) {
                return None;
            }
            self.len_term(
                st,
                &gt_mir::Place {
                    local: q.local,
                    projection: vec![PlaceElem::Deref],
                },
            )
            .filter(|_| self.slice_atom.contains_key(&l) || self.array_len.contains_key(&l))
        };
        match rv {
            Rvalue::Use(Operand::Copy(q) | Operand::Move(q))
            | Rvalue::Cast(Operand::Copy(q) | Operand::Move(q), _) => {
                whole(q).or_else(|| self.field_len(q))
            }
            Rvalue::Ref(_, _, p) => {
                let Some((PlaceElem::Subslice { from, to }, rest)) = p.projection.split_last()
                else {
                    let direct = p.projection.as_slice() == [PlaceElem::Deref];
                    return self
                        .len_term(st, p)
                        .filter(|_| !(direct && slice_param(p.local)));
                };
                let base = gt_mir::Place {
                    local: p.local,
                    projection: rest.to_vec(),
                };
                let int = |l: gt_mir::Local| {
                    self.term_of(
                        st,
                        &Operand::Copy(gt_mir::Place {
                            local: l,
                            projection: Vec::new(),
                        }),
                    )
                };
                let end = match to {
                    Some(t) => int(*t)?,
                    None => self.len_term(st, &base)?,
                };
                Some(compact_term(Term::sub(end, int(*from)?)))
            }
            // hằng, và mọi vế phải không tạo ra tham chiếu lát đọc được
            Rvalue::Use(Operand::Const(_))
            | Rvalue::Cast(Operand::Const(_), _)
            | Rvalue::Repeat(..)
            | Rvalue::Len(_)
            | Rvalue::CastFits(..)
            | Rvalue::BinaryOp(..)
            | Rvalue::CheckedBinaryOp(..)
            | Rvalue::UnaryOp(..)
            | Rvalue::Discriminant(_)
            | Rvalue::Aggregate(..) => None,
        }
    }

    fn range_prop(ty: Ty, t: &Term) -> Prop {
        Prop::And(vec![
            Prop::Le(Term::Int(ty.min()), t.clone()),
            Prop::Le(t.clone(), Term::Int(ty.max())),
        ])
    }

    /// GÓI 12 — bất đẳng thức ĐÚNG TOÁN HỌC của chia/dư CẮT VỀ 0 trên giá trị toán học (đường chia 0/tràn đã abort): chỉ THU HẸP, không tạo
    /// kiểm mới. Với `a ≥ 0`, `b ≥ 1`: `a / b ≤ a`, `a % b ≤ a`, `a % b ≤ b − 1`; thêm `a ≥ 1`, `b ≥ 2`: `a / b ≤ a − 1`
    /// (`⌊a/b⌋ ≤ ⌊a/2⌋ ≤ a − 1`). Mệnh đề nhắc `dst` (giá trị MỚI) và các biến KHÁC `dst` (giá trị hiện tại, không đổi bởi phép gán này);
    /// toán hạng nhắc chính `dst` ⇒ bỏ (sau gán, `Var(dst)` không còn là giá trị cũ). `a < 0` có thể (chia cắt về 0 làm số âm TĂNG) ⇒ không gì.
    fn div_rem_facts(
        op: BinOp,
        dst: usize,
        ta: Option<Term>,
        tb: Option<Term>,
        ia: &Interval,
        ib: &Interval,
    ) -> (Vec<Prop>, Option<i128>) {
        let at_least = |iv: &Interval, k: i128| iv.lo >= B::from_i128(k);
        let mut out = Vec::new();
        if !(at_least(ia, 0) && at_least(ib, 1)) {
            return (out, None);
        }
        let is_dst = |t: &Option<Term>| *t == Some(Term::Var(dst as VarId));
        // toán hạng CHÍNH LÀ `dst` (tự gán): `x ← x / k` ⇒ x_mới ≤ x_cũ (+ −1 nếu x ≥ 1, k ≥ 2); `x ← x % b` ⇒ ≤ x_cũ; `x ← a % x` ⇒ ≤ x_cũ − 1
        let shift = match op {
            BinOp::Div if is_dst(&ta) => Some(if at_least(ia, 1) && at_least(ib, 2) {
                -1
            } else {
                0
            }),
            BinOp::Rem if is_dst(&tb) => Some(-1),
            BinOp::Rem if is_dst(&ta) => Some(0),
            _ => None,
        };
        let free_of_dst = |t: &Term| {
            let mut vs = Vec::new();
            t.vars(&mut vs);
            !vs.contains(&(dst as VarId))
        };
        let d = Term::Var(dst as VarId);
        if let Some(ta) = ta.filter(free_of_dst) {
            if op == BinOp::Div && at_least(ia, 1) && at_least(ib, 2) {
                out.push(Prop::Lt(d.clone(), ta));
            } else {
                out.push(Prop::Le(d.clone(), ta));
            }
        }
        if op == BinOp::Rem
            && let Some(tb) = tb.filter(free_of_dst)
        {
            out.push(Prop::Lt(d, tb));
        }
        (out, shift)
    }

    fn arith_term(op: BinOp, a: Term, b: Term) -> Option<Term> {
        match op {
            BinOp::Add | BinOp::AddWrap | BinOp::AddSat => Some(compact_term(Term::add(a, b))),
            BinOp::Sub | BinOp::SubWrap | BinOp::SubSat => Some(compact_term(Term::sub(a, b))),
            BinOp::Mul | BinOp::MulWrap | BinOp::MulSat => Some(Term::mul(a, b)),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ gán

    fn forget_local(&self, st: &mut AState, l: usize, _loc: u32) {
        self.forget_fields(st, l);
        self.purge(st, l);
        st.defs.remove(&l);
        if self.itys[l].is_some() {
            st.env.forget(l as VarId);
        }
        st.env.forget_atom(self.bool_atom(l));
        st.env
            .retain_atoms(|a| !(a >= PRED_BASE && ((a - PRED_BASE) % 1024) as usize == l));
        if let Some(a) = self.slice_atom.get(&l)
            && *a == LEN_BASE + l as VarId
        {
            st.env.forget(*a);
        }
    }

    /// R9 §3b: sự kiện `f` dạng `F ≤ 0` (từ `≤`, `<`, hoặc phủ định của chúng) chứa nguyên `±l` ⇒ `±d + (F ∓ l) ≤ 0`, khi biết `d = l`.
    /// `None` nếu `f` không có dạng đó, không chứa `l`, hoặc nhắc `d` (giá trị cũ).
    fn subst_fact(f: &Prop, l: &crate::env::Lin, d: VarId) -> Option<Prop> {
        let (a, b, strict) = match f {
            Prop::Le(a, b) => (a, b, false),
            Prop::Lt(a, b) => (a, b, true),
            Prop::Not(q) => match &**q {
                Prop::Le(a, b) => (b, a, true),
                Prop::Lt(a, b) => (b, a, false),
                _ => return None,
            },
            _ => return None,
        };
        let mut fl = crate::env::lin(&Term::sub(a.clone(), b.clone()))?;
        if strict {
            fl.c = fl.c.checked_add(I256::from_i128(1))?;
        }
        if fl.vars.iter().any(|(_, x)| *x == d) {
            return None;
        }
        for sign in [1i8, -1] {
            if !l
                .vars
                .iter()
                .all(|(s, x)| fl.vars.contains(&(s * sign, *x)))
            {
                continue;
            }
            let rest: Vec<(i8, VarId)> = fl
                .vars
                .iter()
                .copied()
                .filter(|(_, x)| !l.vars.iter().any(|(_, y)| y == x))
                .collect();
            let c = if sign > 0 {
                fl.c.checked_sub(l.c)?
            } else {
                fl.c.checked_add(l.c)?
            };
            let var = |s: i8, x: VarId| {
                if s > 0 {
                    Term::Var(x)
                } else {
                    Term::Neg(Box::new(Term::Var(x)))
                }
            };
            let mut t = var(sign, d);
            for (s, x) in rest {
                t = Term::add(t, var(s, x));
            }
            t = Term::add(t, Term::Int(c));
            return Some(Prop::Le(t, Term::int(0)));
        }
        None
    }

    fn assign_local(&self, st: &mut AState, dst: usize, rv: &Rvalue, _loc: u32) {
        enum Val {
            Int(Term),
            Interval(Interval),
            /// khoảng + các mệnh đề ĐÚNG về giá trị mới của `dst` (chỉ nhắc biến khác `dst`), giả định sau khi gán; và (nếu có)
            /// `dst_mới ≤ dst_cũ + c` khi toán hạng CHÍNH LÀ `dst` (GÓI 12)
            IntervalRel(Interval, Vec<Prop>, Option<i128>),
            Bool(Prop),
            Chk(Term, Prop),
            RefOf(usize),
            Unknown,
        }
        // R9 §1: `q ← x / c` (c hằng ≥ 2, x ≥ 0) ⇒ sự kiện tuyến tính CHẶT `c·q ≤ x ≤ c·q + c − 1` (zone chỉ giữ hệ số đơn vị nên mất)
        let mut lin_facts: Vec<Prop> = Vec::new();
        let dty = self.itys[dst];
        let is_bool = matches!(self.body.locals[dst].ty, GTy::Bool);
        // Kiểm kê GĐ1: dựng struct/tuple tại chỗ ⇒ biến trường của `dst` = toán hạng tương ứng (tính TRƯỚC khi quên trường cũ của `dst`)
        let agg: Vec<(VarId, Term)> = match rv {
            Rvalue::Aggregate(
                gt_mir::AggregateKind::Tuple | gt_mir::AggregateKind::Adt(_, 0, _),
                ops,
            ) => ops
                .iter()
                .enumerate()
                .filter_map(|(i, o)| {
                    let v = field_var(dst, false, u32::try_from(i).ok()?)?;
                    let len = field_len_var(dst, false, i as u32)?;
                    let (v, t) = if self.fvars.contains_key(&v) {
                        (v, self.term_of(st, o)?)
                    } else if self.fvars.contains_key(&len) {
                        (len, self.ref_len(st, &Rvalue::Use(o.clone()))?)
                    } else {
                        return None;
                    };
                    let mut vs = Vec::new();
                    t.vars(&mut vs);
                    vs.iter()
                        .all(|x| Self::stamp_local(*x) != Some(dst))
                        .then_some((v, t))
                })
                .collect(),
            _ => Vec::new(),
        };
        let tuple_int = match &self.body.locals[dst].ty {
            GTy::Tuple(ts) if ts.len() == 2 => ity(&ts[0]).filter(|_| matches!(ts[1], GTy::Bool)),
            _ => None,
        };
        let val: Val = match rv {
            Rvalue::Use(op) => {
                if dty.is_some() {
                    self.term_of(st, op).map_or(Val::Unknown, Val::Int)
                } else if is_bool {
                    self.prop_of(st, op).map_or(Val::Unknown, Val::Bool)
                } else {
                    Val::Unknown
                }
            }
            Rvalue::BinaryOp(op, a, b) => {
                if op.is_comparison() {
                    match (self.term_of(st, a), self.term_of(st, b)) {
                        (Some(ta), Some(tb)) => Val::Bool(match op {
                            BinOp::Eq => Prop::Eq(ta, tb),
                            BinOp::Ne => Prop::Ne(ta, tb),
                            BinOp::Lt => Prop::Lt(ta, tb),
                            BinOp::Le => Prop::Le(ta, tb),
                            BinOp::Gt => Prop::Lt(tb, ta),
                            _ => Prop::Le(tb, ta),
                        }),
                        // so sánh hai bool: không diễn giải
                        _ => Val::Unknown,
                    }
                } else if *op == BinOp::BitAnd {
                    match (self.prop_of(st, a), self.prop_of(st, b)) {
                        (Some(pa), Some(pb)) => Val::Bool(Prop::and(vec![pa, pb])),
                        _ => Val::Unknown,
                    }
                } else if let Some(ty) = dty {
                    let (ta, tb) = (self.term_of(st, a), self.term_of(st, b));
                    match (op, ta, tb) {
                        (BinOp::Div, ..) | (BinOp::Rem, ..) => {
                            let (ia, ib) =
                                (self.eval_operand(st, a, ty), self.eval_operand(st, b, ty));
                            // ADR-M8-06: khoảng của số bị chia đọc cả qua quan hệ zone (`lo < hi` ⇒ `hi − lo ≥ 1`)
                            let ia = self
                                .term_of(st, a)
                                .map_or(ia, |t| st.env.eval_term_zone(&t));
                            let r = if *op == BinOp::Div {
                                ia.div_trunc_nz(ib)
                            } else {
                                ia.rem_trunc_nz(ib)
                            };
                            if div_facts_on()
                                && *op == BinOp::Div
                                && ia.lo >= B::from_i128(0)
                                && let Some(Term::Int(c)) = self.term_of(st, b)
                                && let Some(c) = c.to_i128()
                                && c >= 2
                                && let Some(ta) = self.term_of(st, a)
                            {
                                let mut vs = Vec::new();
                                ta.vars(&mut vs);
                                if !vs.contains(&(dst as VarId)) {
                                    let cq = Term::mul(Term::int(c), Term::Var(dst as VarId));
                                    lin_facts.push(Prop::Le(cq.clone(), ta.clone()));
                                    lin_facts.push(Prop::Le(ta, Term::add(cq, Term::int(c - 1))));
                                }
                            }
                            match r {
                                Some(iv) => {
                                    let (facts, shift) = Self::div_rem_facts(
                                        *op,
                                        dst,
                                        self.term_of(st, a),
                                        self.term_of(st, b),
                                        &ia,
                                        &ib,
                                    );
                                    if facts.is_empty() && shift.is_none() {
                                        Val::Interval(iv)
                                    } else {
                                        Val::IntervalRel(iv, facts, shift)
                                    }
                                }
                                None => Val::Unknown,
                            }
                        }
                        (_, Some(ta), Some(tb)) => match Self::arith_term(*op, ta, tb) {
                            Some(t) => {
                                let iv = st.env.eval_term(&t);
                                if iv.fits(ty) == Tri::Yes {
                                    Val::Int(t)
                                } else {
                                    match op {
                                        BinOp::AddSat | BinOp::SubSat | BinOp::MulSat => {
                                            Val::Interval(iv.saturate(ty))
                                        }
                                        _ => Val::Interval(iv.wrap(ty)),
                                    }
                                }
                            }
                            None => Val::Unknown,
                        },
                        _ => Val::Unknown,
                    }
                } else {
                    Val::Unknown
                }
            }
            Rvalue::UnaryOp(UnOp::Not, op) => self
                .prop_of(st, op)
                .map_or(Val::Unknown, |p| Val::Bool(p.not())),
            Rvalue::UnaryOp(UnOp::Neg, op) => match (dty, self.term_of(st, op)) {
                (Some(ty), Some(t)) => {
                    let n = Term::Neg(Box::new(t));
                    let iv = st.env.eval_term(&n);
                    if iv.fits(ty) == Tri::Yes {
                        Val::Int(n)
                    } else {
                        Val::Interval(iv.wrap(ty))
                    }
                }
                _ => Val::Unknown,
            },
            Rvalue::Cast(op, to) => match (to, dty) {
                (GTy::Int(_), Some(_)) => {
                    if let Some(t) = self.term_of(st, op) {
                        Val::Int(t)
                    } else if self.prop_of(st, op).is_some() {
                        Val::Interval(Interval::new(B::from_i128(0), B::from_i128(1)))
                    } else {
                        Val::Unknown
                    }
                }
                _ => Val::Unknown,
            },
            Rvalue::CastFits(op, to) => match (self.term_of(st, op), ity(to)) {
                (Some(t), Some(ty)) => Val::Bool(Self::range_prop(ty, &t)),
                // số nguyên → f64 chính xác ⇔ |x| ≤ 2^53 (D1, ADR-035 Q73)
                (Some(t), None) if matches!(to, GTy::Float(gt_types::FloatTy::F64)) => {
                    Val::Bool(Prop::And(vec![
                        Prop::Le(Term::int(-(1i128 << 53)), t.clone()),
                        Prop::Le(t, Term::int(1i128 << 53)),
                    ]))
                }
                _ => Val::Unknown,
            },
            Rvalue::CheckedBinaryOp(op, a, b) => {
                match (tuple_int, self.term_of(st, a), self.term_of(st, b)) {
                    (Some(ty), Some(ta), Some(tb)) => match Self::arith_term(*op, ta, tb) {
                        Some(res) => {
                            let flag = Self::range_prop(ty, &res).not();
                            Val::Chk(res, flag)
                        }
                        None => Val::Unknown,
                    },
                    _ => Val::Unknown,
                }
            }
            Rvalue::Len(place) => match self.len_term(st, place) {
                Some(t) => Val::Int(t),
                None => Val::Unknown,
            },
            Rvalue::Ref(_, BorrowKind::Shared, p)
                if p.projection.is_empty() && !self.aliased[p.local.index()] =>
            {
                Val::RefOf(p.local.index())
            }
            _ => Val::Unknown,
        };
        // V3 (chuỗi `1u32+1u32+…`): `defs` giữ BIỂU THỨC ĐÃ THẾ nên một chuỗi n phép cộng sinh n định nghĩa cỡ O(n) (flag của `Chk` lại chứa `res` hai lần),
        // mỗi trạng thái khối nhân bản chúng ⇒ bộ nhớ O(n³) (n = 250 ⇒ hết bộ nhớ). Định nghĩa quá cỡ bị BỎ: `term_of` rơi về `Var(dst)` (môi trường vẫn giữ
        // khoảng/quan hệ của `dst` đã gán ở trên) ⇒ chỉ mất độ chính xác quan hệ, không mất tính đúng đắn.
        let val_oversized = match &val {
            Val::Int(t) => term_nodes(t) > MAX_DEF_NODES,
            Val::Chk(res, _) => term_nodes(res) > MAX_DEF_NODES / 2,
            _ => false,
        };
        let new_def: Option<Def> = match val {
            _ if val_oversized => None,
            Val::Int(ref t) => Some(Def::Int { t: t.clone() }),
            Val::Bool(ref p) => Some(Def::Bool { p: p.clone() }),
            Val::Chk(ref res, ref flag) => Some(Def::Chk {
                res: res.clone(),
                flag: flag.clone(),
            }),
            Val::RefOf(l) => Some(Def::RefOf(l)),
            _ => None,
        };
        // định nghĩa mới KHÔNG được tham chiếu chính `dst` (sau gán `Var(dst)` là giá trị mới)
        // chỉ biến TẠM mới mang định nghĩa (biến người dùng sống trong `env`); định nghĩa không được tham chiếu chính `dst`
        let new_def = new_def.filter(|d| {
            let decl = &self.body.locals[dst];
            // biến tạm, giá trị trả về, và biến người dùng BẤT BIẾN (`x ≔ …`: gán đúng một lần; bị xoá khi một biến nó nhắc tới bị gán lại)
            (matches!(decl.kind, LocalKind::Temp | LocalKind::Return)
                || (matches!(decl.kind, LocalKind::User { .. })
                    && !decl.mutable
                    && !self.is_variant_var(dst))
                || self.bool_flag_def_ok(dst, d))
                && !d.locals().contains(&dst)
        });
        // cập nhật môi trường
        let tracked = self.tracked(dst);
        match &val {
            Val::Int(t) if tracked => st.env.assign(dst as VarId, t),
            Val::Interval(iv) if tracked => st.env.assign_interval(dst as VarId, *iv),
            Val::IntervalRel(iv, facts, shift) if tracked => {
                match shift {
                    Some(c) => st.env.assign_interval_upper_shift(dst as VarId, *iv, *c),
                    None => st.env.assign_interval(dst as VarId, *iv),
                }
                for p in facts {
                    st.env.assume(p, true);
                }
            }
            _ => {
                if self.itys[dst].is_some() {
                    st.env.forget(dst as VarId);
                }
            }
        }
        // R9 §3b: `dst := l` (l nhiều biến) và có sự kiện `l + r ≤ 0` (vd. điều kiện `a + w < n` của `⎇ a + w < n { a + w } ⇝ { n }`)
        // ⇒ thế `l` bằng `dst`: `dst + r ≤ 0`, thường là quan hệ zone hai biến mà sự kiện ba biến không cho được.
        if FACT_SUBST.load(std::sync::atomic::Ordering::SeqCst)
            && tracked
            && let Val::Int(t) = &val
            && let Some(l) = crate::env::lin(t)
            && l.vars.len() >= 2
            && l.vars.iter().all(|(_, x)| *x != dst as VarId)
        {
            let derived: Vec<Prop> = st
                .facts
                .iter()
                .filter_map(|f| Self::subst_fact(f, &l, dst as VarId))
                .collect();
            for p in &derived {
                st.env.assume(p, true);
            }
        }
        // ADR-M8-07: `dst` là tham chiếu lát có nguyên tử độ dài RIÊNG: độ dài mới đọc từ vế phải (tính trên trạng thái cũ)
        // Nguyên tử dùng chung với bản tái mượn khác (chỉ khi `VEC_LEN`): bản đó vẫn trỏ lát cũ ⇒ chỉ quên, không gán
        let new_len = self.own_len_atom(dst).map(|a| {
            let alone = self.slice_atom.values().filter(|v| **v == a).count() == 1;
            (a, self.ref_len(st, rv).filter(|_| alone))
        });
        self.forget_fields(st, dst);
        for (v, t) in &agg {
            st.env.assign(*v, t);
        }
        self.purge(st, dst);
        st.defs.remove(&dst);
        st.env.forget_atom(self.bool_atom(dst));
        st.env
            .retain_atoms(|a| !(a >= PRED_BASE && ((a - PRED_BASE) % 1024) as usize == dst));
        match &new_len {
            Some((a, Some(t))) => st.env.assign(*a, t),
            Some((a, None)) => st.env.forget(*a),
            None => {}
        }
        if let Some(d) = new_def {
            st.defs.insert(dst, d);
        } else if let Some((_, Some(t))) = new_len
            && matches!(self.body.locals[dst].kind, LocalKind::Temp)
            && term_nodes(&t) <= MAX_DEF_NODES
            && self.only_zone_fields(&t)
        {
            let d = Def::Len { t };
            if !d.locals().contains(&dst) {
                st.defs.insert(dst, d);
            }
        }
        for p in &lin_facts {
            self.add_fact(st, p, true);
        }
        // ADR-M8-06: sự kiện thương/dư ba biến (vd. `q < hi − lo`) zone không giữ được; lưu lại để `mid := lo + q` thế ra `mid < hi` (R9 §3b).
        // Thêm SAU `purge` vì chúng nói về giá trị MỚI của `dst` và đã bị lọc "không nhắc `dst`" ở vế phải.
        if tracked && let Val::IntervalRel(_, facts, _) = &val {
            for p in facts {
                self.add_fact(st, p, true);
            }
        }
    }

    fn eval_operand(&self, st: &AState, op: &Operand, ty: Ty) -> Interval {
        match self.term_of(st, op) {
            Some(t) => st.env.eval_term(&t),
            None => ty.range(),
        }
    }

    fn step_stmt(&self, st: &mut AState, s: &Statement, loc: u32) {
        if st.env.is_dead() {
            return;
        }
        match &s.kind {
            StatementKind::Assign(p, rv) => {
                if p.projection.is_empty() {
                    self.assign_local(st, p.local.index(), rv, loc);
                } else {
                    // ghi qua trường/deref: các local nguyên được theo dõi KHÔNG bị mượn `&!` nên không bị ảnh hưởng; biến TRƯỜNG của chính
                    // local này thì đổi (Kiểm kê GĐ1). Ghi ĐÚNG MỘT trường `l.f ← e` / `(*l).f ← e`: chỉ ô đó đổi (các trường khác là ô nhớ
                    // rời) ⇒ gán chính xác `e` (tính theo giá trị CŨ, như `x ← x - 1`) hoặc quên riêng biến đó; phép chiếu khác ⇒ xem
                    // `forget_written`. Định nghĩa/sự kiện nhắc tới trường của `l` luôn bị xoá (`purge`).
                    let l = p.local.index();
                    match Self::place_field(self.body, &self.aliased, p) {
                        Some((v, _)) => {
                            if self.fvars.contains_key(&v) {
                                let is_len =
                                    matches!(field_of(v), Some((_, _, f)) if f >= FIELD_LEN);
                                let t = if is_len {
                                    self.ref_len(st, rv)
                                } else if let Rvalue::Use(o) = rv {
                                    self.term_of(st, o)
                                } else {
                                    None
                                };
                                match t {
                                    Some(t) => st.env.assign(v, &t),
                                    None => st.env.forget(v),
                                }
                            }
                            self.purge(st, l);
                        }
                        None if self.forget_written(st, p) => {}
                        _ => self.forget_fields(st, l),
                    }
                    // V3-12d: ghi qua phép chiếu đổi giá trị của `l` ⇒ nguyên tử vị từ thuần trên `l` (và nguyên tử bool của `l`) cũ phải bị xoá
                    // (trước đây chỉ `purge` defs/facts; `st.env` vẫn giữ `is_off(f)` cũ ⇒ nhánh đạt được bị coi là chết)
                    st.env.forget_atom(self.bool_atom(l));
                    st.env.retain_atoms(|a| {
                        !(a >= PRED_BASE && ((a - PRED_BASE) % 1024) as usize == l)
                    });
                    self.purge(st, l);
                }
            }
            StatementKind::StorageLive(l) => self.forget_local(st, l.index(), loc),
            // ADR-M8-08: tạm `/`, `%` chết trước phép rẽ nhánh đọc nó (`i < n / 2`): giữ sự kiện về giá trị cuối tới lần `StorageLive`/gán kế
            StatementKind::StorageDead(l) => {
                let i = l.index();
                let read_later = self.quotients.contains(&i)
                    && st.defs.iter().any(|(k, d)| {
                        // chỉ phép so THỨ TỰ (`a < t`, `a ≤ t`): giữ cả cho `==`/số học làm yếu phép chứng minh khác (đo trên corpus)
                        *k != i
                            && matches!(
                                d,
                                Def::Bool {
                                    p: Prop::Lt(..) | Prop::Le(..)
                                }
                            )
                            && d.locals().contains(&i)
                    });
                if !read_later {
                    self.forget_local(st, i, loc);
                }
            }
            // Wipe: ghi 0 vào chỗ đã chết (ADR-P2-03) — không mang sự kiện nào M7 dùng; biến trường của chỗ đó bị quên (phòng thủ)
            StatementKind::Wipe(p) => self.forget_fields(st, p.local.index()),
            StatementKind::FakeRead(..) | StatementKind::Nop => {}
        }
    }

    // ------------------------------------------------------------------ nghĩa vụ

    /// Giả thiết cho mục tiêu: khoảng + zone của các biến liên quan; `with_facts` ⇒ thêm sự kiện tuyến tính liên quan (A2 bước 2) và biến của chúng.
    fn hyps_for(
        &self,
        st: &AState,
        goal: &Prop,
        with_facts: bool,
    ) -> (Vec<VarDecl>, Vec<(VarId, String)>, Vec<Prop>) {
        let mut vars = Vec::new();
        let mut atoms = Vec::new();
        goal.vars(&mut vars, &mut atoms);
        vars.sort_unstable();
        vars.dedup();
        // A2 bước 2: sự kiện tuyến tính LIÊN QUAN (đóng bắc cầu theo biến chung với mục tiêu)
        let mut used = vec![false; st.facts.len()];
        let mut facts = Vec::new();
        loop {
            if !with_facts {
                break;
            }
            let mut grew = false;
            for (i, f) in st.facts.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let mut fv = Vec::new();
                f.vars(&mut fv, &mut Vec::new());
                if fv.iter().any(|v| vars.binary_search(v).is_ok()) {
                    used[i] = true;
                    grew = true;
                    facts.push(Prop::clone(f));
                    for v in fv {
                        if let Err(k) = vars.binary_search(&v) {
                            vars.insert(k, v);
                        }
                    }
                }
            }
            if !grew {
                break;
            }
        }
        if ABDUCT_PARAMS.load(std::sync::atomic::Ordering::SeqCst) {
            for a in 1..=self.body.arg_count {
                for v in [a as VarId, LEN_BASE + a as VarId] {
                    if st.env.ty(v).is_some()
                        && let Err(k) = vars.binary_search(&v)
                    {
                        vars.insert(k, v);
                    }
                }
            }
        }
        atoms.sort_unstable();
        atoms.dedup();
        let mut decls = Vec::new();
        let mut hyps = Vec::new();
        for v in &vars {
            let Some(ty) = st.env.ty(*v) else { continue };
            decls.push(VarDecl {
                id: *v,
                name: self.var_name(*v),
                ty,
            });
            let iv = st.env.interval(*v);
            if let B::Fin(lo) = iv.lo
                && lo > ty.min()
            {
                hyps.push(Prop::Le(Term::Int(lo), Term::Var(*v)));
            }
            if let B::Fin(hi) = iv.hi
                && hi < ty.max()
            {
                hyps.push(Prop::Le(Term::Var(*v), Term::Int(hi)));
            }
        }
        for (i, x) in vars.iter().enumerate() {
            for (j, y) in vars.iter().enumerate() {
                if i == j {
                    continue;
                }
                if let Some(c) = st.env.zone_bound(*x, *y) {
                    hyps.push(Prop::Le(
                        Term::sub(Term::Var(*x), Term::Var(*y)),
                        Term::int(c),
                    ));
                }
            }
        }
        hyps.extend(facts);
        let mut atom_names = Vec::new();
        for a in &atoms {
            atom_names.push((*a, format!("a{a}")));
            match st.env.atom(*a) {
                Some(true) => hyps.push(Prop::Atom(*a)),
                Some(false) => hyps.push(Prop::Atom(*a).not()),
                None => {}
            }
        }
        (decls, atom_names, hyps)
    }

    fn kind_of(k: &AssertKind) -> ObKind {
        match k {
            AssertKind::Overflow(op, ..) => match op {
                BinOp::Div | BinOp::Rem => ObKind::DivOverflow,
                _ => ObKind::Overflow,
            },
            AssertKind::OverflowNeg(_) => ObKind::NegMin,
            AssertKind::DivisionByZero(_) => ObKind::DivZero,
            AssertKind::RemainderByZero(_) => ObKind::RemZero,
            AssertKind::IndexOutOfBounds { .. } => ObKind::Index,
            AssertKind::SliceRange { .. } => ObKind::SliceRange,
            AssertKind::CastLossy { .. } => ObKind::CastLossy,
            AssertKind::Precondition => ObKind::Pre,
            AssertKind::Postcondition => ObKind::Post,
            AssertKind::Invariant => ObKind::Invariant,
            AssertKind::Fuel => ObKind::Fuel,
        }
    }

    // ------------------------------------------------------------------ hợp đồng

    /// local mà một đối số của vị từ thuần nhắc tới: `x` (theo giá trị) hoặc `&x` qua biến tạm `RefOf`
    fn pred_key(&self, st: &AState, a: &Operand) -> Option<usize> {
        let (Operand::Copy(p) | Operand::Move(p)) = a else {
            return None;
        };
        if !p.projection.is_empty() {
            return None;
        }
        let l = p.local.index();
        let key = match st.defs.get(&l) {
            Some(Def::RefOf(x)) => *x,
            _ => l,
        };
        (key < 1024 && !self.aliased[key]).then_some(key)
    }

    fn push_pc(&self, s: &mut AState, p: Prop) {
        if self.record_pc {
            s.pc.push(p);
        }
    }

    fn site_atom(&self, bb: usize, a: VarId) -> VarId {
        SITE_BASE + (bb as u32) * self.info.contract_atoms.max(1) + (a - CONTRACT_OPAQUE_BASE)
    }

    fn unrep_atom(&self, bb: usize, idx: usize) -> VarId {
        // `fixpoint` đã từ chối thân vượt miền (khối ≥ UNREP_MAX_BLOCKS hoặc ≥ UNREP_SLOTS-1 hợp đồng ở một hàm) nên không tới được đây; nếu tới: ICE (E9901), KHÔNG đoán
        // GÓI 8 S0g(i): ngoài miền ⇒ KHÔNG panic (trước đây mã thoát 2 với thông báo thô). Đánh dấu ICE cho thân (E9901 ở cuối
        // `analyze_body`); nguyên tử dự phòng chỉ để không dừng giữa chừng — thân đã đỏ nên không được coi là chứng minh.
        let Some(a) = unrep_atom_id(bb, idx) else {
            self.unrep_ice.set(true);
            return UNREP_BASE + (UNREP_SLOTS as VarId - 1);
        };
        a
    }

    fn subst_term(t: &Term, ints: &BTreeMap<VarId, Term>) -> Option<Term> {
        Some(match t {
            Term::Int(_) => t.clone(),
            Term::Var(v) => ints.get(v)?.clone(),
            Term::Add(a, b) => Term::add(Self::subst_term(a, ints)?, Self::subst_term(b, ints)?),
            Term::Sub(a, b) => Term::sub(Self::subst_term(a, ints)?, Self::subst_term(b, ints)?),
            Term::Mul(a, b) => Term::mul(Self::subst_term(a, ints)?, Self::subst_term(b, ints)?),
            Term::Neg(a) => Term::Neg(Box::new(Self::subst_term(a, ints)?)),
            // nút của Phase 2 (ADR-039): Phase 1 không sinh; không biểu diễn được ⇒ bỏ (fail-closed)
            Term::Uf(..) => return None,
        })
    }

    fn subst_prop_k(
        &self,
        p: &Prop,
        ints: &BTreeMap<VarId, Term>,
        props: &BTreeMap<VarId, Prop>,
        keys: &BTreeMap<u32, u32>,
        bb: usize,
    ) -> Option<Prop> {
        let t = |x: &Term| Self::subst_term(x, ints);
        Some(match p {
            Prop::True | Prop::False => p.clone(),
            Prop::Le(a, b) => Prop::Le(t(a)?, t(b)?),
            Prop::Lt(a, b) => Prop::Lt(t(a)?, t(b)?),
            Prop::Eq(a, b) => Prop::Eq(t(a)?, t(b)?),
            Prop::Ne(a, b) => Prop::Ne(t(a)?, t(b)?),
            Prop::And(v) => Prop::And(
                v.iter()
                    .map(|q| self.subst_prop_k(q, ints, props, keys, bb))
                    .collect::<Option<_>>()?,
            ),
            Prop::Or(v) => Prop::Or(
                v.iter()
                    .map(|q| self.subst_prop_k(q, ints, props, keys, bb))
                    .collect::<Option<_>>()?,
            ),
            Prop::Not(q) => Prop::Not(Box::new(self.subst_prop_k(q, ints, props, keys, bb)?)),
            Prop::Atom(a) => match props.get(a) {
                Some(q) => q.clone(),
                None if *a >= PRED_BASE => {
                    let off = *a - PRED_BASE;
                    let l = keys.get(&(off % 1024))?;
                    Prop::Atom(PRED_BASE + (off / 1024) * 1024 + *l)
                }
                None if *a >= CONTRACT_OPAQUE_BASE && *a < SITE_BASE => {
                    Prop::Atom(self.site_atom(bb, *a))
                }
                None => return None,
            },
            Prop::Forall(..) | Prop::Exists(..) | Prop::Pred(..) => return None,
        })
    }

    /// Ánh xạ tham số hợp đồng ← đối số của một lời gọi (chỉ int, độ dài lát, bool).
    fn arg_maps(
        &self,
        st: &AState,
        args: &[Operand],
    ) -> (
        BTreeMap<VarId, Term>,
        BTreeMap<VarId, Prop>,
        BTreeMap<u32, u32>,
    ) {
        let mut ints = BTreeMap::new();
        let mut props = BTreeMap::new();
        let mut keys = BTreeMap::new();
        for (j, a) in args.iter().enumerate() {
            let i = (j + 1) as VarId;
            if let Some(t) = self.term_of(st, a) {
                ints.insert(i, t);
            }
            if let Some(p) = self.prop_of(st, a) {
                props.insert(BOOL_BASE + i, p);
            }
            if let Some(k) = self.pred_key(st, a) {
                keys.insert(i, k as u32);
            }
            if let Operand::Copy(pl) | Operand::Move(pl) = a
                && pl.projection.is_empty()
                && let Some(atom) = self.slice_atom.get(&pl.local.index())
            {
                ints.insert(LEN_BASE + i, Term::Var(*atom));
            }
        }
        (ints, props, keys)
    }

    /// Kiểm kê GĐ1: ánh xạ biến TRƯỜNG tham số của hợp đồng `⊳` ← biến trường của đối số tại điểm gọi (giá trị lúc gọi = giá trị lúc vào của
    /// hàm được gọi). Chỉ khi đối số là local trần: `l` (tham số theo giá trị ⇒ `l.f`; tham số tham chiếu ⇒ `(*l).f`) hoặc biến tạm `&x`
    /// (`RefOf`, tham số tham chiếu ⇒ `x.f`), và biến trường phía gọi ĐANG được theo dõi. KHÔNG dùng cho `⊲`: thân hàm được gọi có thể đã ghi
    /// vào trường của tham số theo giá trị (bản sao của nó) trước khi `⊲` được kiểm. Thiếu ánh xạ ⇒ thế thất bại ⇒ không biểu diễn được.
    fn field_maps<'p>(
        &self,
        st: &AState,
        args: &[Operand],
        props: impl Iterator<Item = &'p Prop>,
        ints: &mut BTreeMap<VarId, Term>,
    ) {
        let mut vs = Vec::new();
        for p in props {
            p.vars(&mut vs, &mut Vec::new());
        }
        for v in vs {
            let Some((i, d, f)) = field_of(v) else {
                continue;
            };
            let Some(Operand::Copy(p) | Operand::Move(p)) =
                i.checked_sub(1).and_then(|k| args.get(k))
            else {
                continue;
            };
            if !p.projection.is_empty() {
                continue;
            }
            let l = p.local.index();
            let mut mine = field_slot(l, d, f);
            if let (true, Some(Def::RefOf(x))) = (d, st.defs.get(&l)) {
                mine = field_slot(*x, false, f);
            }
            if let Some(m) = mine
                && self.fvars.contains_key(&m)
            {
                ints.insert(v, Term::Var(m));
            }
        }
    }

    /// `⊳` tại một lời gọi trực tiếp: nghĩa vụ `Pre` cho từng hợp đồng; sau điểm gọi `⊳` đúng (sai thì đã abort).
    #[allow(clippy::too_many_arguments)]
    fn pres_common(
        &self,
        s: &mut AState,
        st: &AState,
        bb: usize,
        term: Option<&Terminator>,
        node: gt_ast::NodeId,
        generics: &[GTy],
        args: &[Operand],
        mut judge: Option<&mut Judge<'_>>,
    ) {
        let Some(cps) = self.info.pre.get(&node) else {
            return;
        };
        let (mut ints, props, keys) = self.arg_maps(st, args);
        self.field_maps(
            st,
            args,
            cps.iter().filter_map(|c| c.prop.as_ref()),
            &mut ints,
        );
        for (idx, cp) in cps.iter().enumerate() {
            let goal = cp
                .prop
                .as_ref()
                .and_then(|p| self.subst_prop_k(p, &ints, &props, &keys, bb));
            if let (Some(j), Some(term)) = (judge.as_deref_mut(), term) {
                let g = goal.clone().unwrap_or(Prop::Atom(self.unrep_atom(bb, idx)));
                let why = if let Some(u) = &cp.unchecked {
                    Some(format!("hợp đồng chứa phần không kiểm được lúc chạy: {u}"))
                } else if !args.iter().enumerate().all(|(i, a)| {
                    self.arg_is_copy(bb, i, a) || (unique_pre_on() && self.operand_is_unique_ref(a))
                }) {
                    Some(
                        "đối số không sao chép được (không Copy) nên không gọi được hợp đồng lúc chạy"
                            .to_string(),
                    )
                } else {
                    None
                };
                let runtime = match why {
                    None => Checkability::Runtime("contract:pre".to_string()),
                    Some(w) => Checkability::NotCheckable(w),
                };
                let ins = Insert::Pre {
                    block: bb as u32,
                    contract: cp.node,
                    generics: generics.to_vec(),
                    args: args.to_vec(),
                };
                j.judge_ob(
                    self,
                    st,
                    bb,
                    term,
                    ObKind::Pre,
                    g,
                    runtime,
                    Some(ins),
                    false,
                );
                j.relabel_loop(cp.has_loop);
            }
            if let Some(g) = goal {
                s.env.assume(&g, true);
                self.add_fact(s, &g, true);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn judge_pres(
        &self,
        s: &mut AState,
        st: &AState,
        bb: usize,
        term: &Terminator,
        node: gt_ast::NodeId,
        generics: &[GTy],
        args: &[Operand],
        j: &mut Judge<'_>,
    ) {
        self.pres_common(s, st, bb, Some(term), node, generics, args, Some(j));
    }

    fn assume_pres(
        &self,
        s: &mut AState,
        st: &AState,
        bb: usize,
        node: gt_ast::NodeId,
        args: &[Operand],
    ) {
        self.pres_common(s, st, bb, None, node, &[], args, None);
    }

    /// Sau lời gọi trực tiếp: `⊲` của callee đúng với `result := dest` (callee đã chứng minh hoặc kiểm lúc chạy ở thoát).
    fn assume_posts(
        &self,
        s: &mut AState,
        st: &AState,
        bb: usize,
        node: gt_ast::NodeId,
        args: &[Operand],
        dest: usize,
    ) {
        let Some(cps) = self.info.post.get(&node) else {
            return;
        };
        let (mut ints, mut props, keys) = self.arg_maps(st, args);
        // đối số có nhắc `dest` (x = f(x)): giá trị cũ của `dest` đã bị quên ⇒ không thế được
        let mentions_dest = ints.values().any(|t| {
            let mut v = Vec::new();
            t.vars(&mut v);
            v.iter().any(|x| Self::stamp_local(*x) == Some(dest))
        });
        if mentions_dest {
            return;
        }
        for cp in cps {
            let Some(p) = &cp.prop else { continue };
            let r = cp.arg_count as VarId;
            if self.tracked(dest) {
                ints.insert(r, Term::Var(dest as VarId));
            }
            if matches!(self.body.locals[dest].ty, GTy::Bool) {
                props.insert(BOOL_BASE + r, Prop::Atom(BOOL_BASE + dest as VarId));
            }
            if let Some(g) = self.subst_prop_k(p, &ints, &props, &keys, bb) {
                s.env.assume(&g, true);
                self.add_fact(s, &g, true);
            }
        }
    }

    fn ty_is_copy(t: &GTy) -> bool {
        match t {
            GTy::Int(_) | GTy::Float(_) | GTy::Bool | GTy::Char | GTy::Never => true,
            GTy::Ref(false, _) => true,
            GTy::Tuple(v) => v.iter().all(Self::ty_is_copy),
            GTy::Array(e, _) => Self::ty_is_copy(e),
            _ => false,
        }
    }

    fn local_is_copy(&self, l: usize) -> bool {
        match self.info.local_copy.get(&self.body.key) {
            Some(v) => v.get(l).copied().unwrap_or(false),
            None => Self::ty_is_copy(&self.body.locals[l].ty),
        }
    }

    /// Đối số là cả một local kiểu `&!T` (dùng cho cờ đo [`unique_pre_on`]).
    fn operand_is_unique_ref(&self, op: &Operand) -> bool {
        match op {
            Operand::Const(_) => false,
            Operand::Copy(p) | Operand::Move(p) => {
                p.projection.is_empty()
                    && matches!(self.body.locals[p.local.index()].ty, GTy::Ref(true, _))
            }
        }
    }

    /// Đối số thứ `i` của lời gọi ở cuối khối `bb` sao chép được, nên gọi được thân hợp đồng trước lời gọi mà không tiêu thụ nó.
    fn arg_is_copy(&self, bb: usize, i: usize, op: &Operand) -> bool {
        match op {
            Operand::Const(_) => true,
            Operand::Copy(p) | Operand::Move(p) if p.projection.is_empty() => {
                self.local_is_copy(p.local.index())
            }
            Operand::Copy(_) | Operand::Move(_) => self
                .info
                .copy_args
                .get(&self.body.key)
                .is_some_and(|s| s.contains(&(bb, i))),
        }
    }

    /// Nghĩa vụ `Post` ở một điểm thoát.
    fn judge_posts(&self, st: &AState, bb: usize, term: &Terminator, j: &mut Judge<'_>) {
        if self.body.kind != gt_mir::BodyKind::Fn {
            return;
        }
        let Some(cps) = self.info.post.get(&self.body.node) else {
            return;
        };
        let ret_op = Operand::Copy(gt_mir::Place::local(Local(0)));
        for (idx, cp) in cps.iter().enumerate() {
            let r = cp.arg_count as VarId;
            let mut ints: BTreeMap<VarId, Term> = BTreeMap::new();
            let mut props: BTreeMap<VarId, Prop> = BTreeMap::new();
            let mut keys: BTreeMap<u32, u32> = BTreeMap::new();
            let mut bad_param: Option<String> = None;
            let mut vs = Vec::new();
            let mut at = Vec::new();
            if let Some(p) = &cp.prop {
                p.vars(&mut vs, &mut at);
            }
            for i in 1..cp.arg_count.min(self.nl) {
                let used = vs
                    .iter()
                    .any(|v| *v == i as VarId || *v == LEN_BASE + i as VarId)
                    || at.iter().any(|a| {
                        *a == BOOL_BASE + i as VarId
                            || (*a >= PRED_BASE && ((*a - PRED_BASE) % 1024) as usize == i)
                    });
                if !used {
                    continue;
                }
                if self.assigns[i] > 0 || self.aliased[i] {
                    bad_param = Some(format!(
                        "hậu điều kiện nhắc tham số `{}` đã bị gán lại hoặc mượn `&!`",
                        Self::lname(self.body, i)
                    ));
                }
                ints.insert(i as VarId, Term::Var(i as VarId));
                keys.insert(i as u32, i as u32);
                props.insert(BOOL_BASE + i as VarId, Prop::Atom(BOOL_BASE + i as VarId));
                if let Some(a) = self.slice_atom.get(&i) {
                    ints.insert(LEN_BASE + i as VarId, Term::Var(*a));
                }
            }
            if let Some(t) = self.term_of(st, &ret_op) {
                ints.insert(r, t);
            }
            if let Some(p) = self.prop_of(st, &ret_op) {
                props.insert(BOOL_BASE + r, p);
            }
            // tham số bị gán lại / mượn `&!`: giá trị lúc vào đã mất ⇒ KHÔNG chứng minh bằng giá trị hiện tại (sẽ sai nghĩa)
            let goal = if bad_param.is_some() {
                None
            } else {
                cp.prop
                    .as_ref()
                    .and_then(|p| self.subst_prop_k(p, &ints, &props, &keys, bb))
            };
            let g = goal.unwrap_or(Prop::Atom(self.unrep_atom(bb, idx)));
            let params_copy = (1..self.nl.min(cp.arg_count)).all(|i| self.local_is_copy(i));
            let why = if let Some(b) = bad_param {
                Some(b)
            } else if let Some(u) = &cp.unchecked {
                Some(format!("hợp đồng chứa phần không kiểm được lúc chạy: {u}"))
            } else if !params_copy || !self.local_is_copy(0) {
                Some(
                    "tham số hoặc giá trị trả về không sao chép được (không Copy) nên không gọi được hợp đồng lúc chạy"
                        .to_string(),
                )
            } else {
                None
            };
            let runtime = match why {
                None => Checkability::Runtime("contract:post".to_string()),
                Some(w) => Checkability::NotCheckable(w),
            };
            let ins = Insert::Post {
                block: bb as u32,
                contract: cp.node,
                params: cp.arg_count,
            };
            j.judge_ob(
                self,
                st,
                bb,
                term,
                ObKind::Post,
                g,
                runtime,
                Some(ins),
                false,
            );
            j.relabel_loop(cp.has_loop);
        }
    }

    // ------------------------------------------------------------------ cạnh

    /// Trạng thái ở đầu mỗi khối kế tiếp (đã áp hiệu ứng terminator và thu hẹp theo cạnh). `judge`: sinh/giải nghĩa vụ tại `Assert`.
    fn edges(
        &self,
        st: &AState,
        bb: usize,
        term: &Terminator,
        mut judge: Option<&mut Judge<'_>>,
    ) -> Vec<(BasicBlock, AState)> {
        let out = self.edges_inner(st, bb, term, judge.as_deref_mut());
        // cạnh lùi tới đầu vòng có biến thể: nghĩa vụ "giảm nghiêm ngặt và bị chặn dưới" (M8)
        if let Some(j) = judge {
            for (tgt, s) in &out {
                let t = tgt.index();
                if self.rpo_pos[t] <= self.rpo_pos[bb]
                    && let Some(sps) = self.specs.get(&t)
                {
                    for sp in sps {
                        self.judge_variant_edge(s, bb, sp, j);
                    }
                }
            }
        }
        out
    }

    /// Nghĩa vụ của một ứng viên biến thể tại một cạnh lùi.
    fn judge_variant_edge(&self, s: &AState, bb: usize, sp: &LoopSpec, j: &mut Judge<'_>) {
        if DROP_VARIANT_FOR_TEST.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        // V3-12a: ánh xạ biến gốc → biến bóng RIÊNG của vòng này (không dùng chung giữa các vòng)
        let map: BTreeMap<VarId, Term> = self
            .ghosts
            .get(&(sp.head as usize))
            .into_iter()
            .flatten()
            .map(|(v, g)| (*v, Term::Var(*g)))
            .collect();
        // GÓI 7 S2.a (FB-C nghiêm trọng): biến bóng chỉ được cấp tới `GHOST_MAX_VARS`. Vòng bị thiếu bóng cho một biến của biến thể sẽ so với biến bóng
        // CŨ (chụp ở vòng trước, còn nằm trong trạng thái) ⇒ có thể "chứng minh" một vòng không dừng. Thiếu bóng riêng ⇒ KHÔNG ĐƯỢC chứng minh (Unknown ⇒ E0702).
        let own_ghosts = self.ghosts.get(&(sp.head as usize));
        let all_ghosted = match own_ghosts {
            // trường không được theo dõi (gốc bị mượn `&!`, hay thân không đọc nó) cũng vậy: không có gì cập nhật biến đó
            Some(g) => sp.vars.iter().all(|v| {
                g.iter().any(|(o, _)| o == v)
                    && (field_of(*v).is_none() || self.fvars.contains_key(v))
            }),
            None => false,
        };
        let goal = match Self::subst_term(&sp.term, &map).filter(|_| all_ghosted) {
            Some(old) => Prop::And(vec![
                Prop::Lt(sp.term.clone(), old.clone()),
                Prop::Le(Term::int(0), old),
            ]),
            None => Prop::Atom(self.unrep_atom(bb, sp.cand as usize)),
        };
        j.judge_core(
            self,
            s,
            bb,
            sp.span,
            sp.node,
            if sp.given {
                ObKind::Variant
            } else {
                ObKind::LoopBound
            },
            goal,
            Checkability::NotCheckable("điều kiện dừng không kiểm được lúc chạy".to_string()),
            None,
            false,
            Some((sp.head, sp.cand)),
        );
    }

    /// Lời gọi đệ quy trong cùng SCC: biến thể của callee tại đối số phải nhỏ hơn biến thể của hàm gọi tại tham số lúc vào (M8).
    fn judge_recursive_call(
        &self,
        st: &AState,
        bb: usize,
        term: &Terminator,
        callee: gt_ast::NodeId,
        args: &[Operand],
        j: &mut Judge<'_>,
    ) {
        let me = self.body.node;
        let (Some(sa), Some(sb)) = (self.info.scc.get(&me), self.info.scc.get(&callee)) else {
            return;
        };
        if sa != sb {
            return;
        }
        let (Some(own), Some(theirs)) = (
            self.info.fn_variant.get(&me),
            self.info.fn_variant.get(&callee),
        ) else {
            return;
        };
        let (ints, _props, _keys) = self.arg_maps(st, args);
        // biến thể của hàm gọi dùng GIÁ TRỊ LÚC VÀO của tham số: chỉ hợp lệ nếu tham số không bị gán lại/mượn `&!`
        let mut vs = Vec::new();
        own.vars(&mut vs);
        let own_ok = vs.iter().all(|v| {
            let l = if *v >= LEN_BASE {
                (*v - LEN_BASE) as usize
            } else {
                *v as usize
            };
            l < self.nl && self.assigns[l] == 0 && !self.aliased[l]
        });
        let goal = match (own_ok, Self::subst_term(theirs, &ints)) {
            (true, Some(now)) => Prop::And(vec![
                if self.info.variant_weak {
                    Prop::Le(now.clone(), own.clone())
                } else {
                    Prop::Lt(now.clone(), own.clone())
                },
                Prop::Le(Term::int(0), now),
            ]),
            _ => Prop::Atom(self.unrep_atom(bb, UNREP_SLOTS - 1)),
        };
        j.judge_core(
            self,
            st,
            bb,
            (term.source.span.start, term.source.span.end),
            term.source.node,
            ObKind::Variant,
            goal,
            Checkability::NotCheckable("điều kiện dừng không kiểm được lúc chạy".to_string()),
            None,
            false,
            None,
        );
    }

    fn edges_inner(
        &self,
        st: &AState,
        bb: usize,
        term: &Terminator,
        mut judge: Option<&mut Judge<'_>>,
    ) -> Vec<(BasicBlock, AState)> {
        let mut out = Vec::new();
        if st.env.is_dead() {
            return out;
        }
        let loc = loc_id(bb, self.body.blocks[bb].statements.len());
        match &term.kind {
            TerminatorKind::Goto(t) => out.push((*t, st.clone())),
            TerminatorKind::Unreachable => {}
            TerminatorKind::Return => {
                if let Some(j) = judge {
                    self.judge_posts(st, bb, term, j);
                }
            }
            TerminatorKind::Drop { target, .. } => out.push((*target, st.clone())),
            TerminatorKind::SwitchInt {
                discr,
                targets,
                otherwise,
            } => {
                let prop = self.prop_of(st, discr);
                let int_term = self.term_of(st, discr);
                for (val, tgt) in targets {
                    let mut s = st.clone();
                    if let Some(p) = &prop
                        && matches!(discr, Operand::Copy(_) | Operand::Move(_))
                    {
                        s.env.assume(p, *val != 0);
                        self.add_fact(&mut s, p, *val != 0);
                        self.push_pc(
                            &mut s,
                            if *val != 0 {
                                p.clone()
                            } else {
                                p.clone().not()
                            },
                        );
                    } else if let Some(t) = &int_term {
                        let k = Term::Int(I256::from_u128(*val));
                        s.env.assume(&Prop::Eq(t.clone(), k.clone()), true);
                        self.push_pc(&mut s, Prop::Eq(t.clone(), k));
                    } else {
                        self.push_pc(&mut s, Prop::Atom(OPAQUE_BASE + bb as VarId));
                    }
                    out.push((*tgt, s));
                }
                let mut s = st.clone();
                if let Some(p) = &prop
                    && targets.len() == 1
                    && targets[0].0 == 0
                {
                    s.env.assume(p, true);
                    self.add_fact(&mut s, p, true);
                    self.push_pc(&mut s, p.clone());
                } else if let Some(p) = &prop
                    && targets.len() == 1
                    && targets[0].0 == 1
                {
                    s.env.assume(p, false);
                    self.add_fact(&mut s, p, false);
                    self.push_pc(&mut s, p.clone().not());
                } else if let Some(t) = &int_term {
                    for (val, _) in targets {
                        let k = Term::Int(I256::from_u128(*val));
                        s.env.assume(&Prop::Ne(t.clone(), k.clone()), true);
                        self.push_pc(&mut s, Prop::Ne(t.clone(), k));
                    }
                } else {
                    self.push_pc(&mut s, Prop::Atom(OPAQUE_BASE + bb as VarId).not());
                }
                out.push((*otherwise, s));
            }
            TerminatorKind::Assert {
                cond,
                expected,
                kind,
                target,
            } => {
                let mut s = st.clone();
                let goal = self
                    .prop_of(st, cond)
                    .map(|p| if *expected { p } else { p.not() });
                if let (Some(j), Some(g)) = (judge.as_deref_mut(), goal.as_ref()) {
                    j.judge(self, st, bb, term, kind, g.clone());
                } else if let Some(j) = judge {
                    // không có định nghĩa của điều kiện: nghĩa vụ không giải được (nguyên tử mới)
                    j.judge(
                        self,
                        st,
                        bb,
                        term,
                        kind,
                        Prop::Atom(OPAQUE_BASE + bb as VarId),
                    );
                }
                // đường thất bại abort tức thì: sau Assert điều kiện đúng
                if let Some(g) = goal {
                    s.env.assume(&g, true);
                    self.add_fact(&mut s, &g, true);
                    self.push_pc(&mut s, g);
                } else {
                    self.push_pc(&mut s, Prop::Atom(OPAQUE_BASE + bb as VarId));
                }
                out.push((*target, s));
            }
            TerminatorKind::Call {
                callee,
                args,
                dest,
                target,
                ..
            } => {
                let mut s = st.clone();
                if let gt_mir::Callee::Fn { node, .. } = callee
                    && let Some(j) = judge.as_deref_mut()
                {
                    self.judge_recursive_call(st, bb, term, *node, args, j);
                }
                if let gt_mir::Callee::Fn { node, generics } = callee {
                    if let Some(j) = judge {
                        self.judge_pres(&mut s, st, bb, term, *node, generics, args, j);
                    } else {
                        self.assume_pres(&mut s, st, bb, *node, args);
                    }
                }
                if let Some(t) = target {
                    if !dest.projection.is_empty() {
                        // đích là một phần của local (`l.f = g()`): biến trường của `l` đổi (Kiểm kê GĐ1)
                        self.forget_fields(&mut s, dest.local.index());
                    }
                    if dest.projection.is_empty() {
                        let d = dest.local.index();
                        self.forget_local(&mut s, d, loc);
                        // R9 §8: lời gọi trực tiếp tới hàm có tóm tắt ⇒ đích nằm trong khoảng trả về của nó
                        if let gt_mir::Callee::Fn { node, .. } = callee
                            && let Some(iv) = self.info.ret_iv.get(node)
                            && self.tracked(d)
                        {
                            s.env.assign_interval(d as VarId, *iv);
                        }
                        self.vec_call(&mut s, callee, args, d);
                        // `<[T]>::len(&s)` = nguyên tử độ dài của gốc `s`
                        if let (
                            gt_mir::Callee::Fn { node, .. },
                            [Operand::Copy(a) | Operand::Move(a)],
                        ) = (callee, args.as_slice())
                            && self.len_callee.contains(node)
                            && a.projection.is_empty()
                            && let Some(atom) = self.slice_atom.get(&a.local.index())
                            && self.tracked(d)
                        {
                            let mut t = Term::Var(*atom);
                            if let Some(Def::Len { t: known }) = s.defs.get(&a.local.index()) {
                                t = known.clone();
                            }
                            s.env.assign(d as VarId, &t);
                            self.len_def(&mut s, d, t);
                        }
                        if let (gt_mir::Callee::Fn { node, .. }, [a]) = (callee, args.as_slice())
                            && let Some(pi) = self.info.pure_preds.get(node)
                            && matches!(self.body.locals[d].ty, GTy::Bool)
                            && let Some(key) = self.pred_key(st, a)
                        {
                            s.defs.insert(
                                d,
                                Def::Bool {
                                    p: Prop::Atom(PRED_BASE + pi * 1024 + key as u32),
                                },
                            );
                        }
                        if let gt_mir::Callee::Fn { node, .. } = callee {
                            self.assume_posts(&mut s, st, bb, *node, args, d);
                        }
                    }
                    out.push((*t, s));
                }
            }
        }
        out
    }

    /// ADR-M8-11: đích của `len()` chỉ mang định nghĩa "bằng độ dài" khi nó được gán đúng một lần (như `assign_local`). Biến `μ` còn
    /// được gán lại: sự kiện viết theo độ dài sẽ không gặp sự kiện viết theo chính nó ở điểm hợp; quan hệ bằng nhau đã nằm trong `env`.
    fn len_def(&self, s: &mut AState, d: usize, t: Term) {
        let decl = &self.body.locals[d];
        // `env` chỉ giữ được `d = len` khi CẢ `d` lẫn nguyên tử độ dài nằm trong zone; thiếu một bên thì định nghĩa là chỗ duy nhất
        // nhớ quan hệ đó, giữ như cũ
        let mut vs = Vec::new();
        t.vars(&mut vs);
        let in_env = s.env.in_zone(d as VarId) && vs.iter().all(|v| s.env.in_zone(*v));
        if matches!(decl.kind, LocalKind::User { .. }) && decl.mutable && in_env {
            return;
        }
        s.defs.insert(d, Def::Int { t });
    }

    /// R9 §6: hiệu ứng của một phép `Vec` lên độ dài `LEN_BASE + v` của `Vec` theo dõi được (`vec_len_scan` đã bảo đảm mọi thay đổi của
    /// `v` đều đi qua đây). Đích `d` đã bị quên.
    fn vec_call(&self, s: &mut AState, callee: &gt_mir::Callee, args: &[Operand], d: usize) {
        let gt_mir::Callee::Fn { node, .. } = callee else {
            return;
        };
        let Some(op) = self.vec_ops.get(node).copied() else {
            return;
        };
        if s.env.is_dead() {
            return;
        }
        let v = if op == VecOp::New {
            d
        } else {
            match args.first() {
                Some(Operand::Copy(p) | Operand::Move(p)) if p.projection.is_empty() => {
                    match self.vec_ref.get(&p.local.index()) {
                        Some(v) => *v,
                        None => return,
                    }
                }
                _ => return,
            }
        };
        if !self.vec_len.contains(&v) {
            return;
        }
        let len = LEN_BASE + v as VarId;
        match op {
            VecOp::New => {
                self.purge(s, v);
                s.env.assign(len, &Term::int(0));
            }
            VecOp::Push => {
                self.purge(s, v);
                s.env.assign(len, &Term::add(Term::Var(len), Term::int(1)));
            }
            VecOp::Truncate => {
                self.purge(s, v);
                s.env.forget(len);
            }
            VecOp::Reserve => {}
            VecOp::Len => {
                if self.tracked(d) {
                    let t = Term::Var(len);
                    s.env.assign(d as VarId, &t);
                    self.len_def(s, d, t);
                }
            }
            VecOp::AsSlice => {
                if let Some(a) = self.slice_atom.get(&d) {
                    s.env.assume(&Prop::Eq(Term::Var(*a), Term::Var(len)), true);
                }
            }
        }
    }

    /// Hiệu ứng của cả khối lên trạng thái đầu, rồi các cạnh ra.
    /// ADR-M8-04: các trạng thái VÀO khối `bb`, một cho mỗi đường đi ngược (không hợp ở điểm nối). Dừng ở đầu vòng lặp, khi hết độ sâu, hoặc
    /// khi quá nhiều đường: khi đó dùng trạng thái đã hợp. Hợp của các trạng thái trả về vẫn phủ mọi trạng thái thật ở `bb`.
    fn paths_into(&self, states: &[Option<AState>], bb: usize, depth: u32) -> Vec<AState> {
        let joined = || states[bb].iter().cloned().collect();
        let preds: Vec<usize> = self
            .rpo
            .iter()
            .map(|b| b.index())
            .filter(|p| {
                self.body.blocks[*p]
                    .terminator
                    .iter()
                    .flat_map(|t| t.kind.successors())
                    .any(|x| x.index() == bb)
            })
            .collect();
        let loop_head = preds.iter().any(|p| self.rpo_pos[bb] <= self.rpo_pos[*p]);
        if depth == 0 || preds.is_empty() || loop_head {
            return joined();
        }
        let mut out = Vec::new();
        for p in preds {
            for before in self.paths_into(states, p, depth - 1) {
                for (t, s) in self.block_out(&before, p, None) {
                    if t.index() == bb {
                        out.push(s);
                    }
                }
                if out.len() > SPLIT_PATHS {
                    return joined();
                }
            }
        }
        out
    }

    /// ADR-M8-04: nghĩa vụ biến thể không chứng minh được trên trạng thái đã hợp được thử lại trên TỪNG đường vào cạnh lùi. Chỉ khi MỌI đường
    /// đều chứng minh được thì thay nghĩa vụ cũ bằng các nghĩa vụ theo đường (mỗi cái tự kiểm được); ngược lại giữ nguyên.
    fn split_variants(
        &self,
        states: &[Option<AState>],
        bb: usize,
        start: usize,
        j: &mut Judge<'_>,
    ) {
        let failed: Vec<(usize, (u32, u32))> = (start..j.out.len())
            .filter(|i| !matches!(j.out[*i].status, Status::Discharged { .. }))
            .filter_map(|i| j.out[i].tag.map(|t| (i, t)))
            .collect();
        if failed.is_empty() {
            return;
        }
        let paths = self.paths_into(states, bb, SPLIT_DEPTH);
        if paths.len() < 2 {
            return;
        }
        // duyệt ngược để chỉ số còn lại không đổi khi thay một mục
        for (i, (head, cand)) in failed.into_iter().rev() {
            let Some(sp) = self
                .specs
                .get(&(head as usize))
                .and_then(|v| v.iter().find(|s| s.cand == cand))
            else {
                continue;
            };
            let mark = j.out.len();
            for before in &paths {
                for (t, s) in self.block_out(before, bb, None) {
                    if t.index() == head as usize {
                        self.judge_variant_edge(&s, bb, sp, j);
                    }
                }
            }
            let proved = j.out.len() > mark
                && j.out[mark..]
                    .iter()
                    .all(|x| matches!(x.status, Status::Discharged { .. }));
            if proved {
                j.out.remove(i);
            } else {
                j.out.truncate(mark);
            }
        }
    }

    /// ADR-M8-13: như `split_variants`, cho hậu điều kiện ở khối `Return`. `⎇ c { a } ⇝ { b }` với `⊲ result == a ∨ result == b` đúng trên từng
    /// đường nhưng không trên trạng thái đã hợp.
    fn split_posts(&self, states: &[Option<AState>], bb: usize, start: usize, j: &mut Judge<'_>) {
        let block = &self.body.blocks[bb];
        let Some(
            term @ Terminator {
                kind: TerminatorKind::Return,
                ..
            },
        ) = &block.terminator
        else {
            return;
        };
        let proved = |x: &Judged| matches!(x.status, Status::Discharged { .. });
        // `judge_posts` sinh đúng một nghĩa vụ cho mỗi hậu điều kiện, theo cùng thứ tự ở mọi lần gọi
        let posts = j.out.len() - start;
        if j.out[start..].iter().all(proved) {
            return;
        }
        let paths = self.paths_into(states, bb, SPLIT_DEPTH);
        if paths.len() < 2 {
            return;
        }
        let mark = j.out.len();
        for before in paths {
            let mut s = before;
            for (i, stmt) in block.statements.iter().enumerate() {
                self.step_stmt(&mut s, stmt, loc_id(bb, i));
            }
            self.judge_posts(&s, bb, term, j);
        }
        let mut split = j.out.split_off(mark);
        for k in (0..posts).rev() {
            if proved(&j.out[start + k]) || !split.iter().skip(k).step_by(posts).all(proved) {
                continue;
            }
            // chỗ chèn kiểm tra chỉ có một, dù nghĩa vụ được chứng minh trên nhiều đường
            let mut mine: Vec<Judged> = split
                .iter_mut()
                .skip(k)
                .step_by(posts)
                .map(|x| x.clone())
                .collect();
            for x in mine.iter_mut().skip(1) {
                x.proven_insert = None;
            }
            j.out.splice(start + k..=start + k, mine);
        }
    }

    fn block_out(
        &self,
        st: &AState,
        bb: usize,
        judge: Option<&mut Judge<'_>>,
    ) -> Vec<(BasicBlock, AState)> {
        let mut s = st.clone();
        // đầu vòng có biến thể: chụp giá trị các biến của biến thể vào biến bóng (quan hệ zone `x = bóng` được dịch qua thân vòng)
        if let Some(gs) = self.ghosts.get(&bb)
            && !s.env.is_dead()
        {
            for (v, g) in gs {
                s.env.assign(*g, &Term::Var(*v));
            }
        }
        let b = &self.body.blocks[bb];
        for (i, stmt) in b.statements.iter().enumerate() {
            self.step_stmt(&mut s, stmt, loc_id(bb, i));
        }
        match &b.terminator {
            Some(t) => self.edges(&s, bb, t, judge),
            None => vec![],
        }
    }
}

/// ADR-M8-04: giới hạn tách đường (số khối đi ngược và số đường).
const SPLIT_DEPTH: u32 = 4;
const SPLIT_PATHS: usize = 16;

/// Bộ gom/giải nghĩa vụ.
pub struct Judge<'p> {
    pub prover: &'p mut dyn Prover,
    pub budget_per_ob: u64,
    pub out: Vec<Judged>,
    pub discharged: BTreeSet<u32>,
    pub key: String,
    pub ordinal: usize,
}

impl Judge<'_> {
    /// nghĩa vụ vừa thêm là hợp đồng có vòng lặp: đổi ghi chú thành N0903
    fn relabel_loop(&mut self, has_loop: bool) {
        if has_loop
            && let Some(j) = self.out.last_mut()
            && let Status::Lowered { note } = &mut j.status
        {
            *note = "N0903";
        }
    }

    fn judge(
        &mut self,
        cx: &Ctx<'_>,
        st: &AState,
        bb: usize,
        term: &Terminator,
        kind: &AssertKind,
        goal: Prop,
    ) {
        self.judge_ob(
            cx,
            st,
            bb,
            term,
            Ctx::kind_of(kind),
            goal,
            Checkability::Runtime(format!("assert:{}", kind.name())),
            None,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn judge_ob(
        &mut self,
        cx: &Ctx<'_>,
        st: &AState,
        bb: usize,
        term: &Terminator,
        kind: ObKind,
        goal: Prop,
        runtime: Checkability,
        insert: Option<Insert>,
        is_assert: bool,
    ) {
        self.judge_core(
            cx,
            st,
            bb,
            (term.source.span.start, term.source.span.end),
            term.source.node,
            kind,
            goal,
            runtime,
            insert,
            is_assert,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn judge_core(
        &mut self,
        cx: &Ctx<'_>,
        st: &AState,
        bb: usize,
        span: (u32, u32),
        node: gt_ast::NodeId,
        kind: ObKind,
        goal: Prop,
        runtime: Checkability,
        insert: Option<Insert>,
        is_assert: bool,
        tag: Option<(u32, u32)>,
    ) {
        let goal = if GOAL_FOLD.load(std::sync::atomic::Ordering::SeqCst) {
            goal.folded()
        } else {
            goal
        };
        let (vars, atoms, hyps) = cx.hyps_for(st, &goal, false);
        let mut ob = Obligation {
            id: format!("{}#{}", self.key, self.ordinal),
            kind,
            body: self.key.clone(),
            block: bb as u32,
            stmt: cx.body.blocks[bb].statements.len() as u32,
            span,
            vars,
            atoms,
            goal,
            hyps,
            runtime,
        };
        self.ordinal += 1;
        let mut b = Budget::new(self.budget_per_ob);
        let mut verdict = self.prover.prove(&ob, &mut b);
        // A2 bước 2: trước hết nghĩa vụ như Phase 1 (không sự kiện — không bao giờ kém hơn trước); chưa chứng minh được ⇒ thử lại có sự kiện
        // tuyến tính. Cả hai đường đều qua kernel; nghĩa vụ ghi lại là nghĩa vụ ĐÃ dùng cho phán quyết cuối.
        if !matches!(verdict, Verdict::Proved(_)) {
            let (fvars, fatoms, fhyps) = cx.hyps_for(st, &ob.goal, true);
            if fhyps != ob.hyps {
                let fob = Obligation {
                    vars: fvars,
                    atoms: fatoms,
                    hyps: fhyps,
                    ..ob.clone()
                };
                let mut fb = Budget::new(self.budget_per_ob);
                if let v @ Verdict::Proved(_) = self.prover.prove(&fob, &mut fb) {
                    verdict = v;
                    ob = fob;
                }
            }
        }
        let status = match verdict {
            Verdict::Proved(c) => {
                if is_assert {
                    self.discharged.insert(bb as u32);
                }
                Status::Discharged {
                    prover: self.prover.name(),
                    cert: c.0,
                }
            }
            Verdict::Refuted {
                everywhere: true, ..
            } => Status::DefinitelyFalse,
            _ => match &ob.runtime {
                Checkability::Runtime(_) => Status::Lowered {
                    note: match ob.kind {
                        ObKind::Overflow | ObKind::NegMin => "N0601",
                        ObKind::Index | ObKind::SliceRange => "N0602",
                        ObKind::DivZero | ObKind::RemZero | ObKind::DivOverflow => "N0603",
                        ObKind::Pre => "N0901",
                        ObKind::Post => "N0902",
                        ObKind::Invariant => "N0904",
                        ObKind::Fuel => "N0905",
                        _ => "N0604",
                    },
                },
                Checkability::NotCheckable(w) => Status::Rejected { why: w.clone() },
            },
        };
        let proven_insert = if matches!(status, Status::Discharged { .. })
            && matches!(ob.runtime, Checkability::Runtime(_))
        {
            insert.clone()
        } else {
            None
        };
        // chương trình có lỗi ĐỎ không được chạy, nhưng MIR vẫn giữ nghĩa abort (oracle so sánh được)
        let insert = if matches!(status, Status::Lowered { .. } | Status::DefinitelyFalse) {
            insert
        } else {
            None
        };
        self.out.push(Judged {
            node,
            ob,
            status,
            insert,
            proven_insert,
            tag,
        });
    }
}

fn gt_dataflow_rpo(body: &Body) -> Vec<BasicBlock> {
    // RPO tất định theo thứ tự successors của terminator (cùng quy ước của gt-dataflow)
    let n = body.blocks.len();
    let mut seen = vec![false; n];
    let mut post = Vec::new();
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    seen[0] = true;
    while let Some((b, i)) = stack.pop() {
        let succ: Vec<BasicBlock> = body.blocks[b]
            .terminator
            .as_ref()
            .map_or(vec![], |t| t.kind.successors());
        if i < succ.len() {
            stack.push((b, i + 1));
            let s = succ[i].index();
            if !seen[s] {
                seen[s] = true;
                stack.push((s, 0));
            }
        } else {
            post.push(BasicBlock(b as u32));
        }
    }
    post.reverse();
    post
}

/// Phân tích một thân; `prover` giải từng nghĩa vụ.
pub fn analyze_body(body: &Body, info: &ProgInfo, prover: &mut dyn Prover) -> BodyReport {
    let mut rep = BodyReport {
        key: body.key.clone(),
        ..BodyReport::default()
    };
    let mut cx = Ctx::new(body, info, true);
    rep.zone_dropped = cx.zone_dropped.clone();
    let mut steps = 0u64;
    let mut states = match fixpoint(&cx, &mut steps) {
        Some(s) => s,
        None => {
            // hết ngân sách: bỏ quan hệ zone và chạy lại
            rep.budget_exhausted = true;
            cx = Ctx::new(body, info, false);
            steps = 0;
            match fixpoint(&cx, &mut steps) {
                Some(s) => s,
                None => {
                    // vẫn vượt: mọi nghĩa vụ là Unknown (giữ mọi check)
                    let mut judged_none = NoProver;
                    let mut judge = Judge {
                        prover: &mut judged_none,
                        budget_per_ob: 0,
                        out: vec![],
                        discharged: BTreeSet::new(),
                        key: body.key.clone(),
                        ordinal: 0,
                    };
                    collect_unknown(&cx, &mut judge);
                    rep.judged = judge.out;
                    return rep;
                }
            }
        }
    };
    match settle(&cx, states) {
        Ok((s, rejected)) => {
            states = s;
            rep.narrowing_rejected = rejected;
        }
        Err(e) => {
            rep.ice = Some(e);
            return rep;
        }
    }
    // đầu vòng nào có cạnh lùi KHẢ THI (cùng tiêu chí với việc sinh nghĩa vụ biến thể ở `edges`)?
    let mut live_back: BTreeSet<u32> = BTreeSet::new();
    for b in &cx.rpo {
        let bb = b.index();
        if let Some(s) = &states[bb] {
            for (tgt, _) in cx.block_out(s, bb, None) {
                let t = tgt.index();
                if cx.rpo_pos[t] <= cx.rpo_pos[bb] && cx.specs.contains_key(&t) {
                    live_back.insert(t as u32);
                }
            }
        }
    }
    rep.no_back_edge_heads = cx
        .specs
        .keys()
        .map(|h| *h as u32)
        .filter(|h| !live_back.contains(h))
        .collect();
    let mut judge = Judge {
        prover,
        budget_per_ob: 1 << 16,
        out: vec![],
        discharged: BTreeSet::new(),
        key: body.key.clone(),
        ordinal: 0,
    };
    for b in &cx.rpo {
        let bb = b.index();
        if let Some(s) = &states[bb] {
            let start = judge.out.len();
            let _ = cx.block_out(s, bb, Some(&mut judge));
            cx.split_variants(&states, bb, start, &mut judge);
            cx.split_posts(&states, bb, start, &mut judge);
        }
    }
    rep.judged = judge.out;
    rep.discharged_blocks = judge.discharged;
    if cx.unrep_ice.get() {
        rep.ice = Some(format!(
            "lời gọi có hơn {} hợp đồng `⊳`/`⊲` (giới hạn {} nguyên tử không biểu diễn được mỗi lời gọi): tách hàm hoặc gộp điều kiện",
            UNREP_SLOTS - 2,
            UNREP_SLOTS - 1
        ));
    }
    rep
}

struct NoProver;
impl Prover for NoProver {
    fn name(&self) -> &'static str {
        "none"
    }
    fn prove(&mut self, _: &Obligation, _: &mut Budget) -> Verdict {
        Verdict::Unknown
    }
}

fn collect_unknown(cx: &Ctx<'_>, judge: &mut Judge<'_>) {
    let init = cx.init();
    for b in &cx.rpo {
        let bb = b.index();
        let _ = cx.block_out(&init, bb, Some(judge));
    }
}

/// Số lần đổi đầu tiên của một khối mà hợp/widening còn làm chặt zone CŨ bằng khoảng. Làm chặt mãi thì cạnh vào vòng lặp thêm lại ràng buộc
/// widening vừa bỏ và chuỗi không dừng (FB-WIDEN-1: `e ≔ u as u8` trong vòng lặp chạy hết 400 000 bước rồi mất mọi chứng minh của thân
/// hàm). Sau số lần này trạng thái cũ giữ nguyên: mỗi ô zone chỉ nới ra, và ở đầu vòng thì rụng hẳn.
const TIGHT_VISITS: u32 = 8;

/// Lặp tới điểm cố định (RPO) với widening tại đầu vòng lặp; `None` nếu vượt ngân sách bước.
fn fixpoint(cx: &Ctx<'_>, steps: &mut u64) -> Option<Vec<Option<AState>>> {
    let n = cx.body.blocks.len();
    if n > UNREP_MAX_BLOCKS {
        // nguyên tử `unrep` không còn đơn ánh ngoài miền ⇒ không phân tích (giữ mọi check; FB-C26)
        return None;
    }
    let mut states: Vec<Option<AState>> = vec![None; n];
    states[0] = Some(cx.init());
    let mut visits = vec![0u32; n];
    let mut heads = vec![false; n];
    for b in &cx.rpo {
        let bb = b.index();
        for x in cx.body.blocks[bb]
            .terminator
            .iter()
            .flat_map(|t| t.kind.successors())
        {
            if cx.rpo_pos[x.index()] <= cx.rpo_pos[bb] {
                heads[x.index()] = true;
            }
        }
    }
    loop {
        let mut changed = false;
        for b in &cx.rpo {
            let bb = b.index();
            let Some(s) = states[bb].clone() else {
                continue;
            };
            *steps += 1;
            if *steps > MAX_BLOCK_STEPS {
                return None;
            }
            for (tgt, out) in cx.block_out(&s, bb, None) {
                let t = tgt.index();
                let back_edge = cx.rpo_pos[t] <= cx.rpo_pos[bb];
                let new = match &states[t] {
                    None => out,
                    Some(old) => {
                        let tighten = visits[t] < TIGHT_VISITS;
                        let joined = old.join_with(&out, tighten);
                        if *steps > STALL_STEPS && heads[t] {
                            // ADR-M8-05
                            old.widen(&joined, &cx.thresholds, false)
                        } else if back_edge && visits[t] >= 1 {
                            old.widen(&joined, &cx.thresholds, tighten)
                        } else {
                            joined
                        }
                    }
                };
                if states[t].as_ref() != Some(&new) {
                    states[t] = Some(new);
                    visits[t] += 1;
                    changed = true;
                }
            }
        }
        if !changed {
            return Some(states);
        }
    }
}

/// Chốt trạng thái cuối từ điểm cố định widening `pre` (FB-G2-03, Gemini G2-03 — hàng rào độc lập cho MỌI đường, không chỉ khi narrowing bị bác):
/// 1. `pre` phải là hậu-điểm-cố-định CHẶT (`env`, `facts`, `defs`) — nếu không: ICE (không bao giờ nạp kernel giả thiết không được mọi cạnh vào bảo đảm);
/// 2. mỗi lượt narrowing `S(k-1) → S(k)` phải là bước GIẢM hợp lệ (`check_descending`): `S(k)[b]` hoặc giữ nguyên `S(k-1)[b]`, hoặc được mọi cạnh vào
///    tính từ `S(k-1)` bảo đảm (`env ⊑`, `facts ⊆`, `defs ⊆`). Đúng đắn theo quy nạp: `S(k-1)` đúng ⇒ ảnh của nó qua hàm chuyển (đúng) cũng đúng;
/// 3. như trước, trạng thái narrowing còn phải là hậu-điểm-cố-định trên `env`. Hỏng 2 hoặc 3 ⇒ dùng `pre` (đã qua 1).
fn settle(cx: &Ctx<'_>, pre: Vec<Option<AState>>) -> Result<(Vec<Option<AState>>, bool), String> {
    check_post_fixpoint(cx, &pre, true)?;
    let mut states = pre.clone();
    let mut ok = true;
    for _ in 0..NARROW_PASSES {
        let prev = states.clone();
        narrow_pass(cx, &mut states);
        if check_descending(cx, &prev, &states).is_err() {
            ok = false;
            break;
        }
    }
    if ok && check_post_fixpoint(cx, &states, false).is_ok() {
        Ok((states, false))
    } else {
        Ok((pre, true))
    }
}

const NARROW_PASSES: usize = 2;

/// Kiểm một lượt narrowing độc lập với `narrow_pass`: khối vào giữ nguyên; khối không tới được giữ không tới được; khối đổi trạng thái phải được
/// MỌI cạnh vào sống (tính từ `prev`) bảo đảm cả `env` lẫn `facts`/`defs`.
fn check_descending(
    cx: &Ctx<'_>,
    prev: &[Option<AState>],
    next: &[Option<AState>],
) -> Result<(), String> {
    let n = cx.body.blocks.len();
    let mut incoming: Vec<Vec<AState>> = vec![Vec::new(); n];
    for b in &cx.rpo {
        let bb = b.index();
        let Some(s) = &prev[bb] else { continue };
        for (tgt, out) in cx.block_out(s, bb, None) {
            if !out.env.is_dead() {
                incoming[tgt.index()].push(out);
            }
        }
    }
    for bb in 0..n {
        match (&prev[bb], &next[bb]) {
            (_, None) | (None, Some(_)) if prev[bb] != next[bb] => {
                return Err(format!("narrowing đổi khả năng tới được của bb{bb}"));
            }
            (Some(p), Some(t)) if p != t => {
                if bb == 0 {
                    return Err("narrowing đổi trạng thái khối vào".into());
                }
                for out in &incoming[bb] {
                    if !(out.env.leq(&t.env)
                        && t.facts.iter().all(|f| out.facts.contains(f))
                        && t.defs.iter().all(|(k, d)| def_holds(out, *k, d)))
                    {
                        return Err(format!(
                            "narrowing tại bb{bb} không được một cạnh vào bảo đảm"
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Một lượt narrowing: thay trạng thái bằng giá trị tính lại từ các cạnh vào nếu mạnh hơn (⊑).
fn narrow_pass(cx: &Ctx<'_>, states: &mut [Option<AState>]) {
    let n = cx.body.blocks.len();
    {
        let mut incoming: Vec<Option<AState>> = vec![None; n];
        incoming[0] = Some(cx.init());
        for b in &cx.rpo {
            let bb = b.index();
            let Some(s) = states[bb].clone() else {
                continue;
            };
            for (tgt, out) in cx.block_out(&s, bb, None) {
                let t = tgt.index();
                incoming[t] = Some(match incoming[t].take() {
                    None => out,
                    Some(o) => o.join(&out),
                });
            }
        }
        for (bb, inc) in incoming.into_iter().enumerate() {
            if let (Some(i), Some(old)) = (inc, states[bb].as_ref())
                && i.env.leq(&old.env)
                && bb != 0
            {
                states[bb] = Some(i);
            }
        }
    }
}

/// Kiểm HẬU-ĐIỂM-CỐ-ĐỊNH độc lập với đường widening/narrowing: mọi cạnh `b → s` phải thoả `out(b → s).env ⊑ state(s).env`.
fn check_post_fixpoint(
    cx: &Ctx<'_>,
    states: &[Option<AState>],
    strict_meta: bool,
) -> Result<(), String> {
    for b in &cx.rpo {
        let bb = b.index();
        let Some(s) = &states[bb] else { continue };
        for (tgt, out) in cx.block_out(s, bb, None) {
            if out.env.is_dead() {
                continue;
            }
            match &states[tgt.index()] {
                // FB-C40 (Gemini G-06): `facts`/`defs` của đích phải được MỌI đường tới bảo đảm (hợp = giao) — nếu không, kernel nhận một giả thiết
                // mà một cạnh vào không chứng minh. Kiểm độc lập với `join`/`widen`/`narrow`.
                // `strict_meta` chỉ đặt cho điểm cố định của WIDENING (`settle` kiểm nó LUÔN LUÔN); trạng thái đã narrowing có `facts` là GIAO các `out` của
                // trạng thái cũ (đúng, nhưng không cần là điểm cố định của `facts`) ⇒ ở đây chỉ kiểm `env`; `facts`/`defs` của nó do `check_descending` kiểm.
                Some(t)
                    if out.env.leq(&t.env)
                        && (!strict_meta
                            || (t.facts.iter().all(|f| out.facts.contains(f))
                                && t.defs.iter().all(|(k, d)| def_holds(&out, *k, d)))) => {}
                _ => {
                    return Err(format!(
                        "trạng thái cuối không phải hậu-điểm-cố-định tại cạnh bb{bb} → bb{}",
                        tgt.index()
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Báo cáo ngắn của một thân (cho test/CLI).
#[must_use]
pub fn summarize(r: &BodyReport) -> (usize, usize, usize, usize) {
    let mut d = 0;
    let mut l = 0;
    let mut f = 0;
    let mut x = 0;
    for j in &r.judged {
        match j.status {
            Status::Discharged { .. } => d += 1,
            Status::Lowered { .. } => l += 1,
            Status::DefinitelyFalse => f += 1,
            Status::Rejected { .. } => x += 1,
        }
    }
    (d, l, f, x)
}

#[allow(dead_code)]
fn _use(_: Local) {}

// ====================================================================== trích mệnh đề hợp đồng

fn walk_paths(
    cx: &Ctx<'_>,
    st: AState,
    bb: usize,
    out: &mut Vec<Prop>,
    visiting: &mut [bool],
    budget: &mut usize,
) -> bool {
    if st.env.is_dead() {
        return true;
    }
    if visiting[bb] || *budget == 0 {
        return false;
    }
    visiting[bb] = true;
    let mut s = st;
    let b = &cx.body.blocks[bb];
    for (i, stmt) in b.statements.iter().enumerate() {
        cx.step_stmt(&mut s, stmt, loc_id(bb, i));
    }
    let ok = match &b.terminator {
        None => false,
        Some(t) => match &t.kind {
            TerminatorKind::Unreachable => true,
            TerminatorKind::Return => {
                let ret = Operand::Copy(gt_mir::Place::local(Local(0)));
                let v = cx.prop_of(&s, &ret).unwrap_or(Prop::Atom(BOOL_BASE));
                let mut conj = s.pc.clone();
                conj.push(v);
                out.push(Prop::and(conj));
                *budget -= 1;
                true
            }
            _ => {
                let mut ok = true;
                for (tg, ns) in cx.edges(&s, bb, t, None) {
                    if !walk_paths(cx, ns, tg.index(), out, visiting, budget) {
                        ok = false;
                        break;
                    }
                }
                ok
            }
        },
    };
    visiting[bb] = false;
    ok
}

fn canon_term(t: &Term, argc: u32) -> Option<Term> {
    Some(match t {
        Term::Int(_) => t.clone(),
        Term::Var(v) => {
            let ok = (1..=argc).contains(v)
                || (v > &LEN_BASE && *v <= LEN_BASE + argc)
                || field_of(*v).is_some_and(|(l, _, _)| (1..=argc as usize).contains(&l));
            if !ok {
                return None;
            }
            t.clone()
        }
        Term::Add(a, b) => Term::add(canon_term(a, argc)?, canon_term(b, argc)?),
        Term::Sub(a, b) => Term::sub(canon_term(a, argc)?, canon_term(b, argc)?),
        Term::Mul(a, b) => Term::mul(canon_term(a, argc)?, canon_term(b, argc)?),
        Term::Neg(a) => Term::Neg(Box::new(canon_term(a, argc)?)),
        Term::Uf(..) => return None,
    })
}

fn canon_prop(
    p: &Prop,
    argc: u32,
    map: &mut BTreeMap<VarId, VarId>,
    counter: &mut u32,
) -> Option<Prop> {
    let mut sub = |q: &Prop| canon_prop(q, argc, map, counter);
    Some(match p {
        Prop::True | Prop::False => p.clone(),
        Prop::Le(a, b) => Prop::Le(canon_term(a, argc)?, canon_term(b, argc)?),
        Prop::Lt(a, b) => Prop::Lt(canon_term(a, argc)?, canon_term(b, argc)?),
        Prop::Eq(a, b) => Prop::Eq(canon_term(a, argc)?, canon_term(b, argc)?),
        Prop::Ne(a, b) => Prop::Ne(canon_term(a, argc)?, canon_term(b, argc)?),
        Prop::And(v) => Prop::And(v.iter().map(&mut sub).collect::<Option<_>>()?),
        Prop::Or(v) => Prop::Or(v.iter().map(&mut sub).collect::<Option<_>>()?),
        Prop::Not(q) => Prop::Not(Box::new(sub(q)?)),
        Prop::Atom(a) => {
            // nguyên tử bool của THAM SỐ giữ nguyên (có nghĩa ở hàm); mọi nguyên tử khác thành nguyên tử riêng của hợp đồng
            if (*a > BOOL_BASE && *a <= BOOL_BASE + argc)
                || (*a >= PRED_BASE && (1..=argc).contains(&((*a - PRED_BASE) % 1024)))
            {
                Prop::Atom(*a)
            } else {
                let id = *map.entry(*a).or_insert_with(|| {
                    let n = CONTRACT_OPAQUE_BASE + *counter;
                    *counter += 1;
                    n
                });
                Prop::Atom(id)
            }
        }
        Prop::Forall(..) | Prop::Exists(..) | Prop::Pred(..) => return None,
    })
}

/// Trích mệnh đề "hợp đồng đánh giá xong (không abort) và trả `true`" từ thân hợp đồng (không vòng lặp, ≤ 512 đường).
/// `None` nếu không biểu diễn được. Mệnh đề chỉ nhắc `Var(1..=n)`, `Var(LEN_BASE+1..)` và nguyên tử riêng.
pub fn extract_contract(body: &Body, info: &ProgInfo, counter: &mut u32) -> Option<Prop> {
    extract_contract_fields(body, info, counter).map(|(p, _)| p)
}

/// Như `extract_contract`, kèm kiểu nguyên của các biến TRƯỜNG tham số mà mệnh đề nhắc tới (Kiểm kê GĐ1).
pub fn extract_contract_fields(
    body: &Body,
    info: &ProgInfo,
    counter: &mut u32,
) -> Option<(Prop, Vec<(VarId, Ty)>)> {
    let mut cx = Ctx::new(body, info, false);
    cx.record_pc = true;
    let init = cx.init();
    let n = body.blocks.len();
    let mut paths = Vec::new();
    let mut visiting = vec![false; n];
    let mut budget = 512usize;
    if !walk_paths(&cx, init, 0, &mut paths, &mut visiting, &mut budget) {
        return None;
    }
    let p = match paths.len() {
        0 => Prop::False,
        1 => paths.remove(0),
        _ => Prop::Or(paths),
    };
    let mut map = BTreeMap::new();
    let p = canon_prop(&p, body.arg_count as u32, &mut map, counter)?;
    let mut vs = Vec::new();
    p.vars(&mut vs, &mut Vec::new());
    vs.sort_unstable();
    vs.dedup();
    let mut ftys = Vec::new();
    for v in vs {
        if field_of(v).is_some() {
            // biến trường trong mệnh đề luôn đến từ `term_of` của thân này ⇒ đã khai báo; thiếu ⇒ không biểu diễn được (fail-closed)
            ftys.push((v, *cx.fvars.get(&v)?));
        }
    }
    Some((p, ftys))
}

/// Truy vấn miền (M8, ADR-025 §7): khoảng của một biểu thức tại một điểm MIR, dùng cùng điểm cố định (khoảng + zone) mà M7 dùng để xoá
/// kiểm tra. Biến của `Term` là chỉ số local (`Var(l.index())`); hiệu hai biểu thức (`Sub(a, b)`) được đọc qua quan hệ zone nên `i - g`
/// có cận chính xác khi zone biết. `None` ⇒ điểm không tới được hoặc phân tích không đủ tin cậy (hết ngân sách / không qua kiểm điểm cố định)
/// — người dùng phải coi đó là "không biết" (fail-closed).
pub struct DomainQuery<'a> {
    cx: Ctx<'a>,
    states: Vec<Option<AState>>,
}

impl<'a> DomainQuery<'a> {
    #[must_use]
    pub fn new(body: &'a Body, info: &'a ProgInfo) -> Option<DomainQuery<'a>> {
        let cx = Ctx::new(body, info, true);
        let mut steps = 0u64;
        let states = fixpoint(&cx, &mut steps)?;
        let (states, _) = settle(&cx, states).ok()?;
        Some(DomainQuery { cx, states })
    }

    fn state_at(&self, loc: gt_mir::Location) -> Option<AState> {
        let bb = loc.block.index();
        let mut s = self.states.get(bb)?.clone()?;
        let b = &self.cx.body.blocks[bb];
        if loc.statement > b.statements.len() {
            return None;
        }
        // đầu vòng có biến bóng: chụp trước câu lệnh đầu (khớp `block_out`)
        if let Some(gs) = self.cx.ghosts.get(&bb)
            && !s.env.is_dead()
        {
            for (v, g) in gs {
                s.env.assign(*g, &Term::Var(*v));
            }
        }
        for (i, stmt) in b.statements.iter().take(loc.statement).enumerate() {
            self.cx.step_stmt(&mut s, stmt, loc_id(bb, i));
        }
        if s.env.is_dead() { None } else { Some(s) }
    }

    /// Điểm có tới được (theo phân tích) không.
    #[must_use]
    pub fn reachable(&self, loc: gt_mir::Location) -> bool {
        self.state_at(loc).is_some()
    }

    /// Khoảng của `t` ngay TRƯỚC câu lệnh `loc.statement` của khối `loc.block` (`== statements.len()` là trước terminator).
    #[must_use]
    pub fn interval_at(&self, loc: gt_mir::Location, t: &Term) -> Option<Interval> {
        self.state_at(loc).map(|s| s.env.eval_term_zone(t))
    }

    /// Khoảng của một local nguyên tại `loc`.
    #[must_use]
    pub fn local_interval(&self, loc: gt_mir::Location, l: gt_mir::Local) -> Option<Interval> {
        self.interval_at(loc, &Term::Var(l.0))
    }

    /// NGHIÊN CỨU R1 (docs/research/R1_CERTIFIED_INVARIANTS.md): ỨNG VIÊN bất biến ở ĐẦU khối `bb` (trước biến bóng), dạng các
    /// mệnh đề tuyến tính trên biến `Var(l)` = local `l` và `Var(LEN_BASE + r)` = độ dài lát của gốc `r`. KHÔNG phải sự thật: bộ kiểm
    /// độc lập `gt-invcheck` chỉ giữ những mệnh đề nó tự chứng minh là quy nạp (Houdini) bằng kernel. `[False]` = phân tích cho rằng
    /// khối không tới được (cũng chỉ là ứng viên). Không dùng ở đường biên dịch.
    #[must_use]
    pub fn block_candidates(&self, bb: usize) -> Vec<Prop> {
        let Some(Some(s)) = self.states.get(bb) else {
            return vec![Prop::False];
        };
        if s.env.is_dead() {
            return vec![Prop::False];
        }
        let keep = |v: VarId| v < BOOL_BASE;
        let vars: Vec<VarId> = s.env.vars().filter(|v| keep(*v)).collect();
        let mut out = Vec::new();
        for v in &vars {
            let iv = s.env.interval(*v);
            if let crate::interval::B::Fin(lo) = iv.lo {
                out.push(Prop::Le(Term::Int(lo), Term::Var(*v)));
            }
            if let crate::interval::B::Fin(hi) = iv.hi {
                out.push(Prop::Le(Term::Var(*v), Term::Int(hi)));
            }
        }
        // R9 §6b: khi siết bằng khoảng, zone chứa thêm mọi cận `x − y ≤ hi_x − lo_y`; các cận đó suy ra từ hai ứng viên khoảng ở
        // trên nên bỏ đi (không đổi điều chứng minh được từ tập ứng viên, nhưng giảm số ứng viên Houdini phải kiểm). Cờ tắt: như cũ.
        let implied = |x: VarId, y: VarId, c: i128| {
            join_iv_on()
                && matches!(
                    (s.env.interval(x).hi, s.env.interval(y).lo),
                    (B::Fin(h), B::Fin(l))
                        if h.to_i128().zip(l.to_i128()).and_then(|(h, l)| h.checked_sub(l)).is_some_and(|d| d <= c)
                )
        };
        for x in &vars {
            for y in &vars {
                if x != y
                    && let Some(c) = s.env.zone_bound(*x, *y)
                    && !implied(*x, *y, c)
                {
                    out.push(Prop::Le(
                        Term::sub(Term::Var(*x), Term::Var(*y)),
                        Term::int(c),
                    ));
                }
            }
        }
        out.extend(s.facts.iter().map(|f| Prop::clone(f)));
        out
    }

    /// Số khối của thân (để duyệt ứng viên).
    #[must_use]
    pub fn block_count(&self) -> usize {
        self.states.len()
    }
}

#[cfg(test)]
mod unrep_tests {
    use super::*;

    /// FB-C26: nguyên tử nghĩa vụ không biểu diễn được phải ĐƠN ÁNH theo (khối, hợp đồng) và không bao giờ rơi vào dải nguyên tử vị từ (`PRED_BASE…`).
    #[test]
    fn unrep_atoms_are_injective_and_below_the_predicate_range() {
        let mut seen = std::collections::BTreeSet::new();
        for bb in [
            0usize,
            1,
            2,
            1023,
            1024,
            1025,
            2047,
            2048,
            20_000,
            UNREP_MAX_BLOCKS - 1,
        ] {
            for idx in 0..UNREP_SLOTS {
                let a = unrep_atom_id(bb, idx).expect("trong miền");
                assert!((UNREP_BASE..PRED_BASE).contains(&a), "bb={bb} idx={idx}");
                assert!(seen.insert(a), "trùng nguyên tử tại bb={bb} idx={idx}");
            }
        }
        // bb = 1024 từng cho UNREP_BASE + 1024*1024 = PRED_BASE (trùng nguyên tử vị từ pi=0, local=0)
        assert_ne!(unrep_atom_id(1024, 0), Some(PRED_BASE));
        assert_eq!(unrep_atom_id(UNREP_MAX_BLOCKS, 0), None);
        assert_eq!(unrep_atom_id(0, UNREP_SLOTS), None);
    }
}
