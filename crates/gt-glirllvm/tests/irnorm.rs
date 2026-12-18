//! Kiểm bộ chuẩn hoá bậc 1 (`support/irnorm.rs`) — công cụ ĐO của ADR-P2-02 điều kiện (i). Hai chiều: (a) mỗi luật đồng nhất đúng cặp hình
//! dạng mà nó có lập luận; (b) chuẩn hoá KHÔNG được đồng nhất hai hàm khác ngữ nghĩa (ca âm — chuẩn hoá lỏng làm số đo "IR trùng" vô nghĩa).
//! Cộng thêm: đẳng thức của luật `ovf` kiểm VÉT CẠN trên i8.
mod support;
use support::irnorm::{RULES, normalize};

fn full(s: &str) -> String {
    normalize(s.trim(), RULES.len())
}

fn same(a: &str, b: &str) -> bool {
    full(a) == full(b)
}

#[test]
fn overflow_formulas_match_intrinsics_exhaustively_i8() {
    // Vét hết các mẫu bit ở cả hai vị trí qua chính luật ovf.
    for x in 0..=255u8 {
        let y = x.rotate_left(1);
        let ir = |op: &str| {
            format!(
                "define {{ i8, i1 }}\n%v0:\n%v1 = call {{ i8, i1 }} @llvm.{op}.with.overflow.i8(i8 {x}, i8 {y})\nret {{ i8, i1 }} %v1"
            )
        };
        let signed = full(&ir("smul"));
        let unsigned = full(&ir("umul"));
        assert!(unsigned.contains(&format!("mul i16 {x}, {y}")));
        if x == 255 {
            assert_ne!(signed, unsigned);
        }
        assert!(
            signed.contains(&format!("mul i16 {}, {}", x as i8, y as i8)),
            "{signed}"
        );
    }
    // công thức GLIR (gt-glirgen `checked`) mà luật `ovf` thay cho intrinsic, viết lại bằng số học i8/u8 bao quanh
    for a in 0..=255u8 {
        for b in 0..=255u8 {
            let r = a.wrapping_add(b);
            assert_eq!((r, r < a), a.overflowing_add(b), "uadd");
            assert_eq!((a.wrapping_sub(b), a < b), a.overflowing_sub(b), "usub");
            let (sa, sb) = (a as i8, b as i8);
            let r = sa.wrapping_add(sb);
            assert_eq!(
                (r, ((sa ^ r) & (sb ^ r)) < 0),
                sa.overflowing_add(sb),
                "sadd"
            );
            let r = sa.wrapping_sub(sb);
            assert_eq!(
                (r, ((sa ^ sb) & (sa ^ r)) < 0),
                sa.overflowing_sub(sb),
                "ssub"
            );
            let wm = u16::from(a) * u16::from(b);
            let r = wm as u8;
            assert_eq!((r, u16::from(r) != wm), a.overflowing_mul(b), "umul");
            let wm = i16::from(sa) * i16::from(sb);
            let r = wm as i8;
            assert_eq!((r, i16::from(r) != wm), sa.overflowing_mul(sb), "smul");
        }
    }
}

const PAIR_DIRECT: &str = "
define i32
%v0:
%v1 = alloca { i32, i1 }, align 4
%v2 = call { i32, i1 } @llvm.uadd.with.overflow.i32(i32 %v3, i32 1)
store { i32, i1 } %v2, ptr %v1, align 4
%v4 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 1
%v5 = load i1, ptr %v4, align 1
br i1 %v5, label %v6, label %v7
%v7:
%v8 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 0
%v9 = load i32, ptr %v8, align 4
ret i32 %v9
%v6:
call void @gritrt_abort(i32 1)
unreachable";

const PAIR_GLIR: &str = "
define i32
%v0:
%v1 = alloca { i32, i1 }, align 4
%v2 = add i32 %v3, 1
%v4 = icmp ult i32 %v2, %v3
%v5 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 0
store i32 %v2, ptr %v5, align 4
%v6 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 1
store i1 %v4, ptr %v6, align 1
%v7 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 1
%v8 = load i1, ptr %v7, align 1
br i1 %v8, label %v9, label %v10
%v10:
%v11 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 0
%v12 = load i32, ptr %v11, align 4
ret i32 %v12
%v9:
call void @gritrt_abort(i32 1)
unreachable";

#[test]
fn checked_add_intrinsic_and_glir_formula_normalize_equal() {
    assert!(
        same(PAIR_DIRECT, PAIR_GLIR),
        "{}\n----\n{}",
        full(PAIR_DIRECT),
        full(PAIR_GLIR)
    );
}

