//! gt-guard — IR Guard tối thiểu (ADR-029 §6, mã E1101). Hàm DUY NHẤT quyết định chấp nhận/từ chối IR là [`check_module`]; nó KHÔNG tin
//! `gt-codegen-llvm` (không phụ thuộc nó): chỉ đọc `Module` và đối chiếu với đầu vào độc lập (`GuardInput`).
//!
//! Luật (mọi vi phạm ⇒ một thông báo; rỗng = chấp nhận):
//! 1. LLVM verifier sạch.
//! 2. Metadata `!gt.attest` của module = attestation của lần `check` vừa rồi (MIR sau M7 + chế độ check + pass).
//! 3. Mọi thao tác nhạy cảm mang `!gt.obl` đúng lớp: atomic load/store/rmw/cmpxchg ⇒ `E0503`; `gritrt_spawn` ⇒ `E0501`;
//!    `gritrt_mutex_lock/unlock` ⇒ `E0502`; lời gọi runtime I/O qua `Cap` (`gritrt_arg_*`, `gritrt_fs_read`, `gritrt_file_*`, `gritrt_write_*`) ⇒ `E0310`
//!    (nghĩa vụ capability: nguồn gốc chỉ ở `main`, hiệu ứng `io` đã kiểm). (Mức hạt: THEO LỚP nghĩa vụ, chưa theo từng điểm — KNOWN_LIMITATIONS.)
//! 3. (b) MỌI lời gọi tới hàm `gritrt_*` phải nằm trong BẢNG [`RUNTIME`] (lớp hoặc "không cần lớp"); `gritrt_*` lạ ⇒ từ chối. Mọi lời gọi tới một hàm
//!    chỉ khai báo (không có thân) phải là intrinsic LLVM trong allowlist đóng hoặc nằm trong bảng; hàm ngoài khác ⇒ từ chối (không có FFI ngoài runtime).
//! 4. `unreachable` chỉ đúng mẫu abort: khối tên `trap.*`, lệnh ngay trước là `call @gritrt_abort` có `noreturn`.
//! 5. Không có cờ sinh poison/UB trên số học (`nsw`/`nuw`/`exact`/fast-math/`disjoint`/`nneg`/`samesign`) và không `llvm.assume`.
//!    Cờ đọc QUA API LLVM; lưới quét chữ dự phòng chỉ trên văn bản lệnh đã bỏ mọi TÊN (V3-22: `■ fast` từng bị báo giả).
//! 6. (V3-22, docs/TCB_INTRINSICS.md mục G) không `call asm`, `module asm`, biến toàn cục `llvm.*`, alias/ifunc; không thuộc tính hàm số thực
//!    không an toàn (`UNSAFE_FP_ATTRS`). Chỉ TRƯỚC tối ưu ([`check_module`]): không `inttoptr`, không thuộc tính hàm dạng chuỗi nào NGOÀI cặp `probe-stack=inline-asm` (G7).
//! 8. (V4-38e, G12) trước VÀ sau tối ưu: global không `llvm.*` có bộ khởi tạo khác 0 chỉ thuộc `str.*`/`gt.attestation` (`constant`)/`static.*` và là dữ liệu số nguyên thuần.
//! 9. (V4-14, G15) thuộc tính ĐIỂM GỌI: trước tối ưu chỉ `noreturn` ở `gritrt_abort`/`gritrt_exit` (khai báo cũng `noreturn`) và `align` {1,2,4,8,16} ở `Param(0/1)` của
//!    `llvm.memcpy/memmove.p0.p0.i64`; sau tối ưu chỉ cấm chuỗi `UNSAFE_FP_ATTRS` (xem `call_site_attr_violations`).
//! 7. (V4-38b, G10) trước VÀ sau tối ưu: mọi hàm có thân mang đúng `"probe-stack"="inline-asm"`; cấm `no-stack-arg-probe`/`stack-probe-size`.
use gt_llvm::inkwell::AtomicOrdering;
use gt_llvm::inkwell::attributes::{Attribute, AttributeLoc};
use gt_llvm::inkwell::module::Module;
use gt_llvm::inkwell::values::{
    AnyValue, AnyValueEnum, BasicMetadataValueEnum, BasicValue, BasicValueEnum, CallSiteValue,
    FastMathFlags, FunctionValue, InstructionOpcode, InstructionValue, Operand,
};

/// Đầu vào độc lập với codegen.
#[derive(Clone, Copy, Debug)]
pub struct GuardInput<'a> {
    /// attestation (M9) của lần `check` vừa rồi
    pub attestation: &'a str,
    /// Tập symbol ĐƯỢC PHÉP định nghĩa (tính độc lập với codegen từ bảng instance của M4: `gt_codegen_llvm::expected_instances`).
    pub instances: &'a [String],
}

/// Tên metadata module/lệnh — hợp đồng với codegen.
pub const ATTEST_KEY: &str = "gt.attest";
pub const OBL_KIND: &str = "gt.obl";
/// Metadata module: bảng `symbol=dạng đọc được` của mọi instance đã định nghĩa (ADR-032 phụ lục A, Q69).
pub const INSTANCES_KEY: &str = "gt.instances";
/// Hàm vào của chương trình (do codegen sinh, không thuộc bảng instance).
pub const ENTRY_FN: &str = "gt_entry";
/// Hàm `main` của C (gọi `gritrt_start(gt_entry)`).
pub const C_MAIN_FN: &str = "main";
/// Tiền tố hàm bọc `spawn` (`gt.tramp.<số>`), do codegen sinh, không thuộc bảng instance.
pub const TRAMP_PREFIX: &str = "gt.tramp.";

