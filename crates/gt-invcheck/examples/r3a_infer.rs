//! NGHIÊN CỨU R3-a (mẫu thử NGOÀI trình biên dịch): suy tiền điều kiện `⊳` cho hàm từ các check M7 còn giữ, chỉ giữ ứng viên khi
//! gritc chứng minh được nó ở MỌI điểm gọi (hoặc ít nhất làm tổng số check giảm mà không sinh lỗi). Không đổi gritc: công cụ viết lại
//! MÃ NGUỒN (thêm mệnh đề `⊳ P` trước thân hàm) rồi chạy lại `gt_driver::check` với `--checks=proven` và đếm `Assert` còn lại.
//!
//! Dùng: `cargo run -p gt-invcheck --example r3a_infer --release -- <thư mục src/ của gói>… [--out=DIR] [--v]`
//!
//! Ứng viên: một nghĩa vụ bị giữ (`Status::Lowered`) trong hàm tự do `mod::f` (không phải `main`), mà mục tiêu, sau khi dịch sang
//! dạng tuyến tính, là MỘT hội các ràng buộc chỉ nhắc tham số nguyên KHÔNG khả biến hoặc độ dài lát tham số (`p.len()`). Chỉ in được
//! các dạng không thể tự tràn khi gritc lượng giá hợp đồng: `x ≤ K`, `x ≥ K` (K trong miền kiểu), `x ≤ y`, `x < y`.
//! Tham số không khả biến nên giá trị tại check = giá trị lúc vào hàm: `⊳ P` ⇒ check đúng (đúng đắn do gritc chứng minh lại, không do công cụ).
use gt_driver::{Options, check};
use gt_kernel::linear::{Key, Lin, dnf, refutation_dnf};
use gt_mir::mir::{BodyKind, LocalKind, TerminatorKind};
use gt_oblig::analysis::{LEN_BASE, Status};
use gt_oblig::driver::{Checks, OblOutput};
use gt_resolve::SourceInput;
use std::collections::BTreeMap;

struct Module {
    name: String,
    file: String,
    text: String,
}

fn load(dir: &std::path::Path) -> Vec<Module> {
    let mut es: Vec<_> = if dir.is_file() {
        vec![dir.to_path_buf()]
    } else {
        std::fs::read_dir(dir)
            .map(|r| r.flatten().map(|e| e.path()).collect())
            .unwrap_or_default()
    };
    es.sort();
    es.into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "gt"))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?.replace("\r\n", "\n");
            let f = p.file_name()?.to_string_lossy().into_owned();
            let file = gt_resolve::module_file_name_for(&f);
            Some(Module {
                name: file.strip_suffix(".gt").unwrap_or(&file).to_string(),
                file,
                text,
            })
        })
        .collect()
}

struct Outcome {
    errors: Vec<String>,
    asserts: usize,
    /// tiền điều kiện không chứng minh được ⇒ kiểm lúc chạy ở điểm gọi (N0901)
    n0901: usize,
    obl: Option<OblOutput>,
    mir: Option<gt_mir::MirOutput>,
}