#[test]
fn checked_add_with_wrong_flag_or_escaping_pair_stays_different() {
    // cờ tràn sai chiều so sánh (ugt thay ult)
    assert!(!same(
        PAIR_DIRECT,
        &PAIR_GLIR.replace("icmp ult", "icmp ugt")
    ));
    // so sánh đảo toán hạng (a <u r) KHÔNG phải cờ tràn của uadd ⇒ phải khác
    assert!(!same(
        PAIR_DIRECT,
        &PAIR_GLIR.replace("icmp ult i32 %v2, %v3", "icmp ult i32 %v3, %v2")
    ));
    // trường 0 nhận giá trị khác
    assert!(!same(
        PAIR_DIRECT,
        &PAIR_GLIR.replace("store i32 %v2,", "store i32 %v3,")
    ));
    // ô cặp bị truyền ra ngoài ⇒ đệm có thể bị quan sát ⇒ KHÔNG tách lệnh ghi cả cặp
    let esc = PAIR_DIRECT.replace("ret i32 %v9", "call void @f(ptr %v1)\nret i32 %v9");
    let esc_g = PAIR_GLIR.replace("ret i32 %v12", "call void @f(ptr %v1)\nret i32 %v12");
    assert!(!same(&esc, &esc_g));
    // usub có công thức khác uadd
    assert!(!same(&PAIR_DIRECT.replace("uadd", "usub"), PAIR_GLIR));
}

#[test]
fn unit_switch_and_block_shape_rules_equate_and_keep_targets() {
    let d = "
define i32
%v0:
%v1 = alloca {}, align 8
%v2 = alloca i32, align 4
%v3 = load i64, ptr %v4, align 8
switch i64 %v3, label %v5 [
i64 0, label %v6
]
%v6:
br label %v7
%v7:
store i32 1, ptr %v2, align 4
br label %v8
%v5:
br label %v9
%v9:
store i32 2, ptr %v2, align 4
br label %v8
%v8:
store {} zeroinitializer, ptr %v1, align 1
%v10 = load i32, ptr %v2, align 4
ret i32 %v10";
    let g = "
define i32
%v0:
%v1 = alloca i32, align 4
%v2 = load i64, ptr %v3, align 8
%v4 = icmp eq i64 %v2, 0
br i1 %v4, label %v5, label %v6
%v6:
br label %v7
%v7:
store i32 2, ptr %v1, align 4
br label %v8
%v5:
store i32 1, ptr %v1, align 4
br label %v8
%v8:
%v9 = load i32, ptr %v1, align 4
ret i32 %v9";
    assert!(same(d, g), "{}\n----\n{}", full(d), full(g));
    // hoán đổi giá trị ghi ở hai nhánh ⇒ khác
    let g2 = g
        .replace("store i32 2,", "store i32 X,")
        .replace("store i32 1,", "store i32 2,")
        .replace("store i32 X,", "store i32 1,");
    assert!(!same(d, &g2));
    // giá trị ca khác ⇒ khác
    assert!(!same(
        d,
        &g.replace("icmp eq i64 %v2, 0", "icmp eq i64 %v2, 1")
    ));
}

#[test]
fn unit_type_erasure_and_write_only_slots() {
    let d = "
define {}
%v0:
%v1 = alloca {}, align 8
%v2 = alloca i64, align 8
store i64 %v3, ptr %v2, align 8
store {} zeroinitializer, ptr %v1, align 1
%v4 = load {}, ptr %v1, align 1
ret {} %v4";
    let g = "
define void
%v0:
ret void";
    // `{}` cỡ 0 + ô chỉ bị ghi ⇒ cùng là hàm rỗng
    assert!(same(d, g), "{}\n----\n{}", full(d), full(g));
    // kiểu khác `{}` ⇒ không đồng nhất với void
    assert!(!same(
        &d.replace("{}", "i8").replace("zeroinitializer", "0"),
        g
    ));
    // ô bị đọc lại (hoặc truyền đi) ⇒ lệnh ghi KHÔNG chết
    assert!(!same(
        &d.replace("ret {} %v4", "call void @f(ptr %v2)\nret {} %v4"),
        g
    ));
}

#[test]
fn aggregate_store_split_only_without_observable_padding() {
    let d = "
define void
%v0:
%v1 = alloca { ptr, i64 }, align 8
%v2 = insertvalue { ptr, i64 } undef, ptr %v3, 0
%v4 = insertvalue { ptr, i64 } %v2, i64 %v5, 1
store { ptr, i64 } %v4, ptr %v1, align 8
call void @f(ptr %v1)
ret void";
    let g = "
define void
%v0:
%v1 = alloca { ptr, i64 }, align 8
%v2 = getelementptr inbounds nuw { ptr, i64 }, ptr %v1, i32 0, i32 0
store ptr %v3, ptr %v2, align 8
%v4 = getelementptr inbounds nuw { ptr, i64 }, ptr %v1, i32 0, i32 1
store i64 %v5, ptr %v4, align 8
call void @f(ptr %v1)
ret void";
    // không đệm ⇒ ghi nguyên khối ≡ ghi từng trường, dù ô bị truyền đi
    assert!(same(d, g), "{}\n----\n{}", full(d), full(g));
    // có đệm ({ i32, i1 }) và ô bị truyền đi ⇒ KHÔNG đồng nhất
    let dp = d
        .replace("{ ptr, i64 }", "{ i32, i1 }")
        .replace("ptr %v3, 0", "i32 %v3, 0")
        .replace("i64 %v5, 1", "i1 %v5, 1");
    let gp = g
        .replace("{ ptr, i64 }", "{ i32, i1 }")
        .replace(
            "store ptr %v3, ptr %v2, align 8",
            "store i32 %v3, ptr %v2, align 4",
        )
        .replace(
            "store i64 %v5, ptr %v4, align 8",
            "store i1 %v5, ptr %v4, align 1",
        );
    assert!(!same(&dp, &gp));
    // thiếu một lệnh ghi trường ⇒ khác
    assert!(!same(
        d,
        &g.replace("store i64 %v5, ptr %v4, align 8\n", "")
    ));
}

