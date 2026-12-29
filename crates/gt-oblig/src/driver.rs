//! Điều phối mức chương trình (ADR-025 §5, §8): chạy phân tích từng thân, áp chính sách một nghĩa vụ, dựng MIR đã tối ưu
//! (xoá `Assert` đã chứng minh), phát chẩn đoán, và báo cáo "số check còn lại" dạng JSON.
//!
//! Chính sách (D24/D25): `Discharged` → xoá `Assert`; `DefinitelyFalse` → ĐỎ E060x; `Lowered` → giữ `Assert` + GHI CHÚ N06xx;
//! `Rejected` (không kiểm được lúc chạy mà chưa giải) → ĐỎ E0902.
use crate::analysis::{
    BodyReport, ContractProp, Insert, ProgInfo, Status, analyze_body, extract_contract_fields,
};
use crate::ir::{ObKind, Prover, esc};
use gt_ast::NodeId;
use gt_diag::{Code, Diagnostic, Diagnostics, Report};
use gt_mir::{
    AssertKind, BasicBlock, BlockData, Body, BodyKind, BorrowKind, Callee, Const, Local, LocalDecl,
    LocalKind, MirOutput, Operand, Place, Rvalue, Statement, StatementKind, Terminator,
    TerminatorKind,
};
use gt_span::Span;
use gt_types::TypesOutput;
use std::collections::{BTreeMap, BTreeSet};

const LIMIT: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub obligations: usize,
    pub discharged: usize,
    pub lowered: usize,
    pub definitely_false: usize,
    pub rejected: usize,
    /// số `Assert` trong MIR của M5 / sau M7
    pub asserts_before: usize,
    pub asserts_after: usize,
    pub literal_errors: usize,
    /// số E1001 (`⚠` thiếu bằng chứng, con trỏ thô ngoài `⚠`)
    pub unsafe_errors: usize,
}

/// Chế độ xử lý check (ADR-028 §2): `All` GIỮ mọi check (không xoá check nào, kể cả đã chứng minh; chèn cả kiểm hợp đồng đã chứng minh mà
/// kiểm được lúc chạy) — MẶC ĐỊNH của `gritc` cho tới khi điều kiện đột biến "xoá thêm check" giải quyết; `Proven` xoá check đã chứng minh.
/// Nghĩa vụ không chứng minh được và không kiểm được lúc chạy vẫn ĐỎ ở MỌI chế độ (D25).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checks {
    All,
    Proven,
    /// NGHIÊN CỨU R1 (mặc định TẮT; `gritc --checks=cross`): như `Proven` nhưng một `Assert` chỉ bị xoá khi M7 xoá VÀ bộ kiểm độc lập (`Confirm`) xác nhận
    /// đúng khối đó. Không có `Confirm`, hay bộ kiểm không xác nhận ⇒ GIỮ `Assert` (fail-closed).
    CrossChecked,
}

/// Bộ xác nhận chéo (R1): nhận thân, thông tin chương trình và tập khối M7 muốn xoá; trả tập con khối ĐƯỢC xác nhận. Nằm NGOÀI TCB (kernel là TCB duy nhất);
/// kết quả luôn bị giao với tập M7 xoá nên không thể xoá thêm khối nào M7 giữ.
pub type Confirm<'a> = &'a (dyn Fn(&Body, &ProgInfo, &BTreeSet<u32>) -> BTreeSet<u32> + 'a);

#[derive(Debug)]
pub struct OblOutput {
    /// E060x, E0901/E0902, N06xx/N09xx, E9901
    pub report: Report,
    /// thân đã xoá `Assert` chứng minh được (cùng thứ tự `MirOutput.bodies`)
    pub bodies: Vec<Body>,
    pub per_body: Vec<BodyReport>,
    pub stats: Stats,
    /// thông tin toàn chương trình đã dùng (M8 dùng lại, khỏi dựng lần hai); `None` khi không phân tích
    pub info: Option<ProgInfo>,
}

#[must_use]
pub fn count_asserts(b: &Body) -> usize {
    b.blocks
        .iter()
        .filter(|bb| {
            matches!(
                bb.terminator.as_ref().map(|t| &t.kind),
                Some(TerminatorKind::Assert { .. })
            )
        })
        .count()
}

fn mk(t: &TypesOutput, code: &str, node: gt_ast::NodeId, span: Span, msg: String) -> Diagnostic {
    // mã được liệt kê cố định ở đây; `Code::parse` chỉ thất bại với chuỗi sai định dạng
    let c = Code::parse(code).unwrap_or_else(|_| Code::parse("E9901").expect("E9901 hợp lệ"));
    Diagnostic::new(c, &t.file_name(node), span, msg)
}

fn definite_code(k: &ObKind) -> &'static str {
    match k {
        ObKind::Overflow | ObKind::NegMin | ObKind::DivOverflow | ObKind::LiteralRange => "E0601",
        ObKind::DivZero | ObKind::RemZero => "E0602",
        ObKind::Index | ObKind::SliceRange => "E0603",
        ObKind::CastLossy => "E0604",
        ObKind::Variant => "E0702",
        ObKind::LoopBound => "E0701",
        _ => "E0901",
    }
}

fn cast_note(b: &Body, block: u32) -> Option<String> {
    let term = b.blocks.get(block as usize)?.terminator.as_ref()?;
    let TerminatorKind::Assert {
        kind:
            AssertKind::CastLossy {
                value: Operand::Const(Const::Int { bits, ty }),
                to: gt_types::Ty::Int(to),
            },
        ..
    } = &term.kind
    else {
        return None;
    };
    let shift = 128 - ty.bits();
    let signed = ((*bits << shift) as i128) >> shift;
    let detail = if ty.signed() && signed < to.min_val() {
        format!("{signed} nhỏ hơn giới hạn dưới {}", to.min_val())
    } else if (!ty.signed() || signed >= 0) && *bits > to.max_val() {
        format!("{bits} vượt giới hạn {}", to.max_val())
    } else {
        return None;
    };
    Some(format!(
        "{detail} của `{}`. Chọn giá trị vừa kiểu hoặc dùng kiểu rộng hơn.",
        to.name()
    ))
}

fn definite_msg(k: &ObKind) -> &'static str {
    match k {
        ObKind::Overflow => "phép toán tràn kiểu trên mọi đường tới được điểm này",
        ObKind::NegMin => "phép đảo dấu luôn gặp giá trị nhỏ nhất của kiểu có dấu",
        ObKind::DivOverflow => "phép chia/% luôn gặp `MIN / -1`",
        ObKind::DivZero => "chia cho 0 trên mọi đường tới được điểm này",
        ObKind::RemZero => "phần dư khi chia cho 0 trên mọi đường tới được điểm này",
        ObKind::Index => "chỉ số luôn ngoài biên",
        ObKind::SliceRange => "khoảng cắt lát luôn ngoài biên",
        ObKind::CastLossy => "phép ép kiểu luôn làm mất thông tin",
        ObKind::LiteralRange => "literal ngoài phạm vi kiểu",
        ObKind::Pre => "tiền điều kiện luôn sai tại điểm gọi",
        ObKind::Post => "hậu điều kiện luôn sai",
        ObKind::Invariant => "bất biến vòng lặp luôn sai khi tới đầu vòng",
        ObKind::Fuel => "nhiên liệu luôn cạn khi thoát vòng",
        ObKind::Variant => "biến thể `↓` luôn không giảm",
        ObKind::LoopBound => "biến thể tự suy luôn không giảm",
    }
}