/// Hàm hỗ trợ do codegen sinh (không phải instance): chỉ đúng ba dạng này.
fn support_fn(name: &str) -> bool {
    name == ENTRY_FN
        || name == C_MAIN_FN
        || name
            .strip_prefix(TRAMP_PREFIX)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Tên hàm đích của lệnh `call` TRỰC TIẾP (qua API LLVM, không qua dạng chữ: tên có ký tự không ASCII như `h⊲0` được LLVM in dạng thoát
/// `\E2\8A\B2` nên so tên theo dạng chữ sẽ SAI — lỗi FB-2). Gọi gián tiếp (con trỏ hàm) hoặc không phải `call` ⇒ `None`.
fn callee_name(inst: &InstructionValue<'_>) -> Option<String> {
    if inst.get_opcode() != InstructionOpcode::Call {
        return None;
    }
    let call = CallSiteValue::try_from(*inst).ok()?;
    let f = call.get_called_fn_value()?;
    Some(f.get_name().to_string_lossy().into_owned())
}

/// Chuỗi của một toán hạng metadata; không phải chuỗi ⇒ `None` (V3-22: `into_metadata_value()` PANIC trên `!{i32 1}`).
fn md_str(x: BasicMetadataValueEnum<'_>) -> Option<String> {
    match x {
        BasicMetadataValueEnum::MetadataValue(mv) => mv
            .get_string_value()
            .map(|s| String::from_utf8_lossy(s).into_owned()),
        _ => None,
    }
}

/// Giá trị thay cho toán hạng metadata không phải chuỗi: không trùng attestation/symbol nào ⇒ luật liên quan từ chối (fail-closed).
const NOT_A_STRING: &str = "<toán hạng metadata không phải chuỗi>";

fn obl_class(m: &Module<'_>, inst: &InstructionValue<'_>) -> Option<String> {
    let kind = m.get_context().get_kind_id(OBL_KIND);
    let md = inst.get_metadata(kind)?;
    let vals = md.get_node_values()?;
    md_str(*vals.first()?)
}

fn is_atomic(inst: &InstructionValue<'_>) -> bool {
    match inst.get_opcode() {
        InstructionOpcode::AtomicRMW
        | InstructionOpcode::AtomicCmpXchg
        | InstructionOpcode::Fence => true,
        InstructionOpcode::Load | InstructionOpcode::Store => inst
            .get_atomic_ordering()
            .is_ok_and(|o| o != AtomicOrdering::NotAtomic),
        _ => false,
    }
}

/// Bảng lời gọi runtime hợp lệ: (tên, lớp nghĩa vụ phải mang; `None` = không nhạy cảm). Hợp đồng với `gt-codegen-llvm` và `runtime/gt-rt`
/// (docs/TCB_INTRINSICS.md). Thêm hàm runtime MỚI = thêm dòng ở đây (nếu quên, Guard từ chối ⇒ fail-closed).
pub const RUNTIME: [(&str, Option<&str>); 32] = [
    ("gritrt_abort", None),
    ("gritrt_exit", None),
    ("gritrt_start", None),
    ("gritrt_dev_checks", None),
    ("gritrt_report_int", None),
    ("gritrt_alloc", None),
    ("gritrt_spawn", Some("E0501")),
    ("gritrt_mutex_lock", Some("E0502")),
    ("gritrt_mutex_unlock", Some("E0502")),
    ("gritrt_arg_count", Some("E0310")),
    ("gritrt_ewrite_u64", Some("E0310")),
    ("gritrt_ewrite_str", Some("E0310")),
    ("gritrt_arg_ptr", Some("E0310")),
    ("gritrt_arg_len", Some("E0310")),
    ("gritrt_fs_read", Some("E0310")),
    ("gritrt_fs_open", Some("E0310")),
    ("gritrt_stdin_read", Some("E0310")),
    ("gritrt_fs_write", Some("E0310")),
    // Kiểm kê GĐ1 (2026-11-30, TCB A): `Cap<Env>::var`, `Cap<Clock>::now`
    ("gritrt_env_var", Some("E0310")),
    ("gritrt_clock_now", Some("E0310")),
    ("gritrt_utf8_valid", None),
    ("gritrt_bytes_eq", None),
    ("gritrt_arena_new", Some("E0405")),
    ("gritrt_arena_alloc", Some("E0405")),
    ("gritrt_arena_reset", Some("E0405")),
    ("gritrt_file_len", Some("E0310")),
    ("gritrt_file_ptr", Some("E0310")),
    ("gritrt_write_u64", Some("E0310")),
    ("gritrt_write_str", Some("E0310")),
    // ADR-C18 bước 2 (TCB B5): heap của `Owned<T>`; lớp E0401 (sở hữu: trả đúng một lần nhờ M6 + cờ drop)
    ("gritrt_heap_alloc", Some("E0401")),
    ("gritrt_heap_free", Some("E0401")),
    // ADR-P2-03: xoá Secret (D13) — ghi 0 volatile trong runtime
    ("gritrt_secret_wipe", Some("D13")),
];

/// Tên symbol hợp lệ: toàn ASCII `[A-Za-z0-9_.]` (FB-2: tên Unicode làm Guard/bộ liên kết/trình gỡ lỗi rối).
fn ascii_symbol(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
}

/// Intrinsic LLVM duy nhất mà codegen hiện được phép phát. Không dùng tiền tố `llvm.` chung:
/// một intrinsic mới có thể mang cờ tức thời tạo poison (ví dụ `llvm.abs(..., is_int_min_poison)`;
/// FB-C30). FMA và `llvm.assume` cố ý không nằm trong danh sách; các luật riêng tiếp tục báo
/// lỗi cụ thể cho chúng.
fn allowed_llvm_intrinsic(name: &str) -> bool {
    if matches!(
        name,
        "llvm.sqrt.f64"
            | "llvm.fshl.i32"
            | "llvm.fshr.i32"
            | "llvm.memcpy.p0.p0.i64"
            // V4-38c (G11, docs/TCB_INTRINSICS.md mục G): sao chép aggregate > 1 024 ô; `memmove` (cho phép chồng lấn) thay `memcpy` để không cần chứng minh rời nhau
            | "llvm.memmove.p0.p0.i64"
    ) {
        return true;
    }

    const WIDTHS: [&str; 6] = ["1", "8", "16", "32", "64", "128"];
    const INTEGER_FAMILIES: [&str; 10] = [
        "llvm.sadd.sat.i",
        "llvm.usub.sat.i",
        "llvm.uadd.sat.i",
        "llvm.ssub.sat.i",
        "llvm.sadd.with.overflow.i",
        "llvm.uadd.with.overflow.i",
        "llvm.ssub.with.overflow.i",
        "llvm.usub.with.overflow.i",
        "llvm.smul.with.overflow.i",
        "llvm.umul.with.overflow.i",
    ];
    INTEGER_FAMILIES.iter().any(|prefix| {
        name.strip_prefix(prefix)
            .is_some_and(|width| WIDTHS.contains(&width))
    })
}

/// Lệnh tạo ra một giá trị (inkwell phân loại người dùng theo KIỂU kết quả: `call` trả con trỏ ⇒ `PointerValue`, trả số ⇒ `IntValue`, `void` ⇒ `InstructionValue`).
fn inst_of<'c>(v: AnyValueEnum<'c>) -> Option<InstructionValue<'c>> {
    match v {
        AnyValueEnum::InstructionValue(i) => Some(i),
        AnyValueEnum::IntValue(x) => x.as_instruction(),
        AnyValueEnum::PointerValue(x) => x.as_instruction(),
        AnyValueEnum::FloatValue(x) => x.as_instruction(),
        AnyValueEnum::StructValue(x) => x.as_instruction(),
        AnyValueEnum::ArrayValue(x) => x.as_instruction(),
        AnyValueEnum::VectorValue(x) => x.as_instruction(),
        AnyValueEnum::PhiValue(x) => Some(x.as_instruction()),
        _ => None,
    }
}

/// FAIL_OPEN_AUDIT G1 (+ FB-C27: áp cho MỌI khai báo ngoài, không chỉ `gritrt_*`): `callee_name` chỉ nhận lời gọi TRỰC TIẾP, nên gọi `gritrt_*` qua con trỏ (hoặc `invoke`/`callbr`) tránh được luật "lớp nghĩa vụ" và luật "đích
/// mọi lời gọi". Quy tắc đóng lỗ: (a) địa chỉ của hàm `gritrt_*` chỉ được dùng làm ĐÍCH của một `call` TRỰC TIẾP (không lưu, không truyền làm đối số, không nằm trong
/// hằng/khởi tạo); (b) không có `invoke`/`callbr` (codegen không bao giờ phát; Phase 1 không có unwind).
fn runtime_address_violations(m: &Module<'_>) -> Vec<String> {
    let mut v = Vec::new();
    for f in m.get_functions() {
        let name = f.get_name().to_string_lossy().into_owned();
        // MỌI hàm chỉ khai báo, trừ intrinsic LLVM trong allowlist — không chỉ `gritrt_*`
        // (FB-C27: `declare @system` + lời gọi gián tiếp lách luật đích mọi lời gọi).
        if f.count_basic_blocks() > 0
            || (name.starts_with("llvm.") && allowed_llvm_intrinsic(&name))
        {
            continue;
        }
        let fptr = f.as_global_value().as_pointer_value();
        let mut u = fptr.get_first_use();
        while let Some(use_) = u {
            // inkwell trả lời gọi dưới dạng `CallSiteValue` hoặc `InstructionValue` tuỳ đường: chuẩn hoá về lệnh
            let user_inst = inst_of(use_.get_user());
            let direct = match user_inst {
                Some(i) if i.get_opcode() == InstructionOpcode::Call => {
                    // f là đích gọi, và KHÔNG xuất hiện làm đối số (toán hạng cuối là đích)
                    let n = i.get_num_operands();
                    callee_name(&i).as_deref() == Some(name.as_str())
                        && (0..n.saturating_sub(1)).all(|k| {
                            !matches!(
                                i.get_operand(k),
                                Some(gt_llvm::inkwell::values::Operand::Value(
                                    gt_llvm::inkwell::values::BasicValueEnum::PointerValue(p)
                                )) if p == fptr
                            )
                        })
                }
                _ => false,
            };
            if !direct {
                v.push(format!(
                    "địa chỉ hàm runtime `{name}` bị dùng ngoài vai trò đích của lời gọi trực tiếp (lưu/truyền/gọi gián tiếp bị cấm: tránh luật lớp nghĩa vụ)"
                ));
                break;
            }
            u = use_.get_next_use();
        }
    }
    v
}

/// Luật instance: (a) mọi tên hàm toàn ASCII; (b) mọi hàm ĐỊNH NGHĨA (trừ `gt_entry`) thuộc tập cho phép; (c) có ít nhất một instance;
/// (d) `!gt.instances` liệt kê ĐÚNG tập hàm đã định nghĩa (bảng ánh xạ ngược không lệch IR).
fn instance_violations(m: &Module<'_>, input: &GuardInput<'_>) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut defined: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for f in m.get_functions() {
        let name = f.get_name().to_string_lossy().into_owned();
        if !ascii_symbol(&name) {
            v.push(format!("tên hàm không phải ASCII an toàn: {name:?}"));
        }
        if f.count_basic_blocks() == 0 || support_fn(&name) {
            continue;
        }
        if !input.instances.contains(&name) {
            v.push(format!("hàm `{name}` không thuộc bảng instance của M4"));
        }
        defined.insert(name);
    }
    if defined.is_empty() {
        v.push("IR không định nghĩa instance nào".to_string());
    }
    let listed: std::collections::BTreeSet<String> = m
        .get_global_metadata(INSTANCES_KEY)
        .iter()
        .flat_map(|md| md.get_node_values().unwrap_or_default())
        .map(|x| {
            let t = md_str(x).unwrap_or_else(|| NOT_A_STRING.to_string());
            t.split('=').next().unwrap_or("").to_string()
        })
        .collect();
    if listed != defined {
        v.push(format!(
            "!gt.instances lệch IR: metadata {listed:?}, hàm đã định nghĩa {defined:?}"
        ));
    }
    v
}

/// Lớp nghĩa vụ mà thao tác này PHẢI mang (`None`: không nhạy cảm).
fn required_class(inst: &InstructionValue<'_>) -> Option<&'static str> {
    if is_atomic(inst) {
        return Some("E0503");
    }
    let name = callee_name(inst)?;
    RUNTIME
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, class)| *class)
}

const UB_FLAGS: [&str; 16] = [
    "nsw", "nuw", "exact", "nnan", "ninf", "nsz", "fast", "disjoint", "nneg", "samesign", "afn",
    "arcp", "contract", "reassoc", "nusw", "inrange",
];

/// G10 (V4-38b): khoá/giá trị thuộc tính hàm của stack probe nội tuyến, và các thuộc tính tắt/nới probe bị cấm.
pub const PROBE_STACK_KEY: &str = "probe-stack";
/// Giá trị DUY NHẤT được phép của [`PROBE_STACK_KEY`] (xem `fn_attr_violations`).
pub const PROBE_STACK_VALUE: &str = "inline-asm";
const STACK_PROBE_DISABLERS: [&str; 2] = ["no-stack-arg-probe", "stack-probe-size"];