#[test]
fn defensive_division_check_is_not_normalized_away() {
    // chốt chia 0 của codegen (nhánh tới abort khi số chia = 0) là KHÁC BIỆT THẬT — chuẩn hoá không được bỏ
    let d = "
define i32
%v0:
%v1 = icmp ne i32 %v2, 0
br i1 %v1, label %v3, label %v4
%v3:
%v5 = urem i32 %v6, %v2
ret i32 %v5
%v4:
call void @gritrt_abort(i32 12)
unreachable";
    let g = "
define i32
%v0:
%v1 = urem i32 %v2, %v3
ret i32 %v1";
    assert!(!same(d, g));
    // nhưng nhánh HẰNG (`br i1 true`) tới abort thì không bao giờ chạy ⇒ bỏ được
    let d2 = "
define i32
%v0:
br i1 true, label %v3, label %v4
%v3:
%v5 = udiv i32 %v6, 10
ret i32 %v5
%v4:
call void @gritrt_abort(i32 3)
unreachable";
    let g2 = "
define i32
%v0:
%v1 = udiv i32 %v2, 10
ret i32 %v1";
    assert!(same(d2, g2), "{}\n----\n{}", full(d2), full(g2));
    // chia cho số khác ⇒ khác
    assert!(!same(d2, &g2.replace(", 10", ", 9")));
}

#[test]
fn dead_division_is_not_removed() {
    // bỏ `udiv` chết có thể bỏ UB (chia 0) ⇒ không phải phép tương đương ⇒ luật `dead` không bỏ
    let a = "
define void
%v0:
%v1 = udiv i32 %v2, %v3
ret void";
    let b = "
define void
%v0:
ret void";
    assert!(!same(a, b));
    // còn `add` chết thì bỏ được
    assert!(same(&a.replace("udiv", "add"), b));
}

#[test]
fn spilled_projection_equals_extractvalue_only_without_intervening_writes() {
    let d = "
define i64
%v0:
%v1 = load { ptr, i64 }, ptr %v2, align 8
%v3 = extractvalue { ptr, i64 } %v1, 1
ret i64 %v3";
    let g = "
define i64
%v0:
%v1 = alloca { ptr, i64 }, align 8
%v2 = load { ptr, i64 }, ptr %v3, align 8
store { ptr, i64 } %v2, ptr %v1, align 8
%v4 = getelementptr inbounds nuw { ptr, i64 }, ptr %v1, i32 0, i32 1
%v5 = load i64, ptr %v4, align 8
ret i64 %v5";
    assert!(same(d, g), "{}\n----\n{}", full(d), full(g));
    // đọc trường khác ⇒ khác
    assert!(!same(
        d,
        &g.replace("i32 0, i32 1", "i32 0, i32 0")
            .replace("load i64, ptr %v4", "load ptr, ptr %v4")
            .replace("ret i64 %v5", "ret ptr %v5")
    ));
    // có lệnh ghi vào ô tạm xen giữa ⇒ không phải vòng ghi–đọc thuần ⇒ khác
    let g2 = g.replace(
        "%v5 = load i64, ptr %v4, align 8",
        "store i64 7, ptr %v4, align 8\n%v5 = load i64, ptr %v4, align 8",
    );
    assert!(!same(d, &g2));
}

/// V4-44: chuẩn hoá bậc 0 (`normalized_functions`, `rename`) bỏ cả danh sách tham số khỏi dòng `define` rồi đánh số theo THỨ TỰ XUẤT HIỆN trong thân ⇒ `sub %a, %b` và
/// `sub %b, %a` (hai hàm khác ngữ nghĩa: tham số bị đổi chỗ) cho cùng văn bản. Ca âm: hai hàm đổi thứ tự tham số PHẢI khác sau chuẩn hoá; còn đổi TÊN tham số
/// (cùng vị trí) thì PHẢI vẫn trùng.
#[test]
fn level0_normalization_distinguishes_swapped_parameters_fb_v4_44() {
    use support::normalized_functions;
    let f = |ps: &str, a: &str, b: &str| {
        format!("define i64 @f({ps}) {{\nentry:\n  %r = sub i64 {a}, {b}\n  ret i64 %r\n}}\n")
    };
    let ab = normalized_functions(&f("i64 %a, i64 %b", "%a", "%b"));
    let ba = normalized_functions(&f("i64 %a, i64 %b", "%b", "%a"));
    assert_ne!(
        ab["f"], ba["f"],
        "đổi thứ tự toán hạng theo tham số phải khác"
    );
    let pq = normalized_functions(&f("i64 %p, i64 %q", "%p", "%q"));
    assert_eq!(ab["f"], pq["f"], "đổi tên tham số (cùng vị trí) phải trùng");
    let qp = normalized_functions(&f("i64 %p, i64 %q", "%q", "%p"));
    assert_eq!(
        ba["f"], qp["f"],
        "đổi tên tham số (cùng vị trí) phải trùng (b, a)"
    );
    // tham số không dùng vẫn chiếm vị trí: `sub %b, %c` với (a, b, c) khác `sub %a, %b` với (a, b, c)
    let g = |a: &str, b: &str| {
        format!(
            "define i64 @f(i64 %a, i64 %b, i64 %c) {{\nentry:\n  %r = sub i64 {a}, {b}\n  ret i64 %r\n}}\n"
        )
    };
    assert_ne!(
        normalized_functions(&g("%a", "%b"))["f"],
        normalized_functions(&g("%b", "%c"))["f"],
        "tham số cuối/giữa dùng khác nhau phải khác"
    );
}