fn note_msg(code: &str) -> &'static str {
    match code {
        "N0601" => "không chứng minh được không tràn: giữ kiểm tra lúc chạy",
        "N0602" => "không chứng minh được chỉ số/khoảng trong biên: giữ kiểm tra lúc chạy",
        "N0603" => {
            "không chứng minh được mẫu số khác 0 (và không `MIN / -1`): giữ kiểm tra lúc chạy"
        }
        "N0604" => "không chứng minh được phép ép kiểu không mất thông tin: giữ kiểm tra lúc chạy",
        "N0901" => "không chứng minh được tiền điều kiện: kiểm tra lúc chạy tại điểm gọi",
        "N0902" => "không chứng minh được hậu điều kiện: kiểm tra lúc chạy ở mọi điểm thoát",
        "N0903" => "lượng từ có biên được kiểm lúc chạy bằng vòng lặp",
        "N0904" => "không chứng minh được bất biến vòng lặp: kiểm tra lúc chạy ở đầu mỗi vòng",
        "N0905" => {
            "không chứng minh được nhiên liệu còn sau vòng lặp: kiểm tra lúc chạy (abort `fuel_exhausted` nếu cạn)"
        }
        _ => "kiểm tra giữ lại lúc chạy",
    }
}

/// Phân tích mọi thân. `m` không được có lỗi ĐỎ; nếu có thì trả về rỗng (fail-closed).
pub fn analyze_program(
    t: &TypesOutput,
    m: &MirOutput,
    prover: &mut (dyn Prover + Send),
) -> OblOutput {
    analyze_program_with(t, m, prover, Checks::Proven)
}

/// Như `analyze_program` nhưng chọn chế độ check (`Checks::All` giữ mọi check).
#[must_use]
pub fn analyze_program_with(
    t: &TypesOutput,
    m: &MirOutput,
    prover: &mut (dyn Prover + Send),
    mode: Checks,
) -> OblOutput {
    analyze_program_cross(t, m, prover, mode, None)
}

/// Tạo một bộ chứng minh mới cho mỗi luồng.
pub type ProverFactory = dyn Fn() -> Box<dyn Prover + Send> + Sync;

/// Dưới số thân này thì phân tích tuần tự (tạo luồng không đáng).
const PARALLEL_MIN_BODIES: usize = 64;
/// Ngưỡng cho một TẦNG tóm tắt: mỗi việc ở đây là trọn một lượt điểm cố định, nên vài thân đã bù được công mở luồng.
const PARALLEL_MIN_LEVEL: usize = 8;

/// Như `analyze_program_with`, thêm bộ xác nhận chéo cho `Checks::CrossChecked` (bị bỏ qua ở chế độ khác).
#[must_use]
pub fn analyze_program_cross(
    t: &TypesOutput,
    m: &MirOutput,
    prover: &mut (dyn Prover + Send),
    mode: Checks,
    confirm: Option<Confirm<'_>>,
) -> OblOutput {
    analyze_program_parallel(t, m, prover, mode, confirm, None)
}