/// Thuộc tính HÀM dạng chuỗi bật số học thực không an toàn (ADR-036 §6b; V3-22 thêm denormal/fp-contract): cấm ở mọi hồ sơ, trước VÀ sau tối ưu.
const UNSAFE_FP_ATTRS: [&str; 9] = [
    "unsafe-fp-math",
    "no-nans-fp-math",
    "no-infs-fp-math",
    "no-signed-zeros-fp-math",
    "approx-func-fp-math",
    "less-precise-fpmad",
    "denormal-fp-math",
    "denormal-fp-math-f32",
    "fp-contract",
];

/// Tên in của từng cờ fast-math (LLVM-C `LLVMFastMathFlags`).
const FMF_NAMES: [(FastMathFlags, &str); 7] = [
    (FastMathFlags::AllowReassoc, "reassoc"),
    (FastMathFlags::NoNaNs, "nnan"),
    (FastMathFlags::NoInfs, "ninf"),
    (FastMathFlags::NoSignedZeros, "nsz"),
    (FastMathFlags::AllowReciprocal, "arcp"),
    (FastMathFlags::AllowContract, "contract"),
    (FastMathFlags::ApproxFunc, "afn"),
];

/// V3-22: cờ poison/UB đọc QUA API LLVM (không qua chữ: tên symbol như `@"static.m::fast"` không phải cờ).
fn api_poison_flag(inst: &InstructionValue<'_>) -> Option<&'static str> {
    if matches!(inst.get_no_signed_wrap_flag(), Ok(true)) {
        return Some("nsw");
    }
    if matches!(inst.get_no_unsigned_wrap_flag(), Ok(true)) {
        return Some("nuw");
    }
    if matches!(inst.get_exact_flag(), Ok(true)) {
        return Some("exact");
    }
    if matches!(inst.get_non_negative_flag(), Ok(true)) {
        return Some("nneg");
    }
    if matches!(inst.get_disjoint_flag(), Ok(true)) {
        return Some("disjoint");
    }
    if let Ok(f) = inst.get_fast_math_flags() {
        if let Some((_, name)) = FMF_NAMES.iter().find(|(b, _)| f.contains(*b)) {
            return Some(name);
        }
        if f.bits() != 0 {
            return Some("fast-math");
        }
    }
    None
}

/// V3-22: văn bản IR đã BỎ mọi tên và chuỗi (`@…`, `%…`, `!…`, `#…`, `$…`, dạng thường hoặc trong ngoặc kép; chuỗi `"…"`), thay bằng khoảng
/// trắng. Phần còn lại chỉ là từ khoá/kiểu/hằng số của cú pháp lệnh, nên quét từ khoá trên nó không bị tên của chương trình đánh lừa.
/// (LLVM in mọi chuỗi/tên với `"` và ký tự điều khiển đã thoát dạng `\XX` ⇒ không có `"` trần bên trong.)
fn strip_names(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let skip_quoted = |i: &mut usize| {
        *i += 1;
        while *i < b.len() && b[*i] != '"' {
            *i += 1;
        }
        *i += 1;
    };
    while i < b.len() {
        let c = b[i];
        if c == '"' {
            skip_quoted(&mut i);
            out.push(' ');
        } else if matches!(c, '@' | '%' | '!' | '#' | '$') {
            i += 1;
            if i < b.len() && b[i] == '"' {
                skip_quoted(&mut i);
            } else {
                while i < b.len() {
                    if b[i].is_ascii_alphanumeric() || matches!(b[i], '_' | '.' | '-' | '$') {
                        i += 1;
                    } else if c == '!'
                        && b[i] == '\\'
                        && i + 2 < b.len()
                        && b[i + 1].is_ascii_hexdigit()
                        && b[i + 2].is_ascii_hexdigit()
                    {
                        // LLVM in ký tự đặc biệt trong tên metadata dưới dạng \XX.
                        i += 3;
                    } else {
                        break;
                    }
                }
            }
            out.push(' ');
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Từ khoá (theo cú pháp) của văn bản IR đã bỏ tên.
fn keywords(text: &str) -> Vec<String> {
    strip_names(text)
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Lưới dự phòng: cờ poison/UB trong văn bản lệnh ĐÃ BỎ TÊN — cho cờ LLVM-C 20 chưa có API (`icmp samesign`, `uitofp nneg`) và cờ của
/// biểu thức hằng trong toán hạng. Bỏ cụm cờ GEP của biểu thức hằng (FB-9).
fn text_poison_flag(text: &str) -> Option<String> {
    // tiền lọc rẻ (hiệu năng, KHÔNG đổi kết quả): `strip_names` chỉ thay tên/chuỗi bằng khoảng trắng nên không tạo ra chữ mới — văn bản thô không chứa
    // chuỗi con của cờ nào thì văn bản đã bỏ tên cũng không có cờ nào. Module rất lớn (hàng triệu lệnh) tốn nhiều thời gian vì cấp phát của `strip_names`.
    if !UB_FLAGS.iter().any(|f| text.contains(f)) {
        return None;
    }
    let body = strip_names(text)
        .replace("getelementptr inbounds nuw", "getelementptr")
        .replace("getelementptr nuw", "getelementptr");
    body.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
        .find(|t| UB_FLAGS.contains(t))
        .map(str::to_string)
}

/// V3-22 G1: lời gọi KHÔNG trực tiếp chỉ được có đích là kết quả lệnh, tham số của hàm chứa, hoặc hằng (danh sách cho phép loại giá trị);
/// mọi loại khác (inline asm) ⇒ từ chối.
fn indirect_callee_ok(f: FunctionValue<'_>, inst: &InstructionValue<'_>) -> bool {
    let n = inst.get_num_operands();
    let Some(Operand::Value(cv)) = n.checked_sub(1).and_then(|k| inst.get_operand(k)) else {
        return false;
    };
    cv.as_instruction_value().is_some() || f.get_param_iter().any(|p: BasicValueEnum<'_>| p == cv)
}

/// Tên của đích gọi khi nó là hằng: dữ liệu, `null`, `poison` và biểu thức hằng cũng là hằng, và chỉ hàm mới gọi được.
fn constant_callee(inst: &InstructionValue<'_>) -> Option<String> {
    let n = inst.get_num_operands();
    let Some(Operand::Value(cv)) = n.checked_sub(1).and_then(|k| inst.get_operand(k)) else {
        return None;
    };
    (cv.as_instruction_value().is_none() && cv.is_const())
        .then(|| cv.get_name().to_string_lossy().into_owned())
}

// Cả hai hồ sơ tối ưu chỉ giữ noreturn của runtime và các thuộc tính mà
// LLVM 20 tự gắn khi khai báo intrinsic. Không tin thuộc tính trên hàm có thân.
fn function_attribute_allowed(name: &str, declaration: bool, attr: Attribute) -> bool {
    if !declaration || !attr.is_enum() {
        return false;
    }
    let kind = attr.get_enum_kind_id();
    let named = |key: &str| kind == Attribute::get_named_enum_kind_id(key);
    if matches!(name, "gritrt_abort" | "gritrt_exit") {
        return named("noreturn");
    }
    if !allowed_llvm_intrinsic(name) {
        return false;
    }
    let copy = matches!(name, "llvm.memcpy.p0.p0.i64" | "llvm.memmove.p0.p0.i64");
    ["nocallback", "nofree", "nounwind", "willreturn", "memory"]
        .into_iter()
        .any(named)
        || (!copy && (named("nosync") || named("speculatable")))
}

/// V3-22 G2/G4: dạng in của module — `module asm`, alias, ifunc (inkwell không có API an toàn; LLVM in mọi tên/chuỗi đã thoát, không có
/// xuống dòng trần, nên dòng mức đỉnh không thể do tên giả mạo). Dòng `@…` mức đỉnh: từ khoá đầu tiên trong {global, constant, alias,
/// ifunc}; không nhận dạng được ⇒ từ chối (fail-closed).
fn module_text_violations(text: &str) -> Vec<String> {
    let mut v = Vec::new();
    for line in text.lines() {
        if line.starts_with('$') && line.contains(" = comdat ") {
            v.push("GUARDX4-3: nhóm comdat ở cấp module".into());
        }
        if (line.starts_with("define ") || line.starts_with("declare ") || line.starts_with('@'))
            && let Some(key) = keywords(line)
                .into_iter()
                .find(|w| matches!(w.as_str(), "comdat" | "externally_initialized"))
        {
            v.push(format!("GUARDX4-3: thuộc tính `{key}`"));
        }
        let function = line.starts_with("define ") || line.starts_with("declare ");
        if (function || line.starts_with('@'))
            && let Some(key) = keywords(line).into_iter().find(|w| {
                matches!(
                    w.as_str(),
                    "dllimport"
                        | "dllexport"
                        | "hidden"
                        | "protected"
                        | "thread_local"
                        | "addrspace"
                        | "local_unnamed_addr"
                ) || (function && w == "unnamed_addr")
            })
        {
            v.push(format!("GUARDX4-4: thuộc tính `{key}`"));
        }
        // Metadata gắn trên hàm và biến toàn cục (`!prof`, `!absolute_symbol`…): codegen không sinh, bộ tối ưu lại tin.
        if (function || line.starts_with('@'))
            && line.split('"').step_by(2).any(|part| part.contains(" !"))
        {
            v.push("GUARDX5-2: metadata gắn trên hàm hoặc biến toàn cục".into());
        }
        // Không gian địa chỉ khác 0 là truy cập qua thanh ghi phân đoạn trên x86_64.
        if line.starts_with(' ')
            && line.contains("addrspace")
            && keywords(line)
                .iter()
                .any(|w| w == "addrspace" || w == "addrspacecast")
        {
            v.push(format!(
                "GUARDX5-3: không gian địa chỉ trong thân hàm: {}",
                line.trim()
            ));
        }
        // LLVM in nút đánh số và metadata có tên ở đầu dòng.
        if let Some(rest) = line.strip_prefix('!') {
            let key = rest.split_ascii_whitespace().next().unwrap_or_default();
            if !matches!(key, ATTEST_KEY | INSTANCES_KEY) && key.parse::<u64>().is_err() {
                v.push(format!(
                    "GUARDX2-3: metadata cấp module `{key}` không được phép"
                ));
            }
        }
        // G14 (V4-12): lưới văn bản của `section` (dòng mức đỉnh; tiền lọc rẻ trước khi bỏ tên)
        if (line.starts_with("define") || line.starts_with("declare") || line.starts_with('@'))
            && line.contains("section")
            && keywords(line).iter().any(|w| w == "section")
        {
            v.push(format!(
                "G14 section: dòng mức đỉnh có từ khoá `section` (lưới văn bản): {}",
                line.trim()
            ));
        }
        if (line.starts_with("define") || line.starts_with("declare"))
            && let Some(key) = keywords(line)
                .into_iter()
                .find(|w| matches!(w.as_str(), "prefix" | "prologue"))
        {
            v.push(format!("GUARDX-2: dữ liệu `{key}` trên hàm"));
        }
        if (line.starts_with("define ") || line.starts_with("declare "))
            && let Some(key) = keywords(line)
                .into_iter()
                .find(|w| matches!(w.as_str(), "gc" | "partition" | "personality"))
        {
            v.push(format!("GUARDX2-4: hàm có `{key}`"));
        }
        if line.starts_with("module asm") {
            v.push(format!("`module asm` bị cấm: {}", line.trim()));
        } else if line.starts_with('@') {
            let words = keywords(line);
            if words.iter().any(|w| w == "partition") {
                v.push("GUARDX4-1: partition trên biến toàn cục".into());
            }
            let kind = words
                .into_iter()
                .find(|w| matches!(w.as_str(), "global" | "constant" | "alias" | "ifunc"));
            match kind.as_deref() {
                Some("global" | "constant") => {}
                Some(_) => v.push(format!("alias/ifunc bị cấm: {}", line.trim())),
                None => v.push(format!(
                    "dòng toàn cục không nhận dạng được (alias/ifunc?): {}",
                    line.trim()
                )),
            }
        }
    }
    v
}

/// Thuộc tính hàm số thực không an toàn (G6), mọi thuộc tính hàm dạng chuỗi trừ cặp stack probe (G7, chỉ trước tối ưu) và luật stack probe (G10).
///
/// G10 (V4-38b, `docs/TCB_INTRINSICS.md` mục G): TRƯỚC và SAU tối ưu, mọi hàm CÓ THÂN phải mang ĐÚNG `"probe-stack"="inline-asm"` (giá trị khác, vd tên
/// hàm probe, là lời gọi ở mức máy mà Guard không thấy ⇒ cấm); cấm `no-stack-arg-probe` và `stack-probe-size` (tắt/nới probe). Hàm chỉ khai báo
/// (runtime, intrinsic) không bị đòi: thân của chúng do rustc dựng. Cặp `probe-stack=inline-asm` là thuộc tính chuỗi DUY NHẤT G7 cho phép.
fn fn_attr_violations(m: &Module<'_>, pre: bool) -> Vec<String> {
    let mut v = Vec::new();
    for f in m.get_functions() {
        let fname = f.get_name().to_string_lossy().into_owned();
        // Cả hai đường hạ chỉ phát hàm External, kể cả sau tối ưu.
        if f.get_linkage() != gt_llvm::inkwell::module::Linkage::External {
            v.push(format!(
                "GUARDX4-2: linkage khác External trên hàm `{fname}`"
            ));
        }
        if f.get_call_conventions() != 0 {
            v.push(format!("GUARDX2-4: quy ước gọi khác C trên `{fname}`"));
        }
        if f.get_type().is_var_arg() {
            v.push(format!("GUARDX5-4: hàm nhận số đối số tuỳ ý `{fname}`"));
        }
        let mut probe_ok = false;
        // G13 (V4-38d, `docs/TCB_INTRINSICS.md` mục G): TRƯỚC tối ưu, hàm KHÔNG tên `llvm.*` (có thân hoặc chỉ khai báo) không mang thuộc tính nào ở trả về/tham số
        // (`noalias`/`sret`/`byval`/`nonnull`/`noundef`/`dereferenceable`/`align`/`range`…: lời hứa với tối ưu hoá). Khai báo `llvm.*`: LLVM tự gắn thuộc tính ⇒ loại.
        // SAU tối ưu: không kiểm (LLVM tự suy đúng từ thân hàm, như G7).
        if pre && !fname.starts_with("llvm.") {
            let mut locs = vec![(AttributeLoc::Return, "trả về".to_string())];
            for i in 0..f.count_params() {
                locs.push((AttributeLoc::Param(i), format!("tham số {i}")));
            }
            for (loc, what) in locs {
                if !f.attributes(loc).is_empty() {
                    v.push(format!(
                        "G13 thuộc tính tham số/trả về: {fname}: {what} mang thuộc tính (codegen chỉ phát `ptr` trần, KHÔNG `noalias`/`sret`/`byval`/…)"
                    ));
                }
            }
        }
        for a in f.attributes(AttributeLoc::Function) {
            if a.is_string() {
                let key = a.get_string_kind_id().to_string_lossy().into_owned();
                if UNSAFE_FP_ATTRS.contains(&key.as_str()) {
                    v.push(format!(
                        "{fname}: thuộc tính hàm số thực không an toàn `{key}`"
                    ));
                }
                if key == PROBE_STACK_KEY {
                    let val = a.get_string_value().to_string_lossy().into_owned();
                    if val == PROBE_STACK_VALUE {
                        probe_ok = true;
                    } else {
                        v.push(format!(
                            "G10 stack probe: {fname}: `{PROBE_STACK_KEY}`=`{val}` (chỉ `{PROBE_STACK_VALUE}` được phép: mọi giá trị khác là lời gọi ở mức máy)"
                        ));
                    }
                    continue;
                }
                if matches!(
                    key.as_str(),
                    "instrument-function-entry-inlined"
                        | "instrument-function-exit-inlined"
                        | "split-stack"
                ) {
                    v.push(format!(
                        "GUARDX2-5: `{key}` có thể chèn lời gọi trong backend trên `{fname}`"
                    ));
                }
                if STACK_PROBE_DISABLERS.contains(&key.as_str()) {
                    v.push(format!(
                        "G10 stack probe: {fname}: `{key}` tắt/nới stack probe bị cấm"
                    ));
                }
                if pre {
                    v.push(format!(
                        "{fname}: thuộc tính hàm dạng chuỗi `{key}` (codegen chỉ phát `{PROBE_STACK_KEY}={PROBE_STACK_VALUE}`)"
                    ));
                }
            } else if !function_attribute_allowed(&fname, f.count_basic_blocks() == 0, a) {
                v.push(format!(
                    "GUARDX-2: thuộc tính hàm ngoài danh sách cho phép trên `{fname}`"
                ));
            } else if a.get_enum_kind_id() == Attribute::get_named_enum_kind_id("memory") {
                // LLVM 20 ModRef.h: ArgMem ở hai bit thấp, ModRef = 3, None = 0.
                let expected = match fname.as_str() {
                    "llvm.memcpy.p0.p0.i64" | "llvm.memmove.p0.p0.i64" => 3,
                    _ => 0,
                };
                if a.get_enum_value() != expected {
                    v.push(format!("GUARDX2-2: memory không khớp intrinsic `{fname}`"));
                }
            }
        }
        if f.count_basic_blocks() > 0 && !probe_ok {
            v.push(format!(
                "G10 stack probe: {fname}: hàm có thân thiếu `\"{PROBE_STACK_KEY}\"=\"{PROBE_STACK_VALUE}\"` (stack clash, V4-38b)"
            ));
        }
    }
    v
}

/// L17-D3 G15 (V4-14, ADR §28.9 (a), `docs/TCB_INTRINSICS.md` mục G): thuộc tính ĐIỂM GỌI. G6/G7/G13 chỉ đọc thuộc tính của `FunctionValue`; một lời gọi mang
/// `"unsafe-fp-math"`/`noalias`/`nonnull`/`noreturn` ở ĐIỂM GỌI lọt qua. TRƯỚC tối ưu (`pre`), mọi `call`:
/// (A) `Function`: không thuộc tính chuỗi; enum: tập RỖNG, trừ đúng MỘT `noreturn` khi (i) lời gọi trực tiếp, (ii) callee đúng `gritrt_abort`/`gritrt_exit`,
/// (iii) callee là KHAI BÁO, (iv) khai báo callee mang `noreturn` ở `Function`; (B) `Return`/`Param(i)`: KHÔNG thuộc tính nào, trừ callee trực tiếp đúng tên
/// `llvm.memcpy.p0.p0.i64`/`llvm.memmove.p0.p0.i64` với `Param(0)`/`Param(1)` mỗi chỗ tối đa MỘT thuộc tính enum `align` ∈ {1,2,4,8,16}. SAU tối ưu (`!pre`) chỉ (a′):
/// thuộc tính chuỗi ở `Function` thuộc [`UNSAFE_FP_ATTRS`] (LLVM tự suy thuộc tính điểm gọi đúng, như G7/G13). Thuộc tính loại khác (chuỗi, kiểu như `byval`,
/// hằng-khoảng như `range`) ở bất kỳ vị trí không được liệt kê ⇒ vi phạm (fail-closed). Chỉ API an toàn của inkwell; không đụng toán hạng (chạy SAU G16).
fn call_site_attr_violations(m: &Module<'_>, pre: bool) -> Vec<String> {
    const TAG: &str = "G15 thuộc tính điểm gọi";
    let noreturn = Attribute::get_named_enum_kind_id("noreturn");
    let align = Attribute::get_named_enum_kind_id("align");
    let mut v = Vec::new();
    for f in m.get_functions() {
        let fname = f.get_name().to_string_lossy().into_owned();
        for bb in f.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(inst) = cur {
                cur = inst.get_next_instruction();
                if inst.get_opcode() != InstructionOpcode::Call {
                    continue;
                }
                let Ok(call) = CallSiteValue::try_from(inst) else {
                    continue;
                };
                if call.get_call_convention() != 0 {
                    v.push(format!(
                        "GUARDX2-4: điểm gọi khác quy ước C trong `{fname}`"
                    ));
                }
                let callee = call.get_called_fn_value();
                let cname = callee.map(|c| c.get_name().to_string_lossy().into_owned());
                let shown = match &cname {
                    Some(n) => n.clone(),
                    None => "<gián tiếp>".to_string(),
                };
                // vị trí: Function, Return, rồi mọi tham số (đếm theo số toán hạng - 1: toán hạng cuối là callee; số dư không gây hại)
                let nparams = inst.get_num_operands().saturating_sub(1);
                let mut locs = vec![
                    (AttributeLoc::Function, "điểm gọi".to_string()),
                    (AttributeLoc::Return, "trả về".to_string()),
                ];
                for i in 0..nparams {
                    locs.push((AttributeLoc::Param(i), format!("tham số {i}")));
                }
                for (loc, what) in locs {
                    for a in call.attributes(loc) {
                        if a.is_string() {
                            let key = a.get_string_kind_id().to_string_lossy().into_owned();
                            let unsafe_fp = loc == AttributeLoc::Function
                                && UNSAFE_FP_ATTRS.contains(&key.as_str());
                            if pre || unsafe_fp {
                                v.push(format!(
                                    "{TAG}: {fname}: lời gọi `{}` có thuộc tính chuỗi `{key}` ở {what}",
                                    shown
                                ));
                            }
                            continue;
                        }
                        if !pre {
                            continue;
                        }
                        let allowed = if a.is_enum() {
                            let kind = a.get_enum_kind_id();
                            match loc {
                                AttributeLoc::Function => {
                                    kind == noreturn
                                        && call.attributes(AttributeLoc::Function).len() == 1
                                        && matches!(
                                            cname.as_deref(),
                                            Some("gritrt_abort" | "gritrt_exit")
                                        )
                                        && match callee {
                                            Some(c) => {
                                                c.count_basic_blocks() == 0
                                                    && c.get_enum_attribute(
                                                        AttributeLoc::Function,
                                                        noreturn,
                                                    )
                                                    .is_some()
                                            }
                                            None => false,
                                        }
                                }
                                AttributeLoc::Param(0 | 1) => {
                                    kind == align
                                        && matches!(
                                            cname.as_deref(),
                                            Some(
                                                "llvm.memcpy.p0.p0.i64" | "llvm.memmove.p0.p0.i64"
                                            )
                                        )
                                        && call.attributes(loc).len() == 1
                                        && matches!(a.get_enum_value(), 1 | 2 | 4 | 8 | 16)
                                }
                                AttributeLoc::Param(_) | AttributeLoc::Return => false,
                            }
                        } else {
                            false
                        };
                        if !allowed {
                            v.push(format!(
                                "{TAG}: {fname}: lời gọi `{}` có thuộc tính ngoài danh sách cho phép ở {what}: {}",
                                shown,
                                inst.print_to_string().to_string().trim()
                            ));
                        }
                    }
                }
            }
        }
    }
    v
}

/// V4-38e G12: văn bản MỘT bộ khởi tạo hằng là DỮ LIỆU THUẦN? `i<N> <số>` hoặc `[N x i<W>] [i<W> <số>, …]` (số nguyên, `true`/`false`), hoặc chuỗi `[N x i8] c"…"`.
/// Bảng chữ-cho-phép ĐÓNG: chỉ chữ số, `-`, `,`, khoảng trắng, `[`, `]`, và các từ `x`, `true`, `false`, `i<chữ số>`; mọi ký tự/từ khác (`@`, `%`, `(`, `)`, `ptr`,
/// `undef`, `poison`, `getelementptr`, `ptrtoint`, `zeroinitializer` lẫn trong phần tử…) ⇒ không thuần.
fn pure_int_data_text(text: &str, i8_array: bool) -> bool {
    if i8_array
        && text.starts_with('[')
        && let Some(pos) = text.find("] c\"")
    {
        let head = &text[1..pos];
        let tail = &text[pos + 4..];
        let n_ok = match head.strip_suffix(" x i8") {
            Some(n) => !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()),
            None => false,
        };
        if n_ok && tail.ends_with('"') && !tail[..tail.len() - 1].contains('"') {
            return true;
        }
    }
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_alphabetic() {
            word.push(c);
            continue;
        }
        if !word.is_empty() {
            let int_ty = word == "i";
            // `i` đứng ngay trước chữ số (`i128`): từ là `i`, chữ số là phần sau — chấp nhận `i` khi liền kề chữ số
            let ok =
                matches!(word.as_str(), "x" | "true" | "false") || (int_ty && c.is_ascii_digit());
            if !ok {
                return false;
            }
            word.clear();
        }
        if !(c.is_ascii_digit() || matches!(c, '-' | ',' | ' ' | '[' | ']')) {
            return false;
        }
    }
    true
}

/// V4-38e G12 (trước VÀ sau tối ưu): mọi global KHÔNG `llvm.*` có bộ khởi tạo khác 0 chỉ được thuộc ba họ — `str.*` (`constant`), `gt.attestation` (`constant`),
/// `static.*` — và bộ khởi tạo phải là DỮ LIỆU THUẦN: `ConstantInt` hoặc mảng PHẲNG có kiểu phần tử số nguyên, không `undef`/`poison`, không con trỏ, không
/// tham chiếu hàm/global, không biểu thức hằng. Loại giá trị đọc QUA API LLVM; phần tử (không có API an toàn) kiểm bằng bảng chữ-cho-phép đóng trên văn bản.
fn global_init_violations(m: &Module<'_>) -> Vec<String> {
    let mut v = Vec::new();
    for g in m.get_globals() {
        let name = g.get_name().to_string_lossy().into_owned();
        // Chỉ hằng chuỗi str.* được phép bỏ danh tính địa chỉ.
        if g.get_unnamed_address() == gt_llvm::inkwell::values::UnnamedAddress::Global
            && !(name.starts_with("str.") && g.is_constant())
        {
            v.push(format!("GUARDX4-4: unnamed_addr trên `{name}`"));
        }
        if name.starts_with("llvm.") {
            continue; // G3
        }
        use gt_llvm::inkwell::module::Linkage;
        if !matches!(
            g.get_linkage(),
            Linkage::External | Linkage::Internal | Linkage::Private
        ) {
            v.push(format!(
                "GUARDX2-1: linkage của global `{name}` có thể thay định nghĩa"
            ));
        }
        let Some(init) = g.get_initializer() else {
            v.push(format!("GUARDX-1: global ngoài `{name}` thiếu bộ khởi tạo"));
            continue;
        };
        let zero = match init {
            BasicValueEnum::IntValue(x) => x.is_null(),
            BasicValueEnum::ArrayValue(x) => x.is_null(),
            BasicValueEnum::PointerValue(x) => x.is_null(),
            BasicValueEnum::StructValue(x) => x.is_null(),
            BasicValueEnum::FloatValue(x) => x.is_null(),
            BasicValueEnum::VectorValue(x) => x.is_null(),
            // vector co giãn: không có `is_null` an toàn ở đây ⇒ coi là KHÁC 0, rồi bị loại ở bước "dữ liệu thuần" (fail-closed)
            BasicValueEnum::ScalableVectorValue(_) => false,
        };
        if zero {
            continue;
        }
        let needs_const =
            name.starts_with("str.") || name == "gt.attestation" || name.starts_with("glir.g."); // V4-38e4: chuỗi của đường GLIR→LLVM
        if !(needs_const || name.starts_with("static.")) {
            v.push(format!(
                "G12 bộ khởi tạo global: `{name}` có bộ khởi tạo khác 0 nhưng không thuộc họ `str.*`/`gt.attestation`/`glir.g.*`/`static.*`"
            ));
            continue;
        }
        if needs_const && !g.is_constant() {
            v.push(format!(
                "G12 bộ khởi tạo global: `{name}` có bộ khởi tạo khác 0 nhưng không phải `constant`"
            ));
            continue;
        }
        let pure = match init {
            BasicValueEnum::IntValue(x) => {
                !x.is_undef() && pure_int_data_text(&init.print_to_string().to_string(), false)
            }
            BasicValueEnum::ArrayValue(x) => {
                let elem = x.get_type().get_element_type();
                let i8_array = matches!(elem, gt_llvm::inkwell::types::BasicTypeEnum::IntType(t) if t.get_bit_width() == 8);
                matches!(elem, gt_llvm::inkwell::types::BasicTypeEnum::IntType(_))
                    && !x.is_undef()
                    && pure_int_data_text(&init.print_to_string().to_string(), i8_array)
            }
            BasicValueEnum::FloatValue(_)
            | BasicValueEnum::PointerValue(_)
            | BasicValueEnum::StructValue(_)
            | BasicValueEnum::VectorValue(_)
            | BasicValueEnum::ScalableVectorValue(_) => false,
        };
        if !pure {
            v.push(format!(
                "G12 bộ khởi tạo global: `{name}` có bộ khởi tạo không phải dữ liệu số nguyên thuần (con trỏ/hàm/biểu thức hằng/undef/poison/kiểu khác)"
            ));
        }
    }
    v
}

/// L17-D3 G14 (V4-12, ADR §28.4): KHÔNG hàm (có thân hoặc chỉ khai báo) và KHÔNG global nào mang `section` — chặn mã/con trỏ chạy ngoài `gt_entry` qua
/// `.init`/`.init_array`/`.fini_array`/`.CRT$XC*` (G12 chỉ chặn bộ khởi tạo có con trỏ, không chặn hàm có `section` hay số nguyên/`zeroinitializer` đặt trong
/// các section đó). Hai lớp: (1) API an toàn của inkwell 0.10 (`GlobalValue::get_section`, `FunctionValue::get_section`; `Some("")` = không section);
/// (2) LƯỚI VĂN BẢN: dòng mức đỉnh `define`/`declare`/`@…` của dạng in module, sau [`strip_names`], có từ khoá `section` (như G2/G4; tên/chuỗi đã bị bỏ) — nằm trong [`module_text_violations`] để dùng CHUNG một lần in module (module lớn: in hai lần tốn gấp đôi).
fn section_violations(m: &Module<'_>) -> Vec<String> {
    let mut v = Vec::new();
    for g in m.get_globals() {
        if let Some(s) = g.get_section().filter(|s| !s.to_bytes().is_empty()) {
            v.push(format!(
                "G14 section: global `{}` mang section `{}` (mã/con trỏ chạy ngoài gt_entry qua .init_array/.fini_array/.CRT$XC*)",
                g.get_name().to_string_lossy(),
                s.to_string_lossy()
            ));
        }
    }
    for f in m.get_functions() {
        if let Some(s) = f.get_section().filter(|s| !s.to_bytes().is_empty()) {
            v.push(format!(
                "G14 section: hàm `{}` mang section `{}` (mã chạy ngoài gt_entry qua .init/.fini)",
                f.get_name().to_string_lossy(),
                s.to_string_lossy()
            ));
        }
    }
    v
}

/// Văn bản từng lệnh của mọi hàm CÓ THÂN, cắt từ MỘT lần in cả module. `print_to_string` trên một lệnh dựng lại bảng số ô của CẢ module
/// (LLVM `SlotTracker`), nên in từng lệnh tốn O(số lệnh × số hàm): 1 600 hàm ⇒ `build` 20 s, phần lớn là in (FB-GUARDPRINT-1).
/// Chỉ số ô metadata (`!N`) trong bản in cả module có thể khác bản in từng lệnh; không luật nào đọc con số đó. Dòng lệnh thụt hai dấu cách; dòng nối của `switch` thụt bốn hoặc là `  ]`. Tên và chuỗi đã được LLVM thoát nên không chứa xuống dòng trần.
fn module_bodies(text: &str) -> Vec<Vec<String>> {
    let mut bodies: Vec<Vec<String>> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("define ") {
            bodies.push(Vec::new());
            inside = true;
        } else if line == "}" {
            inside = false;
        } else if inside && line.starts_with("  ") {
            let Some(body) = bodies.last_mut() else {
                continue;
            };
            match body.last_mut() {
                Some(prev) if line.starts_with("    ") || line.starts_with("  ]") => {
                    prev.push('\n');
                    prev.push_str(line);
                }
                Some(_) | None => body.push(line.to_string()),
            }
        }
    }
    bodies
}

/// `(hàm, văn bản từng lệnh theo thứ tự)`. Số đoạn cắt không khớp số lệnh ⇒ in từng lệnh như trước (chậm, cùng kết quả).
fn instruction_texts<'ctx>(
    m: &Module<'ctx>,
    text: &str,
) -> Vec<(FunctionValue<'ctx>, Vec<String>)> {
    let mut bodies = module_bodies(text).into_iter();
    m.get_functions()
        .map(|f| {
            let insts: Vec<_> = f
                .get_basic_blocks()
                .into_iter()
                .flat_map(|bb| {
                    std::iter::successors(bb.get_first_instruction(), |i| i.get_next_instruction())
                })
                .collect();
            let cut = if f.count_basic_blocks() > 0 {
                bodies.next()
            } else {
                None
            };
            let texts = match cut {
                Some(cut) if cut.len() == insts.len() => cut,
                // khai báo (không lệnh), hoặc bản cắt lệch số ⇒ in từng lệnh
                Some(_) | None => insts
                    .iter()
                    .map(|i| i.print_to_string().to_string())
                    .collect(),
            };
            (f, texts)
        })
        .collect()
}

/// V3-22 G5 (chỉ trước tối ưu): `inttoptr` — lệnh, biểu thức hằng trong toán hạng, bộ khởi tạo biến toàn cục.
fn inttoptr_violations(m: &Module<'_>, module_text: &str) -> Vec<String> {
    let mut v = Vec::new();
    for g in m.get_globals() {
        let text = g.as_pointer_value().print_to_string().to_string();
        if keywords(&text).iter().any(|w| w == "inttoptr") {
            v.push(format!("`inttoptr` bị cấm trước tối ưu: {}", text.trim()));
        }
    }
    for (f, texts) in instruction_texts(m, module_text) {
        let mut texts = texts.into_iter();
        let fname = f.get_name().to_string_lossy().into_owned();
        for bb in f.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(inst) = cur {
                let text = match texts.next() {
                    Some(t) => t,
                    None => inst.print_to_string().to_string(),
                };
                if inst.get_opcode() == InstructionOpcode::IntToPtr
                    || keywords(&text).iter().any(|w| w == "inttoptr")
                {
                    v.push(format!(
                        "{fname}: `inttoptr` bị cấm trước tối ưu: {}",
                        text.trim()
                    ));
                }
                cur = inst.get_next_instruction();
            }
        }
    }
    v
}