/// V4-44 (tên trích dẫn): tham số `%"x y"` (LLVM trích dẫn tên có khoảng trắng/ký tự lạ) cũng được đăng ký theo vị trí.
#[test]
fn level0_normalization_handles_quoted_parameter_names_fb_v4_44() {
    use support::normalized_functions;
    let f = |a: &str, b: &str| {
        format!(
            "define i64 @f(i64 %\"x y\", i64 %\"z\") {{\nentry:\n  %r = sub i64 {a}, {b}\n  ret i64 %r\n}}\n"
        )
    };
    let xz = normalized_functions(&f("%\"x y\"", "%\"z\""));
    let zx = normalized_functions(&f("%\"z\"", "%\"x y\""));
    assert_ne!(xz["f"], zx["f"], "tham số tên trích dẫn đổi chỗ phải khác");
}

// ---- V4-49 (FB-V4-49): `switch`/`constbr` phải để CFG + `phi` HỢP LỆ (verifier của LLVM), hoặc từ chối biến đổi ----

/// Phân tích + `verify()` IR chữ bằng LLVM thật; `Err` = thông báo của LLVM.
fn llvm_verify(text: &str) -> Result<(), String> {
    use gt_llvm::inkwell::{context::Context, memory_buffer::MemoryBuffer};
    let ctx = Context::create();
    let m = ctx
        .create_module_from_ir(MemoryBuffer::create_from_memory_range_copy(
            text.as_bytes(),
            "t",
        ))
        .map_err(|e| format!("không phân tích được: {e}"))?;
    m.verify().map_err(|e| e.to_string())
}

/// Đầu ra chuẩn hoá (dòng đầu `define i32 ()` chỉ giữ kiểu trả về; nhãn dạng `%vN:`) → IR LLVM đầy đủ (hàm `i32 @f()`, nhãn `vN:`, đóng `}`).
/// Ca thử không có tham số: giá trị đầu vào lấy từ hai global `@gc` (`i64`) và `@gb` (`i1`).
fn as_llvm(norm: &str) -> String {
    let body: Vec<String> = norm
        .lines()
        .skip(1)
        .map(|l| match l.strip_prefix('%') {
            Some(r) if r.ends_with(':') => r.to_string(),
            _ => l.to_string(),
        })
        .collect();
    format!("{GLOBALS}define i32 @f() {{\n{}\n}}\n", body.join("\n"))
}

const GLOBALS: &str = "@gc = global i64 0\n@gb = global i1 false\ndeclare {} @unit()\ndeclare void @escape(ptr)\ndeclare void @take({ {}, i32 })\n";

/// Mỗi mức cộng dồn của bộ chuẩn hoá phải là IR hợp lệ (đầu vào cũng phải hợp lệ — bảo chứng cho chính ca thử).
fn assert_every_level_verifies(ir: &str) {
    use support::normalized_functions;
    llvm_verify(&format!("{GLOBALS}{ir}"))
        .unwrap_or_else(|e| panic!("đầu vào của ca thử không hợp lệ: {e}\n{ir}"));
    let t0 = normalized_functions(ir)["f"].clone();
    for (k, level) in support::irnorm::normalize_all(&t0).iter().enumerate() {
        let rule = if k == 0 { "bậc 0" } else { RULES[k - 1].0 };
        if let Err(e) = llvm_verify(&as_llvm(level)) {
            panic!("sau luật `{rule}` IR hỏng: {e}\n{level}");
        }
        // luật PHẢI bắn (từ chối cũng cho IR hợp lệ nhưng không phải điều ta đo): không còn `switch` / nhánh hằng
        if rule == "switch" {
            assert!(
                !level.contains("switch "),
                "luật `switch` không bắn:\n{level}"
            );
        }
        if rule == "constbr" {
            assert!(
                !level.contains("br i1 true") && !level.contains("br i1 false"),
                "luật `constbr` không bắn:\n{level}"
            );
        }
    }
}

#[test]
fn empty_switch_keeps_a_terminator_and_the_default_target() {
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  %c = load i64, ptr @gc
  switch i64 %c, label %d [
  ]
d:
  ret i32 7
}
",
    );
}

#[test]
fn switch_expansion_rewires_phi_predecessors_for_later_cases_the_default_and_duplicate_cases() {
    // `j` nhận cạnh từ ca 1 (khối tiền nhiệm thật sau khi mở là khối `next`, không còn `entry`), từ `a`, và từ mặc định
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  %c = load i64, ptr @gc
  switch i64 %c, label %d [
    i64 0, label %a
    i64 1, label %j
  ]
a:
  br label %j
d:
  br label %j
j:
  %p = phi i32 [ 1, %entry ], [ 2, %a ], [ 3, %d ]
  ret i32 %p
}
",
    );
    // hai ca cùng đích + mặc định cùng đích: ba cạnh từ MỘT khối ⇒ ba ô `phi` (mỗi cạnh một ô)
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  %c = load i64, ptr @gc
  switch i64 %c, label %j [
    i64 0, label %j
    i64 1, label %j
  ]