/// Như `analyze_program_cross`; có `provers` và chương trình đủ lớn thì phân tích các thân trên nhiều luồng. Phần gom chẩn đoán và sửa MIR
/// vẫn tuần tự theo thứ tự thân, nên kết quả giống hệt.
#[must_use]
pub fn analyze_program_parallel(
    t: &TypesOutput,
    m: &MirOutput,
    prover: &mut (dyn Prover + Send),
    mode: Checks,
    confirm: Option<Confirm<'_>>,
    provers: Option<&ProverFactory>,
) -> OblOutput {
    let mut bag = Diagnostics::new(LIMIT);
    let mut stats = Stats::default();
    if m.report.has_errors() {
        return OblOutput {
            report: bag.finish(),
            bodies: Vec::new(),
            per_body: Vec::new(),
            stats,
            info: None,
        };
    }
    // E1001: `⚠` thiếu bằng chứng và con trỏ thô ngoài `⚠` (D21, Q13) — độc lập với phân tích số
    for d in crate::unsafe_check::check_unsafe(t, m) {
        stats.unsafe_errors += 1;
        bag.push(d);
    }
    let impure = impure_fns(t, m, &mut bag, &mut stats);
    let info = prog_info(t, m, &impure);
    // FB-C6: hàm có `⊳` dùng làm GIÁ TRỊ ⇒ lời gọi qua giá trị không có điểm gọi để chứng minh/kiểm `⊳` (intrinsic: UB native) ⇒ từ chối
    for (f, src) in escaped_sites(m) {
        if info.pre.contains_key(&f) {
            let name = m
                .keys
                .get(&f)
                .map_or_else(|| "?".to_string(), |k| k.clone());
            stats.rejected += 1;
            bag.push(mk(
                t,
                "E0901",
                src.node,
                src.span,
                format!("hàm `{name}` có tiền điều kiện `⊳` nhưng được dùng làm giá trị: lời gọi qua giá trị không có điểm gọi để chứng minh hay kiểm `⊳`; gọi trực tiếp, hoặc bọc trong một hàm không có `⊳` tự kiểm điều kiện"),
            ));
        }
    }
    // FB-C25: lời gọi qua tham số kiểu (`Callee::TraitMethod`) không có điểm gọi cụ thể ⇒ `⊳` của thành viên trait (hay của BẤT KỲ impl nào của nó) không
    // được chứng minh/kiểm ⇒ từ chối (fail-closed; cách né: gọi trên kiểu cụ thể, hoặc để thân tự kiểm điều kiện)
    for b in &m.bodies {
        for bb in &b.blocks {
            let Some(term) = &bb.terminator else { continue };
            let TerminatorKind::Call {
                callee:
                    Callee::TraitMethod {
                        trait_def, member, ..
                    },
                ..
            } = &term.kind
            else {
                continue;
            };
            let Some(sig) =
                t.db.traits
                    .get(trait_def)
                    .and_then(|tr| tr.members.get(*member))
            else {
                stats.rejected += 1;
                bag.push(mk(
                    t,
                    "E9901",
                    term.source.node,
                    term.source.span,
                    "không tìm thấy chữ ký thành viên trait khi kiểm hợp đồng".into(),
                ));
                continue;
            };
            let in_impls = t.db.impls.iter().any(|i| {
                i.trait_ref.as_ref().map(|r| r.trait_def) == Some(*trait_def)
                    && i.members
                        .iter()
                        .any(|mm| mm.name == sig.name && info.pre.contains_key(&mm.node))
            });
            if sig.has_contracts || info.pre.contains_key(&sig.node) || in_impls {
                stats.rejected += 1;
                bag.push(mk(
                    t,
                    "E0901",
                    term.source.node,
                    term.source.span,
                    format!("`{}` có tiền điều kiện `⊳` (ở trait hoặc ở một impl) nhưng được gọi qua tham số kiểu: không có điểm gọi cụ thể để chứng minh hay kiểm `⊳`; gọi trên kiểu cụ thể, hoặc để thân tự kiểm điều kiện", sig.name),
                ));
            }
        }
    }
    let mut bodies = Vec::with_capacity(m.bodies.len());
    let mut per_body = Vec::with_capacity(m.bodies.len());
    let mut parallel = provers
        .filter(|_| m.bodies.len() >= PARALLEL_MIN_BODIES && gt_stack::parallel_allowed())
        .map(|make| {
            gt_stack::map_parallel(m.bodies.len(), make, |i, prover| {
                // như `run_with_big_stack` từng thân: panic của một thân thành E9901 của riêng thân đó
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    analyze_body(&m.bodies[i], &info, &mut **prover)
                }))
                .ok()
            })
            .into_iter()
        });
    // thân `⊲` theo khoá của hàm: dựng một lần, chỉ khi có hậu điều kiện bị từ chối (FB-E0902POST-1)
    let posts_of = std::cell::OnceCell::new();
    for b in &m.bodies {
        let rep = match &mut parallel {
            Some(done) => done.next().flatten(),
            None => gt_stack::run_with_big_stack(|| analyze_body(b, &info, &mut *prover)).ok(),
        };
        let mut rep = match rep {
            Some(r) => r,
            None => {
                bag.push(mk(
                    t,
                    "E9901",
                    b.node,
                    b.span,
                    format!("lỗi nội bộ: phân tích `{}` bị ngắt", b.key),
                ));
                bodies.push(b.clone());
                per_body.push(BodyReport {
                    key: b.key.clone(),
                    ice: Some("ngắt".into()),
                    ..BodyReport::default()
                });
                continue;
            }
        };
        stats.asserts_before += count_asserts(b);
        // literal ngoài phạm vi kiểu: KHÔNG phụ thuộc đường tới
        for bl in &b.bad_literals {
            stats.literal_errors += 1;
            let sign = if bl.negative { "-" } else { "" };
            bag.push(mk(
                t,
                "E0601",
                bl.node,
                bl.span,
                format!(
                    "literal `{sign}{}` ngoài phạm vi của `{}`",
                    bl.magnitude,
                    bl.ty.name()
                ),
            ));
        }
        for u in &b.uncheckable {
            stats.rejected += 1;
            let mut d = mk(
                t,
                "E0902",
                u.node,
                u.span,
                format!(
                    "nghĩa vụ không kiểm được lúc chạy mà chưa chứng minh được: {}",
                    u.why
                ),
            );
            if let Some(n) = &u.domain_name {
                d.notes.push(format!("Viết trực tiếp khoảng `a..b` với hai biên nguyên trong lượng từ thay cho `{n}`."));
            }
            bag.push(d);
        }
        if let Some(e) = &rep.ice {
            bag.push(mk(
                t,
                "E9901",
                b.node,
                b.span,
                format!("lỗi nội bộ trong `{}`: {e}", b.key),
            ));
        }
        if !rep.zone_dropped.is_empty() {
            bag.push(mk(
                t,
                "N0605",
                b.node,
                b.span,
                format!(
                    "quá {} biến cho miền quan hệ trong `{}`: bỏ theo dõi quan hệ của {}",
                    crate::analysis::ZONE_MAX_VARS,
                    b.key,
                    rep.zone_dropped.join(", ")
                ),
            ));
        }
        if rep.budget_exhausted {
            bag.push(mk(
                t,
                "N0605",
                b.node,
                b.span,
                format!(
                    "hết ngân sách bước phân tích `{}`: bỏ mọi quan hệ, chỉ còn khoảng",
                    b.key
                ),
            ));
        }
        let mut ob = b.clone();
        for j in &rep.judged {
            stats.obligations += 1;
            let span = Span::new(j.ob.span.0, j.ob.span.1.max(j.ob.span.0));
            match &j.status {
                Status::Discharged { .. } => stats.discharged += 1,
                Status::DefinitelyFalse => {
                    stats.definitely_false += 1;
                    let k = &j.ob.kind;
                    let mut d = mk(
                        t,
                        definite_code(k),
                        j.node,
                        span,
                        definite_msg(k).to_string(),
                    );
                    if matches!(k, ObKind::CastLossy)
                        && let Some(note) = cast_note(b, j.ob.block)
                    {
                        d.notes.push(note);
                    }
                    bag.push(d);
                }
                Status::Lowered { note } => {
                    stats.lowered += 1;
                    bag.push(mk(t, note, j.node, span, note_msg(note).to_string()));
                }
                Status::Rejected { why } => {
                    stats.rejected += 1;
                    let mut d = mk(
                        t,
                        "E0902",
                        j.node,
                        span,
                        format!("nghĩa vụ không kiểm được lúc chạy mà chưa chứng minh được: {why}"),
                    );
                    // FB-E0902POST-1: nghĩa vụ hậu điều kiện nằm ở điểm trả về, người đọc cần thấy nó đến từ `⊲` nào
                    if j.ob.kind == ObKind::Post {
                        // gắn nhãn MỌI `⊲` của hàm: nghĩa vụ bị từ chối không giữ lại nó thuộc mệnh đề nào
                        let by_owner = posts_of.get_or_init(|| {
                            let mut map: BTreeMap<&str, Vec<&Body>> = BTreeMap::new();
                            for c in m.bodies.iter().filter(|c| c.kind == BodyKind::Post) {
                                if let Some((owner, _)) = c.key.split_once('⊲') {
                                    map.entry(owner).or_default().push(c);
                                }
                            }
                            map
                        });
                        let posts = by_owner.get(b.key.as_str()).map_or(&[][..], Vec::as_slice);
                        if !posts.is_empty() {
                            d.notes.push("đây là một điểm trả về của hàm có hậu điều kiện `⊲`: hậu điều kiện phải đúng ở mọi điểm trả về".to_string());
                        }
                        for c in posts {
                            // `c.span` phủ cả hàm: lấy hợp các vị trí của câu trong thân hợp đồng, đó là biểu thức sau `⊲`
                            let sp = c
                                .blocks
                                .iter()
                                .flat_map(|bb| &bb.statements)
                                .map(|s| s.source.span)
                                .filter(|s| *s != c.span && s.start < s.end)
                                .reduce(|a, b| Span::new(a.start.min(b.start), a.end.max(b.end)));
                            if let Some(sp) = sp {
                                let file = d.file.clone();
                                d = d.with_label(&file, sp, "hậu điều kiện ở đây");
                            }
                        }
                    }
                    bag.push(d);
                }
            }
        }
        // chèn kiểm hợp đồng lúc chạy (`⊳` trước lời gọi, `⊲` trước `Return`)
        let mut tails: BTreeMap<u32, usize> = BTreeMap::new();
        for j in &rep.judged {
            if let Some(ins) = &j.insert {
                apply_insert(t, &mut ob, ins, &mut tails);
            }
        }
        if mode == Checks::CrossChecked {
            // R1: chỉ xoá khối M7 xoá VÀ bộ xác nhận đồng ý; không có bộ xác nhận ⇒ không xoá gì
            let ok = confirm.map_or_else(BTreeSet::new, |f| f(b, &info, &rep.discharged_blocks));
            rep.discharged_blocks.retain(|x| ok.contains(x));
        }
        if mode == Checks::All {
            // giữ mọi check: chèn thêm kiểm hợp đồng đã chứng minh mà kiểm được lúc chạy, KHÔNG xoá `Assert` nào
            for j in &rep.judged {
                if let Some(ins) = &j.proven_insert {
                    apply_insert(t, &mut ob, ins, &mut tails);
                }
            }
        } else {
            for blk in &rep.discharged_blocks {
                if let Some(term) = ob.blocks[*blk as usize].terminator.as_mut()
                    && let TerminatorKind::Assert { target, .. } = &term.kind
                {
                    term.kind = TerminatorKind::Goto(*target);
                }
            }
        }
        if let Err(errs) = gt_mir::validate::validate(&ob, &t.db) {
            bag.push(mk(
                t,
                "E9901",
                b.node,
                b.span,
                format!(
                    "lỗi nội bộ: MIR sau M7 của `{}` không hợp lệ: {}",
                    b.key,
                    errs.join("; ")
                ),
            ));
        }
        stats.asserts_after += count_asserts(&ob);
        bodies.push(ob);
        per_body.push(rep);
    }
    OblOutput {
        report: bag.finish(),
        bodies,
        per_body,
        stats,
        info: Some(info),
    }
}