/// Hàm intrinsic hợp nhất nhân-cộng (FMA đổi kết quả bit so với IEEE từng phép): cấm.
fn fused_intrinsic(name: &str) -> bool {
    name.starts_with("llvm.fmuladd") || name.starts_with("llvm.fma")
}

/// Số lời gọi `gritrt_abort` theo (hàm, loại abort = hằng số đối số 0; `?` nếu không phải hằng).
pub type AbortProfile = std::collections::BTreeMap<(String, String), usize>;

/// Sự kiện của IR TRƯỚC tối ưu mà Guard-post cần (ADR-036 §6a).
#[derive(Clone, Debug, Default)]
pub struct PreFacts {
    pub aborts: AbortProfile,
}

fn abort_kind_of(inst: &InstructionValue<'_>) -> String {
    inst.get_operand(0)
        .and_then(|o| match o {
            gt_llvm::inkwell::values::Operand::Value(v) => Some(v),
            gt_llvm::inkwell::values::Operand::Block(_) => None,
        })
        .and_then(|v| match v {
            gt_llvm::inkwell::values::BasicValueEnum::IntValue(i) => i.get_zero_extended_constant(),
            _ => None,
        })
        .map_or_else(|| "?".to_string(), |k| k.to_string())
}

/// Đếm lời gọi `gritrt_abort` theo (hàm, loại).
#[must_use]
pub fn abort_profile(m: &Module<'_>) -> AbortProfile {
    let mut p = AbortProfile::new();
    for f in m.get_functions() {
        let fname = f.get_name().to_string_lossy().into_owned();
        for bb in f.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(inst) = cur {
                if callee_name(&inst).as_deref() == Some("gritrt_abort") {
                    *p.entry((fname.clone(), abort_kind_of(&inst))).or_insert(0) += 1;
                }
                cur = inst.get_next_instruction();
            }
        }
    }
    p
}