j:
  %p = phi i32 [ 5, %entry ], [ 5, %entry ], [ 5, %entry ]
  ret i32 %p
}
",
    );
}

#[test]
fn constant_branch_folding_drops_the_dead_phi_entries() {
    // cạnh `b → j` biến mất cùng khối `b` (không tới được) ⇒ `phi` của `j` mất ô tương ứng
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  br i1 true, label %a, label %b
a:
  br label %j
b:
  br label %j
j:
  %p = phi i32 [ 1, %a ], [ 2, %b ]
  ret i32 %p
}
",
    );
    // hai nhánh CÙNG đích: hai cạnh thành một ⇒ `phi` mất một ô; đích còn tới được từ nơi khác nên không bị xoá
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  %c = load i1, ptr @gb
  br i1 %c, label %t, label %j
t:
  br i1 false, label %x, label %j
x:
  ret i32 0
j:
  %p = phi i32 [ 1, %entry ], [ 2, %t ]
  ret i32 %p
}
",
    );
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  br i1 true, label %j, label %j
j:
  %p = phi i32 [ 1, %entry ], [ 1, %entry ]
  ret i32 %p
}
",
    );
}

#[test]
fn switch_expansion_handles_nested_bracket_phi_values_and_targets_after_a_repeated_one() {
    // giá trị `phi` là hằng mảng (dấu `[` `]` lồng nhau trong ô `[ v, %p ]`)
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  %c = load i64, ptr @gc
  switch i64 %c, label %d [
    i64 0, label %j
  ]
d:
  br label %j
j:
  %p = phi [2 x i32] [ [i32 1, i32 2], %entry ], [ zeroinitializer, %d ]
  ret i32 0
}
",
    );
    // `j` lặp (ca 0, ca 1) rồi tới `a` và mặc định `d`: MỌI đích sau đích lặp vẫn phải được viết lại
    assert_every_level_verifies(
        "define i32 @f() {
entry:
  %c = load i64, ptr @gc
  switch i64 %c, label %d [
    i64 0, label %j
    i64 1, label %j
    i64 2, label %a
  ]
a:
  %pa = phi i32 [ 1, %entry ]
  ret i32 %pa
d:
  %pd = phi i32 [ 2, %entry ]
  ret i32 %pd
j:
  %p = phi i32 [ 3, %entry ], [ 3, %entry ]
  ret i32 %p
}
",
    );
}

/// `phi` mà bộ đọc không hiểu (cờ fast-math, nhãn không phải `%tên`, ô thừa/thiếu) ⇒ luật TỪ CHỐI biến đổi (giữ nguyên `switch`/nhánh hằng),
/// không viết lại bừa. Đầu vào là văn bản bậc 0 (không đi qua LLVM: các dạng này không phải IR hợp lệ).
#[test]
fn rules_refuse_to_rewrite_phis_they_cannot_read() {
    let bad_phis = [
        "%v7 = phi fast double [ 1.0, %v0 ]",
        "%v7 = phi i32 [ 1, v0 ]",
        "%v7 = phi i32 [ 1, %v0 x ]",
        "%v7 = phi i32 [ 1 %v0 ]",
        "%v7 = phi i32 [ 1, %v0 ] junk",
        "%v7 = phi i32 [ 1, %v0 ], junk",
        "%v7 = phi [ 1, %v0 ]",
    ];
    let k_switch = RULES.iter().position(|r| r.0 == "switch").expect("luật") + 1;
    let k_constbr = RULES.iter().position(|r| r.0 == "constbr").expect("luật") + 1;
    for bad in bad_phis {
        // hai `switch` nối tiếp: cái ĐẦU có đích mang phi lạ ⇒ giữ; cái THỨ HAI (đích phi đọc được) ⇒ vẫn được mở
        let t = format!(
            "define i32 ()
%v0:
switch i64 %v9, label %v1 [ i64 0, label %v2 ]
%v1:
switch i64 %v9, label %v3 [ i64 1, label %v3 ]
%v2:
{bad}
ret i32 0
%v3:
%v8 = phi i32 [ 1, %v1 ], [ 1, %v1 ]
ret i32 0"
        );
        let out = normalize(&t, k_switch);
        assert_eq!(out.matches("switch ").count(), 1, "{bad}:\n{out}");
        assert!(out.contains("icmp eq"), "{bad}:\n{out}");
        // chỉ MỘT đích phi lạ trong số các đích của cùng một `switch` cũng đủ để từ chối cả `switch`
        let t = format!(
            "define i32 ()
%v0:
switch i64 %v9, label %v1 [ i64 0, label %v2 ]
%v1:
%v8 = phi i32 [ 1, %v0 ]
ret i32 0
%v2:
{bad}
ret i32 0"
        );
        let out = normalize(&t, k_switch);
        assert_eq!(out.matches("switch ").count(), 1, "{bad}:\n{out}");
        // nhánh hằng: gấp xong còn phi lạ ở khối đích ⇒ KHÔNG gấp
        let t = format!(
            "define i32 ()
%v0:
br i1 true, label %v1, label %v2
%v1:
br label %v3
%v2:
br label %v3
%v3:
{bad}
ret i32 0"
        );
        let out = normalize(&t, k_constbr);
        assert!(out.contains("br i1 true"), "{bad}:\n{out}");
    }
}