/// Báo cáo "số check còn lại" (ADR-025 §8, Phase 2 đọc được): JSON tất định, có version.
#[must_use]
pub fn remaining_checks_json(out: &OblOutput) -> String {
    let st = &out.stats;
    let mut s = format!(
        "{{\"schema\":{},\"totals\":{{\"obligations\":{},\"discharged\":{},\"remaining_runtime_checks\":{},\"rejected\":{},\"definitely_false\":{},\"literal_errors\":{},\"asserts_before\":{},\"asserts_after\":{}}},\"bodies\":[",
        crate::ir::SCHEMA_VERSION,
        st.obligations,
        st.discharged,
        st.lowered,
        st.rejected,
        st.definitely_false,
        st.literal_errors,
        st.asserts_before,
        st.asserts_after
    );
    let mut first = true;
    for r in &out.per_body {
        // thân hợp đồng của prelude không có nghĩa vụ nào: không đưa vào báo cáo
        if r.key.starts_with("$prelude") && r.judged.is_empty() {
            continue;
        }
        if !first {
            s.push(',');
        }
        first = false;
        s.push_str(&format!("{{\"key\":{},\"obligations\":[", esc(&r.key)));
        let mut f2 = true;
        for j in &r.judged {
            if !f2 {
                s.push(',');
            }
            f2 = false;
            let (status, extra) = match &j.status {
                Status::Discharged { prover, cert } => (
                    "discharged",
                    format!(",\"prover\":{},\"cert\":{}", esc(prover), esc(cert)),
                ),
                Status::DefinitelyFalse => ("definitely_false", String::new()),
                Status::Lowered { note } => ("runtime_check", format!(",\"note\":{}", esc(note))),
                Status::Rejected { why } => ("rejected", format!(",\"why\":{}", esc(why))),
            };
            s.push_str(&format!(
                "{{\"status\":{}{},\"ob\":{}}}",
                esc(status),
                extra,
                j.ob.to_json()
            ));
        }
        s.push_str("]}");
    }
    s.push_str("]}");
    s
}

// ====================================================================== thông tin hợp đồng toàn chương trình

/// Mọi chỗ một hàm được dùng làm GIÁ TRỊ (`Const::FnItem` ở vị trí KHÔNG phải callee trực tiếp): (hàm, nơi dùng).
fn escaped_sites(m: &MirOutput) -> Vec<(gt_ast::NodeId, gt_mir::SourceInfo)> {
    let mut out = Vec::new();
    for b in &m.bodies {
        for bb in &b.blocks {
            for st in &bb.statements {
                let mut visit = |o: &Operand| {
                    if let Operand::Const(Const::FnItem { node, .. }) = o {
                        out.push((*node, st.source));
                    }
                };
                if let StatementKind::Assign(_, rv) = &st.kind {
                    match rv {
                        Rvalue::Use(o)
                        | Rvalue::Repeat(o, _)
                        | Rvalue::Cast(o, _)
                        | Rvalue::CastFits(o, _)
                        | Rvalue::UnaryOp(_, o) => visit(o),
                        Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                            visit(a);
                            visit(c);
                        }
                        Rvalue::Aggregate(_, v) => v.iter().for_each(&mut visit),
                        // liệt kê TƯỜNG MINH: thêm biến thể `Rvalue` có toán hạng mới mà quên ở đây sẽ là lỗi biên dịch (không im lặng bỏ sót hàm thoát qua `FnItem`)
                        Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
                    }
                }
            }
            if let Some(t) = &bb.terminator {
                let mut visit = |o: &Operand| {
                    if let Operand::Const(Const::FnItem { node, .. }) = o {
                        out.push((*node, t.source));
                    }
                };
                match &t.kind {
                    TerminatorKind::Call { callee, args, .. } => {
                        args.iter().for_each(&mut visit);
                        if let Callee::Value(o) = callee {
                            visit(o);
                        }
                    }
                    TerminatorKind::SwitchInt { discr, .. } => visit(discr),
                    TerminatorKind::Assert { cond, .. } => visit(cond),
                    TerminatorKind::Goto(_)
                    | TerminatorKind::Return
                    | TerminatorKind::Unreachable
                    | TerminatorKind::Drop { .. } => {}
                }
            }
        }
    }
    out
}

fn escaped_fns(m: &MirOutput) -> BTreeSet<gt_ast::NodeId> {
    escaped_sites(m).into_iter().map(|(n, _)| n).collect()
}

#[derive(Default)]
struct Calls {
    edges: BTreeSet<NodeId>,
    has_drop: bool,
    reads_static: bool,
    indirect: bool,
    writer: Option<String>,
}

/// Lời gọi và cách chạm trạng thái của một dãy khối MIR; dùng chung cho tính ổn định của vị từ (FB-C39) và tính thuần D25.
/// FB-G2-02 (Gemini R2): thân `□` cũng CHẠY mã mỗi lần đọc ⇒ đọc `□` là cạnh gọi tới thân của nó.
fn calls<'a>(
    t: &TypesOutput,
    b: &Body,
    blocks: impl Iterator<Item = (&'a BlockData, usize)>,
    hot: &BTreeSet<NodeId>,
    const_nodes: &BTreeSet<NodeId>,
) -> Calls {
    let mut writer = None;
    let mut direct = false;
    let mut callees: BTreeSet<gt_ast::NodeId> = BTreeSet::new();
    let mut const_reads: Vec<gt_ast::NodeId> = Vec::new();
    let mut visit = |o: &Operand| {
        if let Operand::Const(Const::Item { node, .. }) = o {
            if hot.contains(node) {
                direct = true;
            }
            if const_nodes.contains(node) {
                const_reads.push(*node);
            }
        }
    };
    let mut calls_value = false;
    let mut has_drop = false;
    for (bb, start) in blocks {
        for st in &bb.statements[start..] {
            if let StatementKind::Assign(_, rv) = &st.kind {
                match rv {
                    Rvalue::Use(o)
                    | Rvalue::Repeat(o, _)
                    | Rvalue::Cast(o, _)
                    | Rvalue::CastFits(o, _)
                    | Rvalue::UnaryOp(_, o) => visit(o),
                    Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                        visit(a);
                        visit(c);
                    }
                    Rvalue::Aggregate(_, v) => v.iter().for_each(&mut visit),
                    Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => {}
                }
            }
        }
        if let Some(tm) = &bb.terminator {
            match &tm.kind {
                TerminatorKind::Call { callee, args, .. } => {
                    args.iter().for_each(&mut visit);
                    match callee {
                        Callee::Fn { node, .. } => {
                            callees.insert(*node);
                        }
                        Callee::TraitMethod {
                            trait_def, member, ..
                        } => {
                            let name =
                                t.db.traits
                                    .get(trait_def)
                                    .and_then(|td| td.members.get(*member))
                                    .map(|mm| mm.name.clone());
                            if let Some(name) = &name {
                                callees.extend(t.db.trait_method_nodes(*trait_def, Some(name)));
                            }
                        }
                        Callee::Value(o) => {
                            calls_value = true;
                            if !matches!(gt_mir::types::operand_ty(b,o),Some(gt_types::Ty::Fn(ps,_,_)) if !ps.iter().any(|p| t.db.may_have_interior_mut(p,&[])))
                            {
                                writer = Some("lời gọi qua giá trị hàm".to_owned());
                            }
                        }
                    }
                }
                TerminatorKind::SwitchInt { discr, .. } => visit(discr),
                TerminatorKind::Assert { cond, .. } => visit(cond),
                TerminatorKind::Drop { place, .. } => {
                    has_drop = true;
                    if !t.db.user_drops.is_empty() {
                        let mut targets = Vec::new();
                        match gt_mir::types::place_ty(b, place)
                            .filter(|ty| !ty.has_param() && !ty.has_infer())
                            .and_then(|ty| t.db.drop_glue(&ty).ok())
                        {
                            Some(g) => g.calls(&mut targets),
                            None => targets.extend(t.db.user_drops.values().copied()),
                        }
                        callees.extend(targets);
                    }
                }
                TerminatorKind::Goto(_) | TerminatorKind::Return | TerminatorKind::Unreachable => {}
            }
        }
    }

    callees.extend(const_reads);

    Calls {
        has_drop,
        edges: callees,
        reads_static: direct,
        indirect: calls_value,
        writer,
    }
}