fn run(mods: &[Module]) -> Outcome {
    let inputs: Vec<SourceInput> = mods
        .iter()
        .map(|m| SourceInput {
            name: m.file.clone(),
            text: m.text.clone(),
        })
        .collect();
    let opts = Options {
        checks: Checks::Proven,
        ..Options::default()
    };
    let Ok(mut res) = check(&inputs, &opts) else {
        return Outcome {
            errors: vec!["lỗi kiểm".into()],
            asserts: usize::MAX,
            n0901: usize::MAX,
            obl: None,
            mir: None,
        };
    };
    let n0901 = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str() == "N0901")
        .count();
    if std::env::var("GT_R3A_ERRS").as_deref() == Ok("1") {
        // in vị trí chẩn đoán lỗi để đọc tay (chuỗi R3-b): tệp:dòng và đoạn mã
        for d in res
            .report
            .diagnostics
            .iter()
            .filter(|d| d.code.as_str().starts_with('E'))
        {
            let text = mods
                .iter()
                .find(|m| m.file == d.file)
                .map(|m| m.text.as_str())
                .unwrap_or("");
            let at = (d.span.start as usize).min(text.len());
            let line = text[..at].matches('\n').count() + 1;
            let end = (d.span.end as usize).clamp(at, text.len());
            eprintln!(
                "  {} {}:{line} `{}` — {}",
                d.code.as_str(),
                d.file,
                &text[at..end],
                d.message
            );
        }
    }
    let errors: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .map(|d| d.code.as_str().to_string())
        .filter(|c| c.starts_with('E'))
        .collect();
    let Some(art) = res.take_gated() else {
        return Outcome {
            errors: if errors.is_empty() {
                vec!["cổng đóng".into()]
            } else {
                errors
            },
            asserts: usize::MAX,
            n0901: usize::MAX,
            obl: None,
            mir: None,
        };
    };
    if std::env::var("GT_R3A_PRE").as_deref() == Ok("1") {
        // in nghĩa vụ `Pre` chưa chứng minh (cần bật --unique-pre để cổng mở khi có E0902)
        for rep in &art.obl.per_body {
            for j in &rep.judged {
                if (j.ob.kind == gt_oblig::ir::ObKind::Pre
                    && !matches!(j.status, Status::Discharged { .. }))
                    || matches!(j.status, Status::DefinitelyFalse)
                {
                    eprintln!(
                        "  PRE {} {:?} {:?} goal: {}",
                        j.ob.id,
                        j.ob.kind,
                        j.status,
                        j.ob.goal.to_text()
                    );
                    for v in &j.ob.vars {
                        eprintln!("    var v{} = {}", v.id, v.name);
                    }
                    for h in &j.ob.hyps {
                        eprintln!("    hyp {}", h.to_text());
                    }
                }
            }
        }
    }
    // chỉ thân hàm thường (thân hợp đồng chỉ chạy khi kiểm lúc chạy ở điểm gọi, và lời kiểm đó đã là một `Assert` ở bên gọi)
    let asserts = art
        .obl
        .bodies
        .iter()
        .filter(|b| b.kind == BodyKind::Fn)
        .map(|b| {
            b.blocks
                .iter()
                .filter(|bb| {
                    matches!(
                        bb.terminator.as_ref().map(|t| &t.kind),
                        Some(TerminatorKind::Assert { .. })
                    )
                })
                .count()
        })
        .sum();
    Outcome {
        errors,
        asserts,
        n0901,
        obl: Some(art.obl),
        mir: Some(art.mir),
    }
}

/// Tên nguồn của biến nghĩa vụ `v` trong thân `b`: tham số nguyên không khả biến, hoặc `p.len()` của tham số lát.
fn src_name(b: &gt_mir::mir::Body, v: u32) -> Option<(String, &'static str)> {
    let (l, is_len) = if v >= LEN_BASE {
        ((v - LEN_BASE) as usize, true)
    } else {
        (v as usize, false)
    };
    if l == 0 || l > b.arg_count {
        return None;
    }
    let d = b.locals.get(l)?;
    let LocalKind::Arg(Some(name)) = &d.kind else {
        return None;
    };
    if d.mutable {
        return None;
    }
    if is_len {
        return Some((format!("{name}.len()"), "usize"));
    }
    match &d.ty {
        gt_types::Ty::Int(it) => Some((name.clone(), it.name())),
        _ => None,
    }
}

fn int_range(ty: &str) -> (i128, i128) {
    match ty {
        "u8" => (0, 255),
        "u16" => (0, 65535),
        "u32" => (0, u32::MAX as i128),
        "u64" | "usize" => (0, u64::MAX as i128),
        "i8" => (-128, 127),
        "i16" => (-32768, 32767),
        "i32" => (i32::MIN as i128, i32::MAX as i128),
        "i64" | "isize" => (i64::MIN as i128, i64::MAX as i128),
        _ => (1, 0),
    }
}