#[test]
fn aggregate_alignment_v4_45() {
    let st = "define void\n%v0:\nstore { i64, i64 } zeroinitializer, ptr %v1, align 8\nret void";
    let ld = "define i64\n%v0:\n%v2 = load { i64, i32 }, ptr %v1, align 8\n%v3 = extractvalue { i64, i32 } %v2, 0\nret i64 %v3";
    for ir in [st, ld] {
        assert!(!full(ir).contains("store {") && !full(ir).contains("load {"));
        for a in [", align 1", ", align 16", ""] {
            assert!(!same(ir, &ir.replace(", align 8", a)));
        }
    }
    let weak = ld
        .replace("i64, i32", "i32, i64")
        .replace("ret i64", "ret i32")
        .replace("define i64", "define i32");
    assert!(full(&weak).contains("load {"));
}

#[test]
fn padding_alias_v4_45() {
    let base = "define void\n%v0:\n%v1 = alloca { i32, i1 }, align 4\nstore { i32, i1 } zeroinitializer, ptr %v1, align 4\n%v2 = getelementptr { i32, i1 }, ptr %v1, i32 0, i32 1\nUSE\nret void";
    let split = base.replace("store { i32, i1 } zeroinitializer, ptr %v1, align 4","store i32 0, ptr %v1, align 4\n%v4 = getelementptr inbounds nuw { i32, i1 }, ptr %v1, i32 0, i32 1\nstore i1 false, ptr %v4, align 1");
    for u in [
        "call void @f(ptr %v2)",
        "store ptr %v2, ptr %v8, align 1",
        "store i32 7, ptr %v2, align 1",
        "%v5 = load i32, ptr %v2, align 1\ncall void @h(i32 %v5)",
        "%v6 = getelementptr i8, ptr %v2, i32 1\ncall void @f(ptr %v6)",
    ] {
        let a = base.replace("USE", u);
        assert!(full(&a).contains("store {"), "{u}");
        assert!(!same(&a, &split.replace("USE", u)));
    }
    let byte = base
        .replace("{ i32, i1 }, ptr %v1, i32 0, i32 1", "i8, ptr %v1, i64 0")
        .replace("USE", "call void @f(ptr %v2)");
    assert!(full(&byte).contains("store {"));
    assert!(!full(&base.replace("USE", "store i1 true, ptr %v2, align 1")).contains("store {"));
}

#[test]
fn spill_type_v4_46() {
    for ty in ["i32", "i8"] {
        let ext = if ty == "i8" {
            "%y = zext i8 %x to i32\nret i32 %y"
        } else {
            "ret i32 %x"
        };
        assert_every_level_verifies(&format!(
            "define i32 @f() {{
entry:
%a = alloca {{ ptr, i64 }}, align 8
%s = freeze {{ ptr, i64 }} zeroinitializer
store {{ ptr, i64 }} %s, ptr %a, align 8
%g = getelementptr inbounds nuw {{ ptr, i64 }}, ptr %a, i32 0, i32 1
%x = load {ty}, ptr %g, align 8
{ext}
}}\n"
        ));
    }
}

#[test]
fn spill_slot_v4_46() {
    let ir = "define i64
%v0:
%v1 = alloca { ptr, i64 }, align 8
store { ptr, i64 } %v2, ptr %v1, align 8
%v3 = getelementptr inbounds nuw { ptr, i64 }, ptr %v1, i32 0, i32 1
%v4 = load i64, ptr %v3, align 8
ret i64 %v4";
    assert!(full(ir).contains("extractvalue"));
    for bad in [
        ir.replace("alloca { ptr, i64 }", "alloca i8"),
        ir.replace("alloca { ptr, i64 }", "alloca { ptr, i64 }, i32 0"),
        ir.replace("load i64", "load double")
            .replace("ret i64", "ret double")
            .replace("define i64", "define double"),
        ir.replace("%v1, align 8", "%v1, align 16"),
        ir.replace("%v1, align 8", "%v1"),
    ] {
        assert!(!same(ir, &bad));
        assert!(full(&bad).contains("store {"));
    }
}

#[test]
fn dead_access_v4_47() {
    let empty = "define void\n%v0:\nret void";
    for op in ["store i64 0", "%v2 = load i64"] {
        let ir = format!(
            "define void\n%v0:\n%v1 = alloca i64, align 8\n{op}, ptr %v1, align 8\nret void"
        );
        assert!(same(empty, &ir));
        for bad in [
            ir.replace("alloca i64", "alloca i8")
                .replace("i8, align 8", "i8, align 1"),
            ir.replace("alloca i64", "alloca i8"),
            ir.replace("i64, align 8", "i64, align 1"),
            ir.replace("alloca i64", "alloca i64, i32 0"),
            ir.replace("%v1, align 8", "%v1"),
        ] {
            assert!(!same(empty, &bad), "{bad}");
        }
    }
}