/// FB-PURX-2: hợp đồng gán, mượn `&!` hoặc (chỉ `⋈`) di chuyển một biến KHÔNG khai trong chính nó (`⊳ ⊲`: tham số và `result`; `⋈`: biến của hàm).
/// Bộ chứng minh đọc `v` trong hợp đồng là giá trị lúc vào, nên gán lại `v` còn làm nơi gọi tin điều sai.
fn outside_write<'a>(
    b: &Body,
    blocks: impl Iterator<Item = (&'a BlockData, usize)> + Clone,
) -> Option<String> {
    let mut own = BTreeSet::new();
    for (bb, start) in blocks.clone() {
        for st in &bb.statements[start..] {
            if let StatementKind::StorageLive(l) = st.kind {
                own.insert(l);
            }
        }
    }
    let contract = matches!(b.kind, BodyKind::Pre | BodyKind::Post);
    let name = |p: &Place| {
        let i = p.local.index();
        let outside = match b.locals[i].kind {
            LocalKind::Arg(_) => true,
            LocalKind::Return => !contract,
            LocalKind::User { .. } | LocalKind::Temp => !contract && !own.contains(&p.local),
        };
        outside.then(|| match &b.locals[i].kind {
            LocalKind::Arg(Some(n)) | LocalKind::User { name: n, .. } => n.clone(),
            _ => "biến ngoài hợp đồng".to_owned(),
        })
    };
    // `⊳ ⊲` di chuyển tham số thì không gọi được lúc chạy (đã E0902 khi chưa chứng minh); `⋈` thì chạy ngay trong hàm
    let moved = |o: &Operand| match o {
        Operand::Move(p) if !contract => name(p),
        _ => None,
    };
    for (bb, start) in blocks {
        for st in &bb.statements[start..] {
            let StatementKind::Assign(dest, rv) = &st.kind else {
                continue;
            };
            let read = match rv {
                Rvalue::Ref(_, BorrowKind::Unique, p) => name(p),
                Rvalue::Use(o)
                | Rvalue::Repeat(o, _)
                | Rvalue::Cast(o, _)
                | Rvalue::CastFits(o, _)
                | Rvalue::UnaryOp(_, o) => moved(o),
                Rvalue::BinaryOp(_, x, y) | Rvalue::CheckedBinaryOp(_, x, y) => {
                    moved(x).or_else(|| moved(y))
                }
                Rvalue::Aggregate(_, v) => v.iter().find_map(moved),
                Rvalue::Ref(..) | Rvalue::Len(_) | Rvalue::Discriminant(_) => None,
            };
            if let Some(n) = name(dest).or(read) {
                return Some(n);
            }
        }
        if let Some(TerminatorKind::Call { args, dest, .. }) =
            bb.terminator.as_ref().map(|t| &t.kind)
            && let Some(n) = name(dest).or_else(|| args.iter().find_map(moved))
        {
            return Some(n);
        }
    }
    None
}

// M5 hạ ⋈ ngay trong CFG. Biến tạm bool riêng sống từ StorageLive
// trước biểu thức đến Assert(Invariant), kể cả khi có nhánh ngắn mạch.
fn invariant_ranges(b: &Body) -> BTreeMap<usize, usize> {
    let mut starts = BTreeMap::new();
    let mut pending = Vec::new();
    let mut pred = vec![Vec::new(); b.blocks.len()];
    for (i, bb) in b.blocks.iter().enumerate() {
        if let Some(tm) = &bb.terminator {
            for next in tm.kind.successors() {
                pred[next.index()].push(i);
            }
            if let TerminatorKind::Assert {
                kind: AssertKind::Invariant,
                cond: Operand::Copy(p),
                ..
            } = &tm.kind
            {
                pending.push((i, p.local));
            }
        }
    }
    let mut seen = BTreeSet::new();
    while let Some((i, temp)) = pending.pop() {
        if !seen.insert((i, temp)) {
            continue;
        }
        let live = b.blocks[i]
            .statements
            .iter()
            .position(|st| matches!(st.kind,StatementKind::StorageLive(l) if l==temp));
        // kể cả StorageLive của biến tạm: nó thuộc về bất biến
        let start = live.unwrap_or(0);
        starts
            .entry(i)
            .and_modify(|v: &mut usize| *v = (*v).min(start))
            .or_insert(start);
        if live.is_none() {
            pending.extend(pred[i].iter().map(|&j| (j, temp)));
        }
    }
    starts
}

fn intrinsic_writer(t: &TypesOutput, node: NodeId) -> Option<String> {
    use gt_types::{Lang, Ty};
    let sig = t.db.sig_by_node(node)?;
    let receiver =
        t.db.impls
            .iter()
            .find(|i| i.members.iter().any(|m| m.node == node))
            .filter(|_| {
                matches!(
                    sig.self_kind,
                    Some(gt_ast::SelfKind::Ref | gt_ast::SelfKind::RefMut)
                )
            })
            .map(|i| &i.self_ty);
    let lang = match receiver {
        Some(Ty::Adt(d, _)) => t.db.adts.get(d).and_then(|a| a.lang),
        _ => None,
    };
    // Danh sách đóng theo cả kiểu nhận và tên, không tin phương thức trùng tên.
    if matches!(
        (lang, sig.name.as_str()),
        (Some(Lang::Atomic), "load")
            | (Some(Lang::Cell | Lang::Owned), "get")
            | (Some(Lang::Option), "is_some")
            | (Some(Lang::Vec), "len" | "as_slice")
    ) || matches!(receiver,Some(Ty::Slice(_)) if sig.name=="len")
    {
        return None;
    }
    (receiver
        .into_iter()
        .chain(sig.params.iter().filter(|p| matches!(p, Ty::Ref(..))))
        .any(|p| t.db.may_have_interior_mut(p, &[])))
    .then(|| sig.name.clone())
}

fn propagate(graph: &BTreeMap<NodeId, Calls>, mut marked: BTreeSet<NodeId>) -> BTreeSet<NodeId> {
    loop {
        let before = marked.len();
        for (n, c) in graph {
            if !c.edges.is_disjoint(&marked) {
                marked.insert(*n);
            }
        }
        if before == marked.len() {
            return marked;
        }
    }
}