/// Chụp sự kiện của IR trước tối ưu.
#[must_use]
pub fn pre_facts(m: &Module<'_>) -> PreFacts {
    Snapshot::of(m).pre_facts()
}

/// Module cùng dạng in của nó, in MỘT lần: in cả module tốn nhất trong Guard (module 50 000 dòng: khoảng 0,3 s mỗi lần). Trường riêng nên
/// văn bản luôn là của chính `m`; người dùng KHÔNG được sửa module (IR) khi còn giữ ảnh chụp — chụp lại sau mỗi lần sửa.
pub struct Snapshot<'m, 'ctx> {
    m: &'m Module<'ctx>,
    text: String,
}

impl<'m, 'ctx> Snapshot<'m, 'ctx> {
    #[must_use]
    pub fn of(m: &'m Module<'ctx>) -> Self {
        Snapshot {
            m,
            text: m.print_to_string().to_string(),
        }
    }

    /// Dạng in của module.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Như [`pre_facts`].
    #[must_use]
    pub fn pre_facts(&self) -> PreFacts {
        PreFacts {
            aborts: abort_profile(self.m),
        }
    }

    /// Như [`check_module`].
    #[must_use]
    pub fn check_module(&self, input: &GuardInput<'_>) -> Vec<String> {
        let m = self.m;
        let mut v = check_common(m, &self.text, input);
        if has_g16(&v) {
            return v;
        }
        v.extend(fn_attr_violations(m, true));
        v.extend(call_site_attr_violations(m, true)); // G15
        v.extend(inttoptr_violations(m, &self.text));
        v
    }
}