#[test]
fn dead_gep_v4_47() {
    let empty = "define void\n%v0:\nret void";
    let ir = "define void
%v0:
%v1 = alloca [2 x i64], align 8
%v2 = getelementptr inbounds i8, ptr %v1, i64 8
%v3 = load i64, ptr %v2, align 8
ret void";
    for idx in [
        "inbounds i8, ptr %v1, i64 999999999",
        "i8, ptr %v1, i64 999999999",
        "i8, ptr %v1, i64 8",
        "inbounds i8, ptr %v1, i64 4",
        "inbounds i8, ptr %v1, i64 %v9",
        "inbounds i64, ptr %v1, i64 2305843009213693952",
        "inbounds i8, ptr %v1, i64 -8",
        "inbounds [2 x i64], ptr %v1, i64 0, i64 2",
    ] {
        assert!(
            !same(empty, &ir.replace("inbounds i8, ptr %v1, i64 8", idx)),
            "{idx}"
        );
    }
    for idx in [
        "inbounds i8, ptr %v1, i64 8",
        "inbounds [2 x i64], ptr %v1, i64 0, i64 1",
        "inbounds { i8, i64 }, ptr %v1, i64 0, i32 1",
        "inbounds i8, ptr %v1, i64 4\n%v4 = getelementptr inbounds i8, ptr %v2, i64 4",
    ] {
        let good = ir.replace("inbounds i8, ptr %v1, i64 8", idx);
        let good = if idx.contains("%v4") {
            good.replace("load i64, ptr %v2", "load i64, ptr %v4")
        } else {
            good
        };
        assert!(same(empty, &good), "{idx}");
    }
}

#[test]
fn sinkgep_phi_v4_48() {
    let ir = "define i32 @f() {
entry:
  br label %loop
loop:
  %p = phi ptr [ @gc, %entry ], [ %next, %loop ]
  %n = phi i32 [ 0, %entry ], [ %inc, %loop ]
  %next = getelementptr i8, ptr %p, i64 1
  %inc = add i32 %n, 1
  %done = icmp eq i32 %inc, 2
  br i1 %done, label %end, label %loop
end:
  %x = load i8, ptr %p, align 1
  %y = zext i8 %x to i32
  ret i32 %y
}
";
    let norm = |x: &str| support::normalized_functions(x)["f"].clone();
    assert!(!same(&norm(ir), &norm(&ir.replace("i64 1", "i64 2"))));
    assert_every_level_verifies(ir);
    let both = ir.replace("  %done", "  store i8 3, ptr %next, align 1\n  %done");
    assert_every_level_verifies(&both);
    let out = full(&norm(&both));
    assert!(out.find("add i32").unwrap() < out.find("getelementptr").unwrap());
}

#[test]
fn padding_field_escape_v4_45() {
    let ir = "define void\n%v0:\n%v1 = alloca { i8, ptr }, align 8\nstore { i8, ptr } zeroinitializer, ptr %v1, align 8\n%v2 = getelementptr { i8, ptr }, ptr %v1, i32 0, i32 1\nstore ptr null, ptr %v2, align 8\nret void";
    assert!(!full(ir).contains("store {"));
    for bad in [
        ir.replace("store ptr null", "store ptr %v2"),
        ir.replace("getelementptr { i8", "getelementptr { i32"),
        ir.replace("%v1, align 8", "%v1, align 1"),
    ] {
        assert!(full(&bad).contains("store {"), "{bad}");
    }
}

#[test]
fn dead_unproven_v4_47() {
    let empty = "define void\n%v0:\nret void";
    for load in [
        "load\ti64,ptr\t%v1,align\t8",
        "load float, ptr %v1, align 4",
        "load i64,ptr %v1, align 8",
    ] {
        assert!(
            !same(
                empty,
                &format!("define void\n%v0:\n%v1 = alloca i8, align 1\n%v2 = {load}\nret void")
            ),
            "{load}"
        );
    }
    let mut chain = "define void\n%v0:\n%v1 = alloca i8, align 1".to_string();
    for i in 1..=65 {
        chain.push_str(&format!(
            "\n%v{} = getelementptr inbounds i8, ptr %v{i}, i64 0",
            i + 1
        ));
        let ir = format!("{chain}\n%x = load i8, ptr %v{}, align 1\nret void", i + 1);
        assert_eq!(same(empty, &ir), i <= 64);
    }
    // Biên số học của oracle, không cấp bộ nhớ thật.
    let probe = |size: u64, idx: u64| {
        format!(
            "define void\n%v0:\n%v1 = alloca [{size} x i8], align 1\n%v2 = getelementptr inbounds i8, ptr %v1, i64 {idx}\n%v3 = load [0 x i8], ptr %v2, align 1\nret void"
        )
    };
    let max = i64::MAX as u64;
    assert!(same(empty, &probe(8, 8)));
    assert!(same(empty, &probe(max + 1, max)));
    let over = probe(max + 1, max)
        .replace(
            "%v3 = load",
            "%v4 = getelementptr inbounds i8, ptr %v2, i64 1\n%v3 = load",
        )
        .replace("ptr %v2, align", "ptr %v4, align");
    assert!(!same(empty, &over));
}