/// FB-C39 (Gemini G-02): trả về hàm KHÔNG được làm nguyên tử vị từ (`pure_preds`), vì `⊢ f(x) == f(x)` chỉ đúng cho hàm thuần: đọc hoặc ghi
/// `■` có mutability bên trong, gọi qua giá trị hàm, có `Drop`, hoặc gọi (kể cả qua trait) hàm như vậy.
/// D25 (FB-PURX-1): báo E0902 cho hợp đồng có thể GHI trạng thái; luật này hẹp hơn, chỉ đọc thì được.
fn impure_fns(
    t: &TypesOutput,
    m: &MirOutput,
    bag: &mut Diagnostics,
    stats: &mut Stats,
) -> BTreeSet<NodeId> {
    let hot = m
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Static && t.db.may_have_interior_mut(&b.locals[0].ty, &[]))
        .map(|b| b.node)
        .collect();
    let constants = m
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Const)
        .map(|b| b.node)
        .collect();
    let mut graph = BTreeMap::new();
    let mut contracts = Vec::new();
    for b in &m.bodies {
        let whole = b.blocks.iter().map(|bb| (bb, 0));
        let mut c = calls(t, b, whole.clone(), &hot, &constants);
        if matches!(b.kind, BodyKind::Pre | BodyKind::Post) {
            c.writer = outside_write(b, whole).or(c.writer);
            contracts.push((b, c));
            continue;
        }
        if !b.loops.is_empty() {
            let ranges = invariant_ranges(b);
            if !ranges.is_empty() {
                let part = ranges.iter().map(|(&i, &start)| (&b.blocks[i], start));
                let mut c = calls(t, b, part.clone(), &hot, &constants);
                c.writer = outside_write(b, part).or(c.writer);
                contracts.push((b, c));
            }
        }
        graph.insert(b.node, c);
    }
    // FB-C39: đọc ■ cũng làm vị từ mất ổn định, dù D25 cho phép đọc.
    let impure = propagate(
        &graph,
        graph
            .iter()
            .filter(|(_, c)| c.reads_static || c.indirect || c.has_drop)
            .map(|(&n, _)| n)
            .collect(),
    );
    if contracts.is_empty() {
        return impure;
    }
    let escaped = escaped_fns(m);
    let reaches_static = propagate(
        &graph,
        graph
            .iter()
            .filter(|(_, c)| c.reads_static)
            .map(|(&n, _)| n)
            .collect(),
    );
    let mut writers = BTreeMap::new();
    for c in graph.values().chain(contracts.iter().map(|(_, c)| c)) {
        for &n in &c.edges {
            if !graph.contains_key(&n)
                && let Some(name) = intrinsic_writer(t, n)
            {
                writers.insert(n, name);
            }
        }
    }
    let mut indirect = None;
    loop {
        let before = writers.len();
        for (&n, c) in &graph {
            if !writers.contains_key(&n)
                && let Some(name) = c.write(&writers, &indirect)
            {
                writers.insert(n, name);
            }
        }
        if indirect.is_none()
            && let Some(name) = escaped
                .intersection(&reaches_static)
                .find_map(|n| writers.get(n))
        {
            indirect = Some(name.clone());
            continue;
        }
        if writers.len() == before {
            break;
        }
    }
    for (b, c) in contracts {
        if let Some(name) = c.write(&writers, &indirect) {
            stats.rejected += 1;
            bag.push(mk(
                t,
                "E0902",
                b.node,
                b.span,
                format!(
                    "hợp đồng có thể ghi trạng thái qua `{name}`; hãy đưa phép ghi ra khỏi hợp đồng"
                ),
            ));
        }
    }
    impure
}
impl Calls {
    fn write(
        &self,
        writers: &BTreeMap<NodeId, String>,
        indirect: &Option<String>,
    ) -> Option<String> {
        self.writer
            .as_ref()
            .or_else(|| self.edges.iter().find_map(|n| writers.get(n)))
            .or_else(|| indirect.as_ref().filter(|_| self.indirect))
            .cloned()
    }
}

/// Gom hợp đồng: trích mệnh đề từng thân `⊳`/`⊲`, chọn hàm có `⊳` được phép làm giả thiết (ADR-025 §6 + §12).
#[must_use]
pub fn build_prog_info(t: &TypesOutput, m: &MirOutput) -> ProgInfo {
    let impure = impure_fns(t, m, &mut Diagnostics::new(LIMIT), &mut Stats::default());
    prog_info(t, m, &impure)
}
fn prog_info(t: &TypesOutput, m: &MirOutput, impure: &BTreeSet<NodeId>) -> ProgInfo {
    let mut info = ProgInfo {
        keys: m.keys.clone(),
        ..ProgInfo::default()
    };
    // khoá → NodeId của MỌI hàm (kể cả prelude, vốn chỉ có hợp đồng được hạ)
    let fn_by_key: BTreeMap<&str, gt_ast::NodeId> =
        m.keys.iter().map(|(n, k)| (k.as_str(), *n)).collect();
    // vị từ thuần một đối số trả `bool`, hiệu ứng `∅`, không nhận `&!`: mô hình hoá như nguyên tử không diễn giải
    for node in m.keys.keys() {
        if impure.contains(node) {
            continue;
        }
        if let Some(sig) = t.db.sig_by_node(*node) {
            let n_args = sig.params.len() + usize::from(sig.self_kind.is_some());
            let mut_arg = matches!(sig.self_kind, Some(gt_ast::SelfKind::RefMut))
                || sig
                    .params
                    .iter()
                    .any(|p| matches!(p, gt_types::Ty::Ref(true, _)));
            // kiểu của `self` (thành viên impl) không nằm trong `sig.params`: lấy từ impl chứa thành viên
            let imp = t.db.impl_member(*node).map(|(i, _)| i);
            let gens: Vec<&gt_types::GParam> = sig
                .generics
                .iter()
                .chain(imp.iter().flat_map(|i| i.generics.iter()))
                .collect();
            // điều kiện cứng mutability bên trong (Giang 2026-10-07): vị từ trên kiểu có thể chứa ô ghi được qua `&` không phải sự kiện ổn định
            let interior = sig
                .params
                .iter()
                .any(|p| t.db.may_have_interior_mut(p, &gens))
                || imp.is_some_and(|i| t.db.may_have_interior_mut(&i.self_ty, &gens));
            if n_args == 1
                && sig.ret == gt_types::Ty::Bool
                && sig.effects.is_empty()
                && !mut_arg
                && !interior
            {
                let idx = info.pure_preds.len() as u32;
                info.pure_preds.insert(*node, idx);
            }
        }
    }
    for b in &m.bodies {
        let scope_node = match b.key.rsplit_once(['⊳', '⊲']) {
            Some((owner, _)) => fn_by_key.get(owner).copied().unwrap_or(b.node),
            None => b.node,
        };
        let scope = t.scope_of(scope_node);
        info.local_copy.insert(
            b.key.clone(),
            b.locals
                .iter()
                .map(|d| t.db.is_copy_resolved(&d.ty, &scope))
                .collect(),
        );
        let mut copy_args = BTreeSet::new();
        for (bb, block) in b.blocks.iter().enumerate() {
            let Some(TerminatorKind::Call { args, .. }) =
                block.terminator.as_ref().map(|t| &t.kind)
            else {
                continue;
            };
            for (i, a) in args.iter().enumerate() {
                if let Operand::Copy(p) | Operand::Move(p) = a
                    && !p.projection.is_empty()
                    && gt_mir::types::place_ty(b, p)
                        .is_some_and(|ty| t.db.is_copy_resolved(&ty, &scope))
                {
                    copy_args.insert((bb, i));
                }
            }
        }
        info.copy_args.insert(b.key.clone(), copy_args);
    }
    let mut counter = 0u32;
    let base = ProgInfo {
        keys: info.keys.clone(),
        pure_preds: info.pure_preds.clone(),
        ..ProgInfo::default()
    };
    for b in &m.bodies {
        if !matches!(b.kind, BodyKind::Pre | BodyKind::Post) {
            continue;
        }
        let mark = if b.kind == BodyKind::Pre {
            '⊳'
        } else {
            '⊲'
        };
        let (owner_key, _) = b
            .key
            .rsplit_once(mark)
            .expect("MIR hợp đồng thiếu dấu phân cách khoá hàm");
        let &fnode = fn_by_key
            .get(owner_key)
            .expect("MIR hợp đồng thiếu hàm sở hữu");
        let unchecked = b.uncheckable.first().map(|u| u.why.clone());
        let (prop, field_tys) = if unchecked.is_some() {
            (None, Vec::new())
        } else {
            match extract_contract_fields(b, &base, &mut counter) {
                Some((p, f)) => (Some(p), f),
                None => (None, Vec::new()),
            }
        };
        let cp = ContractProp {
            node: b.node,
            key: b.key.clone(),
            prop,
            arg_count: b.arg_count,
            arg_copy: (1..=b.arg_count)
                .map(|i| info.local_copy.get(&b.key).is_some_and(|v| v[i]))
                .collect(),
            unchecked,
            has_loop: has_cycle(b),
            field_tys,
        };
        if b.kind == BodyKind::Pre {
            info.pre.entry(fnode).or_default().push(cp);
        } else {
            info.post.entry(fnode).or_default().push(cp);
        }
    }
    info.contract_atoms = counter;
    // `⊳` chỉ làm giả thiết cho hàm CHỈ bị gọi trực tiếp: không thoát qua `FnItem`, không là thành viên của `⊐ Trait for`
    let escaped = escaped_fns(m);
    let trait_impls: BTreeSet<gt_ast::NodeId> =
        t.db.impls
            .iter()
            .filter(|i| i.trait_ref.is_some())
            .map(|i| i.node)
            .collect();
    let trait_member: BTreeSet<gt_ast::NodeId> = t
        .bodies
        .iter()
        .filter(|br| {
            br.impl_node.is_some_and(|n| {
                // chỉ thành viên của `⊐ Trait for T`
                trait_impls.contains(&n)
            })
        })
        .map(|br| br.node)
        .collect();
    // gt_entry gọi main không kiểm ⊳. Khớp find_main của runner và LLVM.
    let entries: BTreeSet<_> = m
        .bodies
        .iter()
        .filter(|b| {
            b.kind == BodyKind::Fn
                && b.key.ends_with("::main")
                && b.key.matches("::").count() == 1
                && b.arg_count == 0
        })
        .map(|b| b.node)
        .collect();
    for f in info.pre.keys() {
        if !entries.contains(f) && !escaped.contains(f) && !trait_member.contains(f) {
            info.assume_pre.insert(*f);
        }
    }
    if crate::analysis::ret_summary_on() {
        ret_summaries(m, &mut info);
    }
    info
}