/// Một ràng buộc của tiền điều kiện ứng viên (đã chuẩn hoá để gộp: giữ cận mạnh nhất).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Cand {
    /// `x ≤ k`
    Upper(String, &'static str, i128),
    /// `x ≥ k`
    Lower(String, &'static str, i128),
    /// `p − q + c ≤ 0`, tức `p + c ≤ q`
    Diff(String, String, &'static str, i128),
}

impl Cand {
    fn print(&self) -> String {
        match self {
            Cand::Upper(x, ty, k) => format!("{x} <= {k}{ty}"),
            Cand::Lower(x, ty, k) => format!("{x} >= {k}{ty}"),
            // `∧`/`∨` của hợp đồng đánh giá tắt (vế phải chỉ chạy khi cần) nên vế phải không tràn
            Cand::Diff(p, q, ty, c) => match *c {
                0 => format!("{p} <= {q}"),
                1 => format!("{p} < {q}"),
                c if c >= 2 => format!("({p} <= {q} ∧ {q} - {p} >= {c}{ty})"),
                c => format!("({p} <= {q} ∨ {p} - {q} <= {}{ty})", -c),
            },
        }
    }
}

/// Một ràng buộc `Σ a·k + c ≤ 0` ⇒ ứng viên in được không tự tràn; `Err(())` nếu dạng không hỗ trợ, `Ok(None)` nếu hiển nhiên đúng.
fn cand_of(b: &gt_mir::mir::Body, coef: &BTreeMap<Key, i128>, c: i128) -> Result<Option<Cand>, ()> {
    let mut terms = Vec::new();
    for (k, a) in coef {
        let Key::Var(v) = k else { return Err(()) };
        terms.push((src_name(b, *v).ok_or(())?, *a));
    }
    match terms.as_slice() {
        [((x, ty), a)] => {
            let (lo, hi) = int_range(ty);
            if *a > 0 {
                let k = (-c).div_euclid(*a);
                if k >= hi {
                    return Ok(None);
                }
                if k < lo {
                    return Err(());
                }
                Ok(Some(Cand::Upper(x.clone(), ty, k)))
            } else {
                let aa = -*a;
                let k = (c + aa - 1).div_euclid(aa);
                if k <= lo {
                    return Ok(None);
                }
                if k > hi {
                    return Err(());
                }
                Ok(Some(Cand::Lower(x.clone(), ty, k)))
            }
        }
        [((x, tx), ax), ((y, ty), ay)] if tx == ty => match (ax, ay) {
            (1, -1) => Ok(Some(Cand::Diff(x.clone(), y.clone(), tx, c))),
            (-1, 1) => Ok(Some(Cand::Diff(y.clone(), x.clone(), tx, c))),
            _ => Err(()),
        },
        _ => Err(()),
    }
}

/// Gộp: cùng biến/cùng cặp ⇒ giữ ràng buộc mạnh nhất.
fn merge(v: &mut Vec<Cand>) {
    let mut out: Vec<Cand> = Vec::new();
    for c in v.drain(..) {
        let mut merged = false;
        for o in &mut out {
            match (&mut *o, &c) {
                (Cand::Upper(x, _, k), Cand::Upper(y, _, j)) if x == y => {
                    *k = (*k).min(*j);
                    merged = true;
                }
                (Cand::Lower(x, _, k), Cand::Lower(y, _, j)) if x == y => {
                    *k = (*k).max(*j);
                    merged = true;
                }
                (Cand::Diff(p, q, _, k), Cand::Diff(p2, q2, _, j)) if p == p2 && q == q2 => {
                    *k = (*k).max(*j);
                    merged = true;
                }
                _ => {}
            }
            if merged {
                break;
            }
        }
        if !merged {
            out.push(c);
        }
    }
    out.sort();
    *v = out;
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Chuẩn hoá `Σ a·k + c ≤ 0`: chia cho ƯCLN các hệ số (làm tròn hằng lên — chặt hơn trên số nguyên, vẫn đúng).
fn norm(mut l: Lin) -> Lin {
    let g = l.coef.values().fold(0, |g, a| gcd(g, *a));
    if g > 1 {
        for a in l.coef.values_mut() {
            *a /= g;
        }
        l.c = l.c.div_euclid(g) + i128::from(l.c.rem_euclid(g) != 0);
    }
    l
}

/// Khử Fourier–Motzkin mọi khoá thoả `drop`. `None` nếu nổ (quá nhiều ràng buộc) hoặc tràn.
fn project(mut cons: Vec<Lin>, drop: impl Fn(&Key) -> bool) -> Option<Vec<Lin>> {
    while let Some(k) = cons
        .iter()
        .flat_map(|l| l.coef.keys())
        .find(|k| drop(k))
        .cloned()
    {
        let (mut pos, mut neg, mut rest) = (Vec::new(), Vec::new(), Vec::new());
        for l in cons {
            match l.coef.get(&k).copied().unwrap_or(0) {
                a if a > 0 => pos.push((a, l)),
                a if a < 0 => neg.push((-a, l)),
                _ => rest.push(l),
            }
        }
        for (ap, p) in &pos {
            for (an, n) in &neg {
                // an·p + ap·n: hệ số của k triệt tiêu
                let comb = p.scale(*an)?.add_scaled(n, *ap)?;
                let comb = norm(comb);
                if comb.coef.is_empty() {
                    if comb.c > 0 {
                        // hệ vô nghiệm: hyps ∧ ¬goal mâu thuẫn ⇒ goal đã đúng, không cần ứng viên
                        return Some(vec![comb]);
                    }
                    continue;
                }
                if !rest.contains(&comb) {
                    rest.push(comb);
                }
            }
        }
        if rest.len() > 400 {
            return None;
        }
        cons = rest;
    }
    Some(cons)
}

/// ABDUCTION: tìm `P(tham số)` đủ để `hyps ∧ P ⇒ goal`. `P` yếu nhất là `¬∃ biến khác. (cận ∧ hyps ∧ ¬goal)`; chiếu bằng Fourier–Motzkin
/// lên các khoá là tham số, rồi với MỖI ca của DNF lấy một vế phủ định in được (mạnh hơn `P` yếu nhất nên vẫn đủ). gritc kiểm lại hết.
fn kname(b: &gt_mir::mir::Body, k: &Key) -> String {
    match k {
        Key::Var(v) => match src_name(b, *v) {
            Some((n, _)) => n,
            None => {
                let (l, len) = if *v >= LEN_BASE {
                    (*v - LEN_BASE, ".len()")
                } else {
                    (*v, "")
                };
                let nm = b.locals.get(l as usize).map(|d| match &d.kind {
                    LocalKind::Arg(Some(n)) => format!("{n}{}", if d.mutable { "!" } else { "" }),
                    LocalKind::User { name, .. } => name.clone(),
                    _ => format!("_{l}"),
                });
                format!("{}{len}", nm.unwrap_or(format!("v{v}")))
            }
        },
        Key::Opaque(o) => format!("«{o}»"),
    }
}

fn show(b: &gt_mir::mir::Body, l: &Lin) -> String {
    let mut s = String::new();
    for (k, a) in &l.coef {
        s += &format!("{a:+}·{} ", kname(b, k));
    }
    format!("{s}{:+} ≤ 0", l.c)
}

/// GT_R3A_WHY=1: in lý do suy ngược thất bại (thước đo cho hướng "theo bất biến vòng lặp").
fn why(b: &gt_mir::mir::Body, ob: &gt_oblig::ir::Obligation) {
    if std::env::var("GT_R3A_WHY").is_err() {
        return;
    }
    let is_param = |k: &Key| matches!(k, Key::Var(v) if src_name(b, *v).is_some());
    eprintln!("WHY {} goal={:?}", b.key, ob.goal);
    let Some(d) = refutation_dnf(ob) else {
        eprintln!("  -> refutation_dnf None");
        return;
    };
    for (ci, case) in d.iter().enumerate() {
        let others: std::collections::BTreeSet<String> = case
            .cons
            .iter()
            .flat_map(|l| l.coef.keys())
            .filter(|k| !is_param(k))
            .map(|k| kname(b, k))
            .collect();
        eprintln!(
            "  ca {ci}: {} ràng buộc, biến khử: {:?}",
            case.cons.len(),
            others
        );
        match project(case.cons.clone(), |k| !is_param(k)) {
            None => eprintln!("    -> FM vượt trần"),
            Some(pr) => {
                for l in &pr {
                    eprintln!("    proj: {}", show(b, l));
                }
            }
        }
    }
}

static ALL_PICKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn abduce(b: &gt_mir::mir::Body, ob: &gt_oblig::ir::Obligation) -> Option<Vec<Cand>> {
    why(b, ob);
    let d = refutation_dnf(ob)?;
    let is_param = |k: &Key| matches!(k, Key::Var(v) if src_name(b, *v).is_some());
    let mut out = Vec::new();
    for case in &d {
        let proj = project(case.cons.clone(), |k| !is_param(k))?;
        if proj.iter().any(|l| l.coef.is_empty() && l.c > 0) {
            continue; // ca này tự vô nghiệm
        }
        // ¬(l ≤ 0) ⇔ l ≥ 1 ⇔ −l + 1 ≤ 0: chọn vế in được, không tầm thường và không sát biên kiểu (vế sát biên thường là phủ định
        // của chính cận kiểu, gần như luôn sai ⇒ gritc sẽ bác ở điểm gọi)
        let sane = |c: &Cand| match c {
            Cand::Upper(_, _, k) | Cand::Lower(_, _, k) => k.unsigned_abs() < 1 << 40,
            Cand::Diff(_, _, _, k) => k.unsigned_abs() < 1 << 40,
        };
        let picks: Vec<Cand> = proj
            .iter()
            .filter_map(|l| {
                let mut neg = l.scale(-1)?;
                neg.c += 1;
                cand_of(b, &neg.coef, neg.c).ok().flatten().filter(sane)
            })
            .collect();
        if picks.is_empty() {
            return None;
        }
        if ALL_PICKS.load(std::sync::atomic::Ordering::SeqCst) {
            // R3-a §7: mỗi vế phủ định đều ĐỦ cho ca này; thử tất cả (quan hệ hai biến trước), gritc lọc
            let mut picks = picks;
            picks.sort_by_key(|c| !matches!(c, Cand::Diff(..)));
            picks.truncate(6);
            out.extend(picks);
        } else {
            out.push(picks[0].clone());
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Ứng viên cho từng hàm: khoá hàm → các mệnh đề (đã khử trùng lặp).
fn candidates(
    obl: &OblOutput,
    mir: &gt_mir::MirOutput,
    stats: &mut BTreeMap<&'static str, usize>,
) -> BTreeMap<String, Vec<String>> {
    candidates_where(obl, mir, stats, |_| true)
}

/// Như [`candidates`] nhưng chỉ xét nghĩa vụ thoả `keep` (R3-b: chỉ nghĩa vụ `Pre` chưa chứng minh ở bên gọi).
fn candidates_where(
    obl: &OblOutput,
    mir: &gt_mir::MirOutput,
    stats: &mut BTreeMap<&'static str, usize>,
    keep: impl Fn(&gt_oblig::analysis::Judged) -> bool,
) -> BTreeMap<String, Vec<String>> {
    let mut acc: BTreeMap<String, Vec<Cand>> = BTreeMap::new();
    // hàm có ít nhất một lời gọi trực tiếp từ thân KHÁC (hàm không ai gọi là mã chết: thêm `⊳` cho nó "thắng" vô nghĩa)
    let mut called: BTreeMap<gt_ast::NodeId, usize> = BTreeMap::new();
    for b in &mir.bodies {
        for bb in &b.blocks {
            if let Some(t) = &bb.terminator
                && let TerminatorKind::Call {
                    callee: gt_mir::mir::Callee::Fn { node, .. },
                    ..
                } = &t.kind
                && *node != b.node
            {
                *called.entry(*node).or_default() += 1;
            }
        }
    }
    for (i, rep) in obl.per_body.iter().enumerate() {
        let Some(b) = mir.bodies.get(i) else { continue };
        if b.kind != BodyKind::Fn {
            continue;
        }
        for j in &rep.judged {
            if !matches!(j.status, Status::Lowered { .. }) || !keep(j) {
                continue;
            }
            *stats.entry("giữ").or_default() += 1;
            let segs: Vec<&str> = b.key.split("::").collect();
            if segs.len() != 2 || segs[1] == "main" {
                *stats
                    .entry("bỏ: không phải hàm tự do / là main")
                    .or_default() += 1;
                continue;
            }
            if !called.contains_key(&b.node) {
                *stats
                    .entry("bỏ: hàm không có lời gọi trực tiếp")
                    .or_default() += 1;
                continue;
            }
            let Some(d) = dnf(&j.ob.goal, true) else {
                *stats.entry("bỏ: không dịch được").or_default() += 1;
                continue;
            };
            let [case] = d.as_slice() else {
                *stats.entry("bỏ: mục tiêu nhiều ca").or_default() += 1;
                continue;
            };
            if !case.atoms.is_empty() {
                *stats.entry("bỏ: có nguyên tử bool").or_default() += 1;
                continue;
            }
            let got: Result<Vec<Option<Cand>>, ()> =
                case.cons.iter().map(|l| cand_of(b, &l.coef, l.c)).collect();
            let ps: Vec<Option<Cand>> = match got {
                Ok(ps) => ps,
                Err(()) => match abduce(b, &j.ob) {
                    Some(ps) => {
                        *stats.entry("suy ngược (Fourier–Motzkin)").or_default() += 1;
                        ps.into_iter().map(Some).collect()
                    }
                    None => {
                        *stats
                            .entry("bỏ: nhắc biến không phải tham số / dạng không in được")
                            .or_default() += 1;
                        continue;
                    }
                },
            };
            let ps: Vec<Cand> = ps.into_iter().flatten().collect();
            if ps.is_empty() {
                continue;
            }
            *stats.entry("ứng viên").or_default() += 1;
            acc.entry(b.key.clone()).or_default().extend(ps);
        }
    }
    acc.into_iter()
        .map(|(k, mut v)| {
            merge(&mut v);
            (k, v.iter().map(Cand::print).collect())
        })
        .collect()
}

/// Chèn `⊳ clause` ngay trước `{` mở thân của `ƒ fname(`. `None` nếu không tìm được đúng một chỗ.
fn insert_pre(text: &str, fname: &str, clause: &str) -> Option<String> {
    // `ƒ tên(` hoặc `ƒ tên<…>(`; phải duy nhất trong tệp
    let pat = format!("ƒ {fname}");
    let hits: Vec<usize> = text
        .match_indices(&pat)
        .map(|(at, _)| at + pat.len())
        .filter(|&e| matches!(text.as_bytes().get(e), Some(b'(' | b'<')))
        .collect();
    let [mut i] = hits[..] else {
        return None;
    };
    let bytes = text.as_bytes();
    // bỏ qua tham số kiểu `<…>` rồi danh sách tham số `(…)`
    for (open, close) in [(b'<', b'>'), (b'(', b')')] {
        if bytes.get(i) != Some(&open) {
            continue;
        }
        let mut depth = 0i32;
        loop {
            let c = *bytes.get(i)?;
            if c == open || (open == b'(' && c == b'[') {
                depth += 1;
            } else if c == close || (open == b'(' && c == b']') {
                depth -= 1;
            }
            i += 1;
            if depth == 0 {
                break;
            }
        }
    }
    // tiếp tới thân `{` hoặc biến thể `↓` (thứ tự cú pháp: `! hiệu ứng ⊳ … ↓ … {`);
    // bỏ qua tập hiệu ứng `! {div, …}`
    let mut after_bang = false;
    let pos = loop {
        let rest = text.get(i..)?;
        let c = rest.chars().next()?;
        match c {
            '!' => after_bang = true,
            '{' if after_bang => {
                i += rest.find('}')?;
                after_bang = false;
            }
            '{' | '↓' => break i,
            c if c.is_whitespace() => {}
            _ => after_bang = false,
        }
        i += c.len_utf8();
    };
    Some(format!(
        "{} ⊳ {clause} {}",
        text[..pos].trim_end(),
        &text[pos..]
    ))
}

fn apply(mods: &[Module], key: &str, clause: &str) -> Option<Vec<Module>> {
    let (module, fname) = key.split_once("::")?;
    let mut out = Vec::new();
    let mut hit = false;
    for m in mods {
        let text = if m.name == module {
            hit = true;
            insert_pre(&m.text, fname, clause)?
        } else {
            m.text.clone()
        };
        out.push(Module {
            name: m.name.clone(),
            file: m.file.clone(),
            text,
        });
    }
    hit.then_some(out)
}

/// Kết quả một chuỗi R3-b: các mệnh đề `(hàm, mệnh đề)` đã thêm, các mô-đun sau khi chèn, và lần đo cuối.
type Chain = (Vec<(String, String)>, Vec<Module>, Outcome);

/// R3-b (liên thủ tục): `next` vừa thêm một `⊳` mà bên gọi chưa chứng minh được. Suy tiền điều kiện cho
/// chính bên gọi từ nghĩa vụ `Pre` còn giữ ở đó, lan ngược tới `depth` tầng. Lượt sinh bật `unique_pre` (để
/// E0902 thành nghĩa vụ đọc được thay vì đóng cổng) và tuỳ `params`; lượt ĐO luôn tắt cả hai, nên điều kiện
/// nhận vẫn là của R3-a strict. Trả chuỗi mệnh đề đã thêm, các mô-đun và kết quả đo.
#[allow(clippy::too_many_arguments)]
fn chain(
    next: &[Module],
    cur: &Outcome,
    strict: bool,
    params: bool,
    depth: usize,
    seen: &mut Vec<String>,
    budget: &mut usize,
    verbose: bool,
) -> Option<Chain> {
    if depth == 0 || *budget == 0 {
        return None;
    }
    let ud = gt_oblig::analysis::unique_pre_on();
    gt_oblig::analysis::set_unique_pre(true);
    gt_oblig::analysis::set_abduct_params(params);
    let g = run(next);
    gt_oblig::analysis::set_unique_pre(ud);
    gt_oblig::analysis::set_abduct_params(false);
    let (Some(obl), Some(mir)) = (&g.obl, &g.mir) else {
        return None;
    };
    let mut st = BTreeMap::new();
    let cc = candidates_where(obl, mir, &mut st, |j| {
        j.ob.kind == gt_oblig::ir::ObKind::Pre
    });
    for (gkey, mut clauses) in cc {
        if seen.contains(&gkey) {
            continue; // không quay vòng trên đồ thị gọi
        }
        if clauses.len() > 1 {
            clauses.insert(0, clauses.join(" ∧ "));
        }
        for cl in clauses {
            if *budget == 0 {
                return None;
            }
            *budget -= 1;
            let Some(n2) = apply(next, &gkey, &cl) else {
                continue;
            };
            let o = run(&n2);
            let ok =
                o.errors.is_empty() && o.asserts < cur.asserts && (!strict || o.n0901 <= cur.n0901);
            if verbose {
                eprintln!(
                    "    chuỗi[{depth}] {gkey} ⊳ {cl}: {} → {} {:?} N0901 {} {}",
                    cur.asserts,
                    o.asserts,
                    o.errors,
                    o.n0901,
                    if ok { "NHẬN" } else { "bỏ" }
                );
            }
            if ok {
                return Some((vec![(gkey, cl)], n2, o));
            }
            seen.push(gkey.clone());
            if let Some((mut more, m, o)) =
                chain(&n2, cur, strict, params, depth - 1, seen, budget, verbose)
            {
                more.insert(0, (gkey.clone(), cl));
                seen.pop();
                return Some((more, m, o));
            }
            seen.pop();
        }
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verbose = args.iter().any(|a| a == "--v");
    let strict = args.iter().any(|a| a == "--strict");
    // --unique-pre: cờ ĐO (gt_oblig::analysis::set_unique_pre), coi tiền điều kiện có đối số `&!` là kiểm
    // được lúc chạy; chỉ để đếm lợi ích của đề xuất E0902, không phải ngữ nghĩa hiện hành
    gt_oblig::analysis::set_unique_pre(args.iter().any(|a| a == "--unique-pre"));
    // --div: bật R9 §1 (sự kiện chia hằng, cờ tắt mặc định) để đo R3-a cộng R9
    gt_oblig::analysis::set_div_facts(args.iter().any(|a| a == "--div"));
    // R9: bảy cờ mặc định BẬT (`--dwl` vẫn tắt); `--r9-off` tắt cả bảy (đo đối chứng), cờ riêng như `--vec` bật lại từng cái
    let r9_off = args.iter().any(|a| a == "--r9-off");
    gt_oblig::analysis::set_deref_write_len(args.iter().any(|a| a == "--dwl"));
    gt_oblig::analysis::set_sum_rel(!r9_off || args.iter().any(|a| a == "--sum"));
    gt_oblig::analysis::set_fact_subst(!r9_off || args.iter().any(|a| a == "--sub"));
    gt_oblig::analysis::set_goal_fold(!r9_off || args.iter().any(|a| a == "--fold"));
    gt_oblig::analysis::set_vec_len(!r9_off || args.iter().any(|a| a == "--vec"));
    gt_oblig::analysis::set_join_iv(!r9_off || args.iter().any(|a| a == "--joiniv"));
    gt_oblig::analysis::set_lin_compact(!r9_off || args.iter().any(|a| a == "--lincomp"));
    gt_oblig::analysis::set_ret_summary(!r9_off || args.iter().any(|a| a == "--retsum"));
    let params = args.iter().any(|a| a == "--params");
    // --chain=N: R3-b, lan tiền điều kiện ngược lên chuỗi gọi tới N tầng khi bên gọi chưa chứng minh được
    let chain_depth: usize = args
        .iter()
        .find_map(|a| a.strip_prefix("--chain="))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    ALL_PICKS.store(params, std::sync::atomic::Ordering::SeqCst);
    let (mut tot_before, mut tot_after, mut tot_acc, mut tot_files) =
        (0usize, 0usize, 0usize, 0usize);
    let mut tot_stats: BTreeMap<&'static str, usize> = BTreeMap::new();
    let out_dir = args
        .iter()
        .find_map(|a| a.strip_prefix("--out="))
        .map(str::to_string);
    for dir in args.iter().filter(|a| !a.starts_with("--")) {
        let mut mods = load(std::path::Path::new(dir));
        let base = run(&mods);
        if base.obl.is_none() {
            println!("{dir}: BỎ QUA ({:?})", base.errors);
            continue;
        }
        let before = base.asserts;
        let n0901_before = base.n0901;
        if args.iter().any(|a| a == "--count") {
            // chỉ đếm (đo R9 §5): Assert và N0901 của lần chạy gốc
            println!("{dir}: Assert {before}, N0901 {n0901_before}");
            continue;
        }
        let mut cur = base;
        let mut accepted: Vec<(String, String)> = Vec::new();
        let mut tried = 0usize;
        let mut stats: BTreeMap<&'static str, usize> = BTreeMap::new();
        for round in 0..6 {
            // --params (R3-a §7): sinh ứng viên từ một lần chạy riêng mà giả thiết nghĩa vụ kèm quan hệ với tham số; đo/nhận vẫn bằng `cur`
            let cr = if params {
                gt_oblig::analysis::set_abduct_params(true);
                let r = run(&mods);
                gt_oblig::analysis::set_abduct_params(false);
                Some(r)
            } else {
                None
            };
            let src = cr.as_ref().unwrap_or(&cur);
            let (Some(obl), Some(mir)) = (&src.obl, &src.mir) else {
                break;
            };
            let mut st = BTreeMap::new();
            let cands = candidates(obl, mir, &mut st);
            if round == 0 {
                stats = st;
            }
            let mut changed = false;
            for (key, mut clauses) in cands {
                clauses.retain(|cl| !accepted.iter().any(|(k, c)| k == &key && c == cl));
                // thử cả hội trước (một check trong hàm thường cần nhiều mệnh đề cùng lúc mới giảm được tổng)
                if clauses.len() > 1 {
                    clauses.insert(0, clauses.join(" ∧ "));
                }
                for cl in clauses {
                    if accepted.iter().any(|(k, c)| k == &key && c == &cl) {
                        continue;
                    }
                    tried += 1;
                    let Some(next) = apply(&mods, &key, &cl) else {
                        if verbose {
                            eprintln!("  không chèn được: {key} ⊳ {cl}");
                        }
                        continue;
                    };
                    let o = run(&next);
                    // --strict: R3-a đúng nghĩa — tiền điều kiện phải được CHỨNG MINH ở mọi điểm gọi (không thêm N0901)
                    let ok = o.errors.is_empty()
                        && o.asserts < cur.asserts
                        && (!strict || o.n0901 <= cur.n0901);
                    if verbose {
                        eprintln!(
                            "  vòng {round} {key} ⊳ {cl}: {} → {} {:?} {}",
                            cur.asserts,
                            o.asserts,
                            o.errors,
                            if ok { "NHẬN" } else { "bỏ" }
                        );
                    }
                    if ok {
                        mods = next;
                        cur = o;
                        accepted.push((key.clone(), cl));
                        changed = true;
                    } else if chain_depth > 0 {
                        let mut seen = vec![key.clone()];
                        let mut budget = 24usize;
                        if let Some((more, m, o)) = chain(
                            &next,
                            &cur,
                            strict,
                            params,
                            chain_depth,
                            &mut seen,
                            &mut budget,
                            verbose,
                        ) {
                            mods = m;
                            cur = o;
                            accepted.push((key.clone(), cl));
                            accepted.extend(
                                more.into_iter().map(|(k, c)| (k, format!("{c}   [chuỗi]"))),
                            );
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        tot_files += 1;
        tot_before += before;
        tot_after += cur.asserts;
        tot_acc += accepted.len();
        for (k, v) in &stats {
            *tot_stats.entry(k).or_default() += v;
        }
        if verbose || cur.asserts < before {
            println!(
                "{dir}: Assert {before} → {} (N0901 {} → {}) | ứng viên thử {tried}, nhận {} | {:?}",
                cur.asserts,
                n0901_before,
                cur.n0901,
                accepted.len(),
                stats
            );
            for (k, c) in &accepted {
                println!("  NHẬN {k} ⊳ {c}");
            }
        }
        if let Some(od) = &out_dir {
            let d = std::path::Path::new(od).join(
                std::path::Path::new(dir)
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("_"),
            );
            let _ = std::fs::create_dir_all(&d);
            for m in &mods {
                let _ = std::fs::write(d.join(format!("{}.gt", m.name)), &m.text);
            }
        }
    }
    println!(
        "TỔNG ({} đơn vị, strict={strict}): Assert {tot_before} → {tot_after}, nhận {tot_acc} | {:?}",
        tot_files, tot_stats
    );
}