/// GUARD-POST (ADR-036 §6a): kiểm IR SAU tối ưu. Gồm các luật chung của [`check_module`] (TRỪ luật chỉ-trước-tối-ưu V3-22 G5/G7:
/// `inttoptr` và thuộc tính chuỗi vô hại do bộ tối ưu sinh) (verifier, attestation, instance, nghĩa vụ,
/// bảng runtime, `unreachable` chỉ đúng mẫu abort ⇒ không có `unreachable` MỚI, không cờ UB/fast-math/contract/reassoc, không assume) CỘNG:
/// (R1) với mỗi (hàm, loại abort) số lời gọi `gritrt_abort` KHÔNG giảm so với IR trước tối ưu — giảm = dấu hiệu bộ tối ưu đã xoá một kiểm tra;
/// (R2) không `llvm.fma`/`llvm.fmuladd`; (R3) không thuộc tính hàm `unsafe-fp-math`… (xem `UNSAFE_FP_ATTRS`).
#[must_use]
pub fn check_post(m: &Module<'_>, input: &GuardInput<'_>, pre: &PreFacts) -> Vec<String> {
    let now_text = Snapshot::of(m);
    let mut v = check_common(m, now_text.text(), input);
    if has_g16(&v) {
        return v;
    }
    v.extend(fn_attr_violations(m, false));
    v.extend(call_site_attr_violations(m, false)); // G15 (a′)
    let post = abort_profile(m);
    for ((f, k), n) in &pre.aborts {
        let now = post.get(&(f.clone(), k.clone())).copied().unwrap_or(0);
        if now < *n {
            v.push(format!(
                "{f}: số lời gọi gritrt_abort loại {k} giảm {n} → {now} sau tối ưu (bộ tối ưu đã xoá một kiểm tra)"
            ));
        }
    }
    for f in m.get_functions() {
        let fname = f.get_name().to_string_lossy().into_owned();
        for bb in f.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(inst) = cur {
                if callee_name(&inst).is_some_and(|c| fused_intrinsic(&c)) {
                    v.push(format!(
                        "{fname}: hợp nhất nhân-cộng (FMA) bị cấm: {}",
                        inst.print_to_string().to_string().trim()
                    ));
                }
                cur = inst.get_next_instruction();
            }
        }
    }
    v
}