/// R9 §8: khoảng giá trị trả về của từng hàm nguyên KHÔNG nằm trên chu trình gọi, tính theo hậu thứ tự của đồ thị gọi trực tiếp (hàm bị gọi
/// trước, nên tóm tắt của nó đã có khi phân tích hàm gọi). Khoảng là hợp các khoảng của `_0` trước mọi `Return` tới được, đọc từ cùng điểm
/// cố định M7 dùng (`DomainQuery`); phân tích không tin cậy, không `Return` nào tới được, hay khoảng không hữu hạn ⇒ không tóm tắt.
/// Đúng đắn: điểm cố định phủ mọi lần chạy tới `Return` (kiểm thất bại thì abort, không trả về); chỉ dùng ở lời gọi trực tiếp tới đúng thân này.
fn ret_summaries(m: &MirOutput, info: &mut ProgInfo) {
    let fns: BTreeMap<gt_ast::NodeId, &Body> = m
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Fn)
        .map(|b| (b.node, b))
        .collect();
    let callees = |b: &Body| -> Vec<gt_ast::NodeId> {
        let mut v: Vec<gt_ast::NodeId> = b
            .blocks
            .iter()
            .filter_map(|bb| match bb.terminator.as_ref().map(|t| &t.kind) {
                Some(TerminatorKind::Call {
                    callee: Callee::Fn { node, .. },
                    ..
                }) => Some(*node),
                _ => None,
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    // Kosaraju không đệ quy. Lượt đầu giữ hậu thứ tự để tính tóm tắt.
    let mut callers: BTreeMap<_, Vec<_>> = BTreeMap::new();
    let mut cyclic = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for &root in fns.keys() {
        let mut stack = vec![(root, false)];
        while let Some((n, exiting)) = stack.pop() {
            if exiting {
                order.push(n);
            } else if seen.insert(n) {
                stack.push((n, true));
                for c in callees(fns[&n]).into_iter().rev() {
                    if c == n {
                        cyclic.insert(n);
                    } else if fns.contains_key(&c) {
                        callers.entry(c).or_default().push(n);
                        stack.push((c, false));
                    }
                }
            }
        }
    }
    // Trên đồ thị đảo, mỗi lượt gom trọn một thành phần liên thông mạnh.
    // Thành phần đơn chỉ đệ quy nếu có cạnh tự gọi (đã đánh dấu ở trên).
    seen.clear();
    for &root in order.iter().rev() {
        if !seen.insert(root) {
            continue;
        }
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            if let Some(preds) = callers.get(&n) {
                for &p in preds {
                    if seen.insert(p) {
                        cyclic.insert(root);
                        cyclic.insert(p);
                        stack.push(p);
                    }
                }
            }
        }
    }
    info.ret_order.clone_from(&order);
    // Tóm tắt chỉ được đọc ở lời gọi TRỰC TIẾP (`Callee::Fn`), nên hàm không ai gọi trực tiếp (thường là `main`) không cần tóm tắt: bỏ qua để
    // không phân tích thân của nó thêm một lần (tệp kiểm sức chịu `V3_long_add_chain_250.gt`: 6,4 s → 11,6 s khi tính cả `main`, quá
    // ngân sách 10 s của LSP ⇒ E9901 trong CI 2026-12-20). Lấy lời gọi từ MỌI thân, không chỉ `BodyKind::Fn`.
    let called: BTreeSet<gt_ast::NodeId> = m.bodies.iter().flat_map(callees).collect();
    // Chia theo TẦNG: tầng của một hàm lớn hơn tầng của mọi hàm nó gọi trực tiếp và được tóm tắt, nên khi tính một tầng thì tóm tắt của mọi hàm
    // nó đọc đã có. Các hàm trong một tầng không đọc nhau ⇒ chạy song song cho đúng kết quả của bản tuần tự theo hậu thứ tự.
    let mut level: BTreeMap<gt_ast::NodeId, usize> = BTreeMap::new();
    let mut levels: Vec<Vec<gt_ast::NodeId>> = Vec::new();
    for n in order {
        if cyclic.contains(&n) || !called.contains(&n) {
            continue;
        }
        if !matches!(
            fns[&n].locals.first().map(|d| &d.ty),
            Some(gt_types::Ty::Int(_))
        ) {
            continue;
        }
        let l = callees(fns[&n])
            .iter()
            .filter_map(|c| level.get(c))
            .max()
            .map_or(0, |l| l + 1);
        level.insert(n, l);
        if levels.len() <= l {
            levels.push(Vec::new());
        }
        levels[l].push(n);
    }
    for group in levels {
        let found: Vec<_> = if group.len() >= PARALLEL_MIN_LEVEL && gt_stack::parallel_allowed() {
            gt_stack::map_parallel(
                group.len(),
                || (),
                |i, ()| ret_interval(fns[&group[i]], info),
            )
        } else {
            group.iter().map(|n| ret_interval(fns[n], info)).collect()
        };
        for (n, iv) in group.into_iter().zip(found) {
            if let Some(iv) = iv {
                info.ret_iv.insert(n, iv);
            }
        }
    }
}

/// Khoảng hữu hạn của giá trị `b` trả về, nếu phân tích tin được.
fn ret_interval(b: &Body, info: &ProgInfo) -> Option<crate::interval::Interval> {
    let q = crate::analysis::DomainQuery::new(b, info)?;
    let mut acc: Option<crate::interval::Interval> = None;
    for (i, bb) in b.blocks.iter().enumerate() {
        if !matches!(
            bb.terminator.as_ref().map(|t| &t.kind),
            Some(TerminatorKind::Return)
        ) {
            continue;
        }
        let loc = gt_mir::Location {
            block: BasicBlock(i as u32),
            statement: bb.statements.len(),
        };
        if let Some(x) = q.local_interval(loc, Local(0)) {
            acc = Some(acc.map_or(x, |a| a.join(x)));
        }
    }
    acc.filter(|iv| {
        matches!(iv.lo, crate::interval::B::Fin(_)) && matches!(iv.hi, crate::interval::B::Fin(_))
    })
}

// ====================================================================== chèn kiểm lúc chạy

/// Tham số kiểu của hàm `node` (của impl rồi của phương thức, hay `Self` của thân mặc định), đúng thứ tự backend tra thân hợp đồng.
fn identity_generics(t: &TypesOutput, node: gt_ast::NodeId) -> Vec<gt_types::Ty> {
    t.db.fn_params(node)
        .into_iter()
        .map(gt_types::Ty::Param)
        .collect()
}

fn apply_insert(t: &TypesOutput, ob: &mut Body, ins: &Insert, tails: &mut BTreeMap<u32, usize>) {
    let (block, contract, generics, args, kind) = match ins {
        Insert::Pre {
            block,
            contract,
            generics,
            args,
        } => (
            *block,
            *contract,
            generics.clone(),
            args.clone(),
            AssertKind::Precondition,
        ),
        Insert::Post {
            block,
            contract,
            params,
        } => {
            let mut a: Vec<Operand> = (1..*params)
                .map(|i| Operand::Copy(Place::local(Local(i as u32))))
                .collect();
            a.push(Operand::Copy(Place::local(Local(0))));
            (
                *block,
                *contract,
                identity_generics(t, ob.node),
                a,
                AssertKind::Postcondition,
            )
        }
    };
    let cur = *tails.get(&block).unwrap_or(&(block as usize));
    // invariant: `cur` là khối đang giữ terminator gốc (`tails` theo dõi khối đuôi sau mỗi lần tách). Mất terminator ⇒ KHÔNG được bỏ qua lặng lẽ việc chèn kiểm tra
    // lúc chạy (fail-open): panic ⇒ ICE E9901 ở tầng pass (R3, FAIL_OPEN_AUDIT).
    let Some(orig) = ob.blocks[cur].terminator.take() else {
        panic!(
            "apply_insert: khối {cur} của `{}` không còn terminator — không chèn được kiểm tra {kind:?}",
            ob.key
        );
    };
    let src = orig.source;
    let span = src.span;
    // bản sao các đối số (Move của kiểu Copy ⇒ Copy)
    let args: Vec<Operand> = args
        .into_iter()
        .map(|o| match o {
            Operand::Move(p) => Operand::Copy(p),
            o => o,
        })
        .collect();
    let tmp = Local(ob.locals.len() as u32);
    ob.locals.push(LocalDecl {
        ty: gt_types::Ty::Bool,
        regions: Vec::new(),
        kind: LocalKind::Temp,
        mutable: false,
        span,
    });
    let mid = BasicBlock(ob.blocks.len() as u32);
    let tail = BasicBlock(ob.blocks.len() as u32 + 1);
    ob.blocks[cur].statements.push(Statement {
        kind: StatementKind::StorageLive(tmp),
        source: src,
    });
    ob.blocks[cur].terminator = Some(Terminator {
        kind: TerminatorKind::Call {
            callee: Callee::Fn {
                node: contract,
                generics,
            },
            arg_spans: vec![span; args.len()],
            args,
            dest: Place::local(tmp),
            target: Some(mid),
        },
        source: src,
    });
    ob.blocks.push(BlockData {
        statements: Vec::new(),
        terminator: Some(Terminator {
            kind: TerminatorKind::Assert {
                cond: Operand::Copy(Place::local(tmp)),
                expected: true,
                kind,
                target: tail,
            },
            source: src,
        }),
    });
    ob.blocks.push(BlockData {
        statements: vec![Statement {
            kind: StatementKind::StorageDead(tmp),
            source: src,
        }],
        terminator: Some(orig),
    });
    tails.insert(block, tail.index());
}

/// Đồ thị khối có chu trình (thân hợp đồng có lượng từ)?
fn has_cycle(b: &Body) -> bool {
    let n = b.blocks.len();
    let mut state = vec![0u8; n]; // 0 chưa thăm, 1 đang thăm, 2 xong
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    state[0] = 1;
    while let Some((bb, i)) = stack.pop() {
        let succ = b.blocks[bb]
            .terminator
            .as_ref()
            .map_or_else(Vec::new, |t| t.kind.successors());
        if i < succ.len() {
            stack.push((bb, i + 1));
            let s = succ[i].index();
            match state[s] {
                1 => return true,
                0 => {
                    state[s] = 1;
                    stack.push((s, 0));
                }
                _ => {}
            }
        } else {
            state[bb] = 2;
        }
    }
    false
}

#[cfg(test)]
#[path = "../../gt-types/tests/common/mod.rs"]
mod tc;

#[cfg(test)]
mod insert_tests {
    use super::{BTreeMap, Insert, apply_insert, tc};

    /// FAIL_OPEN_AUDIT R3 (driver.rs `apply_insert`): khối không còn terminator ⇒ từng `return` LẶNG LẼ ⇒ kiểm tra lúc chạy `⊳`/`⊲` KHÔNG được chèn (fail-open).
    /// Invariant bị phá phải là lỗi NỘI BỘ (panic ⇒ ICE E9901 ở tầng pass), không bao giờ bỏ qua việc chèn.
    #[test]
    #[should_panic(expected = "terminator")]
    fn apply_insert_on_a_block_without_terminator_is_an_internal_error_not_a_silent_skip() {
        let t = tc::run(&[("main.gt", "ƒ f() → u32 ! ∅ { 1 }")]);
        let m = gt_mir::lower_program(&t);
        let mut ob = m.bodies[0].clone();
        ob.blocks[0].terminator = None;
        let ins = Insert::Pre {
            block: 0,
            contract: ob.node,
            generics: Vec::new(),
            args: Vec::new(),
        };
        apply_insert(&t, &mut ob, &ins, &mut BTreeMap::new());
    }
}