#[test]
fn nested_indices_v4_50() {
    let ir = "define i32 @f() {
entry:
 %v1 = load i32, ptr @gc
 %a = insertvalue { { i32, i32 }, i32 } undef, i32 7, 1
 %v2 = insertvalue { { i32, i32 }, i32 } %a, i32 %v1, 0, 1
 %v3 = extractvalue { { i32, i32 }, i32 } %v2, 1
 ret i32 %v3
}";
    let nested = ir.replace("%v2, 1", "%v2, 0, 1");
    assert!(!same(
        &support::normalized_functions(ir)["f"],
        &support::normalized_functions(&nested)["f"]
    ));
    assert_every_level_verifies(&nested);
    assert_every_level_verifies(ir);
    let flat = ir.replace("%v1, 0, 1", "%v1, 1");
    assert!(!full(&support::normalized_functions(&flat)["f"]).contains("extractvalue"));
}

#[test]
fn live_zst_v4_50() {
    let ir = "define i32 @f() {
entry:
 %x = alloca {}, align 8
 call void @escape(ptr %x)
 %a = call {} @unit()
 %s = insertvalue { {}, i32 } undef, {} %a, 0
 call void @take({ {}, i32 } %s)
 ret i32 0
}";
    let norm = |s| full(&support::normalized_functions(s)["f"]);
    assert_ne!(norm(ir), norm(&ir.replace("ptr %x", "ptr null")));
    assert_every_level_verifies(ir);
    for use_site in [
        "%b = icmp eq ptr %v1, null\nret i1 %b",
        "%b = ptrtoint ptr %v1 to i64\nret i64 %b",
        "store ptr %v1, ptr @gc, align 8\nret void",
        "br label %v2\n%v2:\n%b = phi ptr [ %v1, %v0 ]\nret ptr %b",
    ] {
        let ty = use_site
            .split("ret ")
            .last()
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        assert!(
            full(&format!(
                "define {ty}\n%v0:\n%v1 = alloca {{}}, align 8\n{use_site}"
            ))
            .contains("alloca")
        );
    }
    let chain = "define void\n%v0:\n%v1 = alloca {}, align 8\n%v2 = load {}, ptr %v1, align 1\n";
    assert!(full(&format!("{chain}call void @use({{}} %v2)\nret void")).contains("alloca"));
    assert!(!full(&format!("{chain}ret void")).contains("alloca"));
}

#[test]
fn leaf_overflow_v4_51() {
    for ty in [
        "[9223372036854775808 x i16]",
        "[18446744073709551615 x i8], i8",
        "[18446744073709551615 x i8], i64",
    ] {
        let ir = format!(
            "define void\n%v0:\nstore {{ {ty} }} zeroinitializer, ptr %v1, align 8\nret void"
        );
        assert_ne!(full(&ir), full(&ir.replace("%v1", "@gc")));
        assert!(full(&ir).contains("store {"));
    }
}

#[test]
fn dynamic_alloca_v4_51() {
    let ir = "define i32 @f() {
entry:
 %n = load i64, ptr @gc
 %p = alloca i8, i64 %n, align 1
 %q = alloca i32, align 4
 call void @escape(ptr %p)
 call void @escape(ptr %q)
 ret i32 0
}";
    let norm = |s: &str| full(&support::normalized_functions(s)["f"]);
    assert_ne!(norm(ir), norm(&ir.replace("ret i32 0", "ret i32 1")));
    assert_every_level_verifies(ir);
    let out = norm(ir);
    assert!(out.find("alloca i32").unwrap() < out.find("load i64").unwrap());
}

#[test]
fn erased_zst_uses_v4_50() {
    // Đo ngay sau zst vì dead_slot và dead cũng có thể xoá các ô này.
    let level = RULES.iter().position(|r| r.0 == "zst").unwrap() + 1;
    let ir = "define {}\n%v0:\n%v1 = alloca {}, align 8\n%v2 = load {}, ptr %v1, align 1\n%v3 = call {} @unit()\nstore {} %v3, ptr %v1, align 1\nret {} %v2";
    assert_eq!(
        normalize(ir, level),
        normalize("define void\n%v0:\ncall void @unit()\nret void", level)
    );
}

#[test]
fn independent_chains_v4_50() {
    // Mẫu không nhận diện được không cản gấp chuỗi độc lập phía sau.
    for prefix in [
        "%v2 = insertvalue { ptr, i32 } { ptr blockaddress(@other, %target), i32 2 }, i32 %v1, 1",
        "%v2 = extractvalue { { i32 } } undef, 0, 0",
        // Phòng thủ khi đầu vào văn bản bị cắt mất chỉ số.
        "%v2 = insertvalue { i32 } undef, i32 %v1",
    ] {
        let ir = format!(
            "define i32\n%v0:\n%v1 = load i32, ptr @gc\n{prefix}\n%v3 = insertvalue {{ i32 }} undef, i32 %v1, 0\n%v4 = extractvalue {{ i32 }} %v3, 0\nret i32 %v4"
        );
        assert!(full(&ir).contains("ret i32 %v1"));
    }
}