/// Kiểm một module (IR TRƯỚC tối ưu, ngay sau codegen). Trả danh sách vi phạm (rỗng = chấp nhận). Gồm luật chung ([`check_common`]) CỘNG
/// luật chỉ-trước-tối-ưu (V3-22 G5/G7): không `inttoptr`, không thuộc tính hàm dạng chuỗi nào (codegen không phát; bộ tối ưu được phép).
#[must_use]
pub fn check_module(m: &Module<'_>, input: &GuardInput<'_>) -> Vec<String> {
    Snapshot::of(m).check_module(input)
}

/// L17-D3 G16 (V4-15, ADR §28.4): Guard KHÔNG BAO GIỜ panic trên IR LLVM 20 hợp lệ. inkwell 0.10 PANIC khi `get_operand`/`get_user` gặp toán hạng kiểu
/// `metadata` hoặc `token` (`enums.rs:276`, `enums.rs:112`; đo L17-0). Bước QUÉT ĐẦU TIÊN của [`check_common`], TRƯỚC mọi luật chạm toán hạng: (a) dòng tiêu đề
/// `define`/`declare` của mọi hàm, (b) văn bản mọi lệnh — sau [`strip_names`] (bỏ tên/chuỗi/`!…`) — có từ khoá `metadata` hoặc `token` ⇒ vi phạm. Chỉ đọc
/// qua `print_to_string` (an toàn); không gọi `get_operand`. Codegen không phát `metadata`/`token` (đo D0), nên mọi vi phạm là IR lạ ⇒ từ chối (fail-closed).
fn g16_violations(m: &Module<'_>, module_text: &str) -> Vec<String> {
    // tiền lọc rẻ (module rất lớn: `strip_names` cấp phát gấp nhiều lần văn bản): chỉ bỏ tên khi văn bản THÔ có chữ `metadata`/`token`
    let bad = |text: &str| -> Option<String> {
        if !(text.contains("metadata") || text.contains("token")) {
            return None;
        }
        keywords(text)
            .into_iter()
            .find(|w| w == "metadata" || w == "token")
    };
    let mut v = Vec::new();
    for (f, texts) in instruction_texts(m, module_text) {
        let mut texts = texts.into_iter();
        let fname = f.get_name().to_string_lossy().into_owned();
        // tiêu đề `define`/`declare` = kiểu hàm (trả về + tham số) và tên; chỉ in KIỂU hàm (rẻ), không in cả thân
        let header = f.get_type().print_to_string().to_string();
        if let Some(w) = bad(&header) {
            v.push(format!(
                "G16 toán hạng metadata/token: tiêu đề hàm `{fname}` có kiểu `{w}` (inkwell panic trên toán hạng này; Guard từ chối thay vì ICE)"
            ));
        }
        for bb in f.get_basic_blocks() {
            let mut cur = bb.get_first_instruction();
            while let Some(inst) = cur {
                let text = match texts.next() {
                    Some(t) => t,
                    None => inst.print_to_string().to_string(),
                };
                if let Some(w) = bad(&text) {
                    v.push(format!(
                        "G16 toán hạng metadata/token: {fname}: lệnh có `{w}`: {}",
                        text.trim()
                    ));
                }
                cur = inst.get_next_instruction();
            }
        }
    }
    v
}

/// Có vi phạm G16 ⇒ các luật còn lại KHÔNG được chạy (chúng gọi `get_operand`/`get_user` có thể panic).
fn has_g16(v: &[String]) -> bool {
    v.iter().any(|s| s.starts_with("G16 "))
}

/// Luật chung của Guard trước và sau tối ưu.
fn check_common(m: &Module<'_>, text: &str, input: &GuardInput<'_>) -> Vec<String> {
    let mut v: Vec<String> = g16_violations(m, text);
    if !v.is_empty() {
        return v;
    }

    // 1. verifier
    if let Err(e) = m.verify() {
        v.push(format!("LLVM verifier từ chối: {}", e.to_string()));
    }

    // 2. attestation
    let got: Vec<String> = m
        .get_global_metadata(ATTEST_KEY)
        .iter()
        .flat_map(|md| md.get_node_values().unwrap_or_default())
        .map(|x| md_str(x).unwrap_or_else(|| NOT_A_STRING.to_string()))
        .collect();
    match got.as_slice() {
        [a] if a == input.attestation => {}
        [] => v.push(
            "thiếu metadata !gt.attest (không chứng minh được IR sinh từ MIR đã duyệt)".to_string(),
        ),
        other => v.push(format!(
            "attestation lệch: IR mang {other:?}, bản ghi của check là {}",
            input.attestation
        )),
    }

    v.extend(instance_violations(m, input));
    v.extend(runtime_address_violations(m));
    v.extend(module_text_violations(text));
    // G3: biến toàn cục đặc biệt của LLVM (`llvm.global_ctors/dtors`, `llvm.used`…)
    for g in m.get_globals() {
        let name = g.get_name().to_string_lossy().into_owned();
        if name.starts_with("llvm.") {
            v.push(format!(
                "biến toàn cục đặc biệt của LLVM `{name}` bị cấm (ctor/dtor chạy mã ngoài `gt_entry`)"
            ));
        }
    }

    v.extend(global_init_violations(m));
    v.extend(section_violations(m)); // G14

    let noreturn_kind = Attribute::get_named_enum_kind_id("noreturn");
    for (f, texts) in instruction_texts(m, text) {
        let mut texts = texts.into_iter();
        for bb in f.get_basic_blocks() {
            let bname = bb.get_name().to_string_lossy().into_owned();
            let mut prev: Option<InstructionValue<'_>> = None;
            let mut cur = bb.get_first_instruction();
            while let Some(inst) = cur {
                let fname = f.get_name().to_string_lossy().into_owned();
                // 3. thao tác nhạy cảm
                if let Some(want) = required_class(&inst) {
                    match obl_class(m, &inst).as_deref() {
                        Some(c) if c == want => {}
                        Some(c) => v.push(format!(
                            "{fname}/{bname}: thao tác nhạy cảm mang lớp nghĩa vụ `{c}`, cần `{want}`"
                        )),
                        None => v.push(format!(
                            "{fname}/{bname}: thao tác nhạy cảm thiếu metadata !{OBL_KIND} (cần `{want}`)"
                        )),
                    }
                }
                // 3b. đích của mọi lời gọi: hàm có thân, intrinsic LLVM trong allowlist, hoặc bảng RUNTIME.
                if let Some(callee) = callee_name(&inst) {
                    let known = RUNTIME.iter().any(|(n, _)| *n == callee);
                    let defined = m
                        .get_function(&callee)
                        .is_some_and(|c| c.count_basic_blocks() > 0);
                    if callee.starts_with("gritrt_") {
                        if !known {
                            v.push(format!(
                                "{fname}/{bname}: lời gọi runtime `{callee}` không thuộc lớp nào (không có trong bảng RUNTIME)"
                            ));
                        }
                    } else if callee.starts_with("llvm.") && !allowed_llvm_intrinsic(&callee) {
                        v.push(format!(
                            "{fname}/{bname}: LLVM intrinsic ngoài danh sách cho phép `{callee}`"
                        ));
                    } else if !defined && !callee.starts_with("llvm.") {
                        v.push(format!(
                            "{fname}/{bname}: lời gọi hàm ngoài `{callee}` (chỉ khai báo, không phải `llvm.*` hay runtime)"
                        ));
                    }
                }
                // 3b'. (V3-22 G1) lời gọi không trực tiếp: đích phải là kết quả lệnh / tham số / hằng — không inline asm
                if inst.get_opcode() == InstructionOpcode::Call
                    && callee_name(&inst).is_none()
                    && constant_callee(&inst).is_some_and(|n| m.get_function(&n).is_none())
                {
                    v.push(format!(
                        "GUARDX5-1: {fname}/{bname}: đích gọi là hằng không phải hàm: {}",
                        inst.print_to_string().to_string().trim()
                    ));
                } else if inst.get_opcode() == InstructionOpcode::Call
                    && callee_name(&inst).is_none()
                    && constant_callee(&inst).is_none()
                    && !indirect_callee_ok(f, &inst)
                {
                    v.push(format!(
                        "{fname}/{bname}: lời gọi inline asm (hoặc đích không phải giá trị) bị cấm: {}",
                        inst.print_to_string().to_string().trim()
                    ));
                }
                if matches!(
                    inst.get_opcode(),
                    InstructionOpcode::IndirectBr | InstructionOpcode::VAArg
                ) {
                    v.push(format!(
                        "GUARDX-6: {fname}/{bname}: cấm indirectbr và va_arg"
                    ));
                }
                // 3c. không `invoke`/`callbr` (không qua được `callee_name`)
                if matches!(
                    inst.get_opcode(),
                    InstructionOpcode::Invoke | InstructionOpcode::CallBr
                ) {
                    v.push(format!(
                        "{fname}/{bname}: `invoke`/`callbr` bị cấm (không có unwind trong Phase 1; tránh luật đích lời gọi)"
                    ));
                }
                // 4. unreachable
                if inst.get_opcode() == InstructionOpcode::Unreachable {
                    let ok = bname.starts_with("trap.")
                        && prev.as_ref().is_some_and(|p| {
                            callee_name(p).as_deref() == Some("gritrt_abort")
                                && m.get_function("gritrt_abort").is_some_and(|a| {
                                    a.get_enum_attribute(AttributeLoc::Function, noreturn_kind)
                                        .is_some()
                                })
                        });
                    if !ok {
                        v.push(format!(
                            "{fname}/{bname}: `unreachable` không đúng mẫu abort (khối `trap.*`, ngay sau `call @gritrt_abort` noreturn)"
                        ));
                    }
                }
                // 5. cờ UB / assume. Cờ của LỆNH đọc qua API (V3-22). Lưới dự phòng: văn bản lệnh ĐÃ BỎ TÊN (cờ chưa có API trong LLVM-C 20:
                // `samesign`, `uitofp nneg`; cờ trong biểu thức hằng). BIỂU THỨC HẰNG `getelementptr inbounds nuw (...)` mang cờ GEP hợp lệ
                // như LỆNH GEP: FB-9. CHỈ bỏ cụm từ GEP (`text_poison_flag`); `add nuw`/`mul nsw`... vẫn bị từ chối. G8′ (V4-13a, L17-D3): lệnh GEP
                // KHÔNG còn được miễn lưới chữ — cờ của biểu thức hằng trong CHỈ SỐ GEP (API `api_poison_flag` không thấy) cũng bị bắt.
                let text = match texts.next() {
                    Some(t) => t,
                    None => inst.print_to_string().to_string(),
                };
                // LLVM verifier kiểm các tổ hợp thứ tự hợp lệ. Grit chỉ có
                // năm thứ tự từ monotonic trở lên và phạm vi hệ thống.
                if is_atomic(&inst) {
                    let words = keywords(&text);
                    let orders = words
                        .iter()
                        .filter(|w| {
                            matches!(
                                w.as_str(),
                                "monotonic" | "acquire" | "release" | "acq_rel" | "seq_cst"
                            )
                        })
                        .count();
                    let expected = if inst.get_opcode() == InstructionOpcode::AtomicCmpXchg {
                        2
                    } else {
                        1
                    };
                    if orders != expected || words.iter().any(|w| w == "syncscope") {
                        v.push(format!(
                            "GUARDX-5: {fname}/{bname}: thứ tự hoặc phạm vi atomic ngoài Grit"
                        ));
                    }
                }
                // LLVM 20 in mỗi attachment dưới dạng ", !tên !N".
                // G16 đã loại toán hạng metadata. Bỏ qua tên trích dẫn
                // (LLVM in dấu nháy bên trong thành \22) để tránh báo giả.
                if inst.has_metadata() {
                    let attachments = text
                        .split('"')
                        .step_by(2)
                        .map(|part| part.matches(", !").count())
                        .sum::<usize>();
                    let kind = m.get_context().get_kind_id(OBL_KIND);
                    if attachments != 1 || inst.get_metadata(kind).is_none() {
                        v.push(format!(
                            "GUARDX-3: {fname}/{bname}: chỉ cho phép metadata !{OBL_KIND} trên lệnh"
                        ));
                    }
                }
                if let Some(tok) = api_poison_flag(&inst) {
                    v.push(format!(
                        "{fname}/{bname}: cờ sinh poison/UB `{tok}` trong `{}`",
                        text.trim()
                    ));
                } else if let Some(tok) = text_poison_flag(&text) {
                    v.push(format!(
                        "{fname}/{bname}: cờ sinh poison/UB `{tok}` (quét chữ) trong `{}`",
                        text.trim()
                    ));
                }
                if text.contains("llvm.assume") {
                    v.push(format!(
                        "{fname}/{bname}: `llvm.assume` bị cấm: {}",
                        text.trim()
                    ));
                }
                prev = Some(inst);
                cur = inst.get_next_instruction();
            }
        }
    }
    v
}

#[cfg(test)]
mod instruction_text_tests {
    use super::*;
    use gt_llvm::inkwell::context::Context;
    use gt_llvm::inkwell::memory_buffer::MemoryBuffer;

    /// Văn bản cắt từ một lần in module phải trùng `print_to_string` của từng lệnh (trừ số ô metadata), kể cả `switch` nhiều dòng,
    /// khối có nhãn, khai báo xen giữa và metadata gắn trên lệnh. Số đoạn lệch thì hàm quay về in từng lệnh, nên ở đây đòi KHỚP số.
    #[test]
    fn instruction_texts_match_printing_each_instruction() {
        const IR: &str = r#"
declare void @g(i64)

define i64 @"a b"(i64 %x) {
entry:
  call void @g(i64 %x), !gt.obl !0
  switch i64 %x, label %d [
    i64 0, label %z
    i64 1, label %z
  ]

z:
  ret i64 0

d:
  %y = add i64 %x, 1, !gt.obl !1
  ret i64 %y
}

declare void @h()

define void @k() {
  call void @h()
  ret void
}

!0 = !{!"a"}
!1 = !{!"b"}
"#;
        let ctx = Context::create();
        let m = ctx
            .create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(
                IR.as_bytes(),
                "t",
            ))
            .expect("IR");
        let cut = module_bodies(&m.print_to_string().to_string());
        let slot_free = |s: &str| -> String { s.chars().filter(|c| !c.is_ascii_digit()).collect() };
        let mut bodies = cut.iter();
        for (f, texts) in instruction_texts(&m, &m.print_to_string().to_string()) {
            let insts: Vec<_> = f
                .get_basic_blocks()
                .into_iter()
                .flat_map(|bb| {
                    std::iter::successors(bb.get_first_instruction(), |i| i.get_next_instruction())
                })
                .collect();
            assert_eq!(texts.len(), insts.len());
            if f.count_basic_blocks() > 0 {
                assert_eq!(bodies.next().map(Vec::len), Some(insts.len()));
            }
            for (i, t) in insts.iter().zip(&texts) {
                assert_eq!(slot_free(&i.print_to_string().to_string()), slot_free(t));
            }
        }
        assert!(bodies.next().is_none());
    }
}
