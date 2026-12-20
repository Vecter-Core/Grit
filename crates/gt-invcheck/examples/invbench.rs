//! NGHIÊN CỨU R1: đo tỉ lệ `Assert` mà M7 (`--checks=proven`) xoá và bộ kiểm độc lập gt-invcheck xác nhận được.
//! Dùng: `cargo run -p gt-invcheck --example invbench --release -- <tệp|thư mục .gt>… [--miss] [--pkg] [--kept] [--div]`
//! `--pkg`: mỗi thư mục `src/` (gói nhiều module, như `examples/*`, `apps/*`) là MỘT đơn vị biên dịch, như `gritc check <thư mục>`.
use gt_oblig::analysis::DomainQuery;
use gt_oblig::driver::{Checks, build_prog_info};
use std::collections::BTreeMap;
use std::time::Instant;

fn collect(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if p.is_dir() {
        let mut es: Vec<_> = std::fs::read_dir(p)
            .map(|r| r.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        es.sort();
        for e in es {
            collect(&e, out);
        }
    } else if p.extension().is_some_and(|x| x == "gt") {
        out.push(p.to_path_buf());
    }
}

/// Tìm mọi thư mục `src` có tệp `.gt` (gói nhiều module).
fn collect_pkgs(p: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    if !p.is_dir() {
        return;
    }
    let mut es: Vec<_> = std::fs::read_dir(p)
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    es.sort();
    if p.file_name().is_some_and(|n| n == "src")
        && es.iter().any(|e| e.extension().is_some_and(|x| x == "gt"))
    {
        out.push(p.to_path_buf());
        return;
    }
    for e in es {
        if e.file_name().is_some_and(|n| n != "target") {
            collect_pkgs(&e, out);
        }
    }
}

fn input_of(f: &std::path::Path) -> Option<gt_resolve::SourceInput> {
    let text = std::fs::read_to_string(f).ok()?;
    let file = f
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(gt_resolve::SourceInput {
        name: gt_resolve::module_file_name_for(&file),
        text: text.replace("\r\n", "\n"),
    })
}

/// Lớp phụ thuộc (phân tích taint KHÔNG theo luồng, nên xấp xỉ trên): bit 1 = phụ thuộc tham số, bit 2 = phụ thuộc kết quả lời gọi.
fn taint(b: &gt_mir::mir::Body) -> Vec<u8> {
    use gt_mir::mir::{Operand, PlaceElem, Rvalue, StatementKind, TerminatorKind};
    let n = b.locals.len();
    let mut t = vec![0u8; n];
    for x in t
        .iter_mut()
        .take(b.arg_count.min(n.saturating_sub(1)) + 1)
        .skip(1)
    {
        *x = 1;
    }
    let place_bits = |t: &[u8], p: &gt_mir::mir::Place| -> u8 {
        let mut x = t[p.local.index()];
        for e in &p.projection {
            match e {
                PlaceElem::Index(l) => x |= t[l.index()],
                PlaceElem::Subslice { from, to } => {
                    x |= t[from.index()];
                    if let Some(to) = to {
                        x |= t[to.index()];
                    }
                }
                _ => {}
            }
        }
        x
    };
    let op_bits = |t: &[u8], o: &Operand| -> u8 {
        match o {
            Operand::Copy(p) | Operand::Move(p) => place_bits(t, p),
            Operand::Const(_) => 0,
        }
    };
    loop {
        let mut changed = false;
        for blk in &b.blocks {
            for st in &blk.statements {
                if let StatementKind::Assign(p, rv) = &st.kind {
                    let x = match rv {
                        Rvalue::Use(o)
                        | Rvalue::Repeat(o, _)
                        | Rvalue::Cast(o, _)
                        | Rvalue::CastFits(o, _)
                        | Rvalue::UnaryOp(_, o) => op_bits(&t, o),
                        Rvalue::Ref(_, _, q) | Rvalue::Len(q) | Rvalue::Discriminant(q) => {
                            place_bits(&t, q)
                        }
                        Rvalue::BinaryOp(_, a, c) | Rvalue::CheckedBinaryOp(_, a, c) => {
                            op_bits(&t, a) | op_bits(&t, c)
                        }
                        Rvalue::Aggregate(_, os) => {
                            os.iter().fold(0, |acc, o| acc | op_bits(&t, o))
                        }
                    };
                    let d = p.local.index();
                    if t[d] | x != t[d] {
                        t[d] |= x;
                        changed = true;
                    }
                }
            }
            if let Some(term) = &blk.terminator
                && let TerminatorKind::Call { args, dest, .. } = &term.kind
            {
                let x = 2 | args.iter().fold(0, |acc, o| acc | op_bits(&t, o));
                let d = dest.local.index();
                if t[d] | x != t[d] {
                    t[d] |= x;
                    changed = true;
                }
            }
        }
        if !changed {
            return t;
        }
    }
}

fn assert_class(b: &gt_mir::mir::Body, t: &[u8], bb: u32) -> u8 {
    use gt_mir::mir::{AssertKind, Operand, TerminatorKind};
    let Some(term) = b
        .blocks
        .get(bb as usize)
        .and_then(|k| k.terminator.as_ref())
    else {
        return 0;
    };
    let TerminatorKind::Assert { cond, kind, .. } = &term.kind else {
        return 0;
    };
    let ob = |o: &Operand| -> u8 {
        match o {
            Operand::Copy(p) | Operand::Move(p) => {
                let mut x = t[p.local.index()];
                for e in &p.projection {
                    if let gt_mir::mir::PlaceElem::Index(l) = e {
                        x |= t[l.index()];
                    }
                }
                x
            }
            Operand::Const(_) => 0,
        }
    };
    match kind {
        AssertKind::Overflow(_, a, c) => ob(a) | ob(c),
        AssertKind::OverflowNeg(a)
        | AssertKind::DivisionByZero(a)
        | AssertKind::RemainderByZero(a) => ob(a),
        AssertKind::IndexOutOfBounds { len, index } => ob(len) | ob(index),
        AssertKind::SliceRange { from, to, len } => ob(from) | ob(to) | ob(len),
        AssertKind::CastLossy { value, .. } => ob(value),
        _ => ob(cond),
    }
}

#[derive(Default)]
struct Tally {
    m7_removed: usize,
    certified: usize,
    extra: usize,
    total: usize,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show_miss = args.iter().any(|a| a == "--miss");
    let show_extra = args.iter().any(|a| a == "--extra");
    let show_kept = args.iter().any(|a| a == "--kept");
    // lớp của các Assert còn giữ (không M7 xoá, không gt-invcheck chứng minh): [cục bộ, tham số, lời gọi, cả hai]
    let mut kept_class: BTreeMap<&'static str, [usize; 4]> = BTreeMap::new();
    let dump = args
        .iter()
        .find_map(|a| a.strip_prefix("--dump="))
        .map(str::to_string);
    let pkg = args.iter().any(|a| a == "--pkg");
    // R9 §1 (mặc định tắt): sự kiện tuyến tính chặt sau phép chia cho hằng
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
    gt_oblig::analysis::set_unique_pre(args.iter().any(|a| a == "--unique-pre"));
    let mut files = Vec::new();
    for a in args.iter().filter(|a| !a.starts_with("--")) {
        if pkg {
            collect_pkgs(std::path::Path::new(a), &mut files);
        } else {
            collect(std::path::Path::new(a), &mut files);
        }
    }
    let opts = gt_driver::Options {
        checks: Checks::Proven,
        ..gt_driver::Options::default()
    };
    let iopts = gt_invcheck::Options::default();
    let mut by_kind: BTreeMap<&'static str, Tally> = BTreeMap::new();
    let (mut ok_files, mut skipped, mut bodies, mut gave_up) = (0usize, 0usize, 0usize, 0usize);
    let (mut cands, mut kept, mut queries) = (0usize, 0usize, 0u64);
    let (mut ret_goals, mut ret_certified) = (0usize, 0usize);
    let t0 = Instant::now();
    for f in &files {
        let inputs: Vec<gt_resolve::SourceInput> = if pkg {
            let mut fs = Vec::new();
            collect(f, &mut fs);
            fs.iter().filter_map(|q| input_of(q)).collect()
        } else {
            input_of(f).into_iter().collect()
        };
        if inputs.is_empty() {
            continue;
        }
        let Ok(res) = gt_driver::check(&inputs, &opts) else {
            skipped += 1;
            eprintln!("BỎ QUA (lỗi kiểm) {}", f.display());
            continue;
        };
        let Some(art) = res.open_gate() else {
            skipped += 1;
            eprintln!("BỎ QUA (cổng đóng) {}", f.display());
            continue;
        };
        ok_files += 1;
        let info = build_prog_info(&art.types, &art.mir);
        // R9 §8: hàm được gọi trước bên gọi (`ret_order`), để tóm tắt trả về đã xác nhận có sẵn khi kiểm bên gọi
        let mut idx: Vec<usize> = (0..art.mir.bodies.len()).collect();
        let pos: BTreeMap<gt_ast::NodeId, usize> = info
            .ret_order
            .iter()
            .enumerate()
            .map(|(k, n)| (*n, k))
            .collect();
        idx.sort_by_key(|&i| {
            let b = &art.mir.bodies[i];
            (b.kind == gt_mir::BodyKind::Fn)
                .then(|| pos.get(&b.node).copied())
                .flatten()
                .unwrap_or(usize::MAX)
        });
        let mut certified: BTreeMap<gt_ast::NodeId, (gt_oblig::ir::Term, gt_oblig::ir::Term)> =
            BTreeMap::new();
        for i in idx {
            let b = &art.mir.bodies[i];
            bodies += 1;
            let Some(rep) = art.obl.per_body.get(i) else {
                continue;
            };
            let cv: Vec<Vec<gt_oblig::ir::Prop>> = match DomainQuery::new(b, &info) {
                Some(q) => (0..b.blocks.len())
                    .map(|bb| q.block_candidates(bb))
                    .collect(),
                None => vec![Vec::new(); b.blocks.len()],
            };
            let bopts = gt_invcheck::Options {
                steps: iopts.steps,
                max_passes: iopts.max_passes,
                max_queries: iopts.max_queries,
                ret_iv: certified.clone(),
                ..gt_invcheck::options_for(b, &info)
            };
            let out = gt_invcheck::check_body(b, &cv, &bopts);
            if let Some(g) = &bopts.ret_goal {
                ret_goals += 1;
                if out.ret_ok == Some(true) {
                    ret_certified += 1;
                    certified.insert(b.node, g.clone());
                }
            }
            if dump.as_deref() == Some(b.key.as_str()) {
                let pcx = gt_mir::print::PrintCx {
                    defs: &art.types.resolve.defs,
                    db: &art.types.db,
                    keys: &art.mir.keys,
                };
                println!("{}", gt_mir::print::print_body(&pcx, b));
                println!("M7 xoá: {:?}", rep.discharged_blocks);
                println!("{out:#?}");
            }
            cands += out.candidates;
            kept += out.kept;
            queries += out.queries;
            if out.gave_up.is_some() {
                gave_up += 1;
            }
            let proved: BTreeMap<u32, (&'static str, bool)> = out
                .asserts
                .iter()
                .map(|(bb, k, ok)| (*bb, (*k, *ok)))
                .collect();
            let src_line = |bb: u32| -> String {
                let Some(blk) = b.blocks.get(bb as usize) else {
                    return String::new();
                };
                let Some(t) = blk.terminator.as_ref() else {
                    return String::new();
                };
                let module = b.key.split("::").next().unwrap_or("");
                let text = inputs
                    .iter()
                    .find(|i| i.name == module)
                    .or_else(|| (inputs.len() == 1).then(|| &inputs[0]))
                    .map(|i| i.text.as_str())
                    .unwrap_or("");
                let off = (t.source.span.start as usize).min(text.len());
                let line = text[..off].matches('\n').count() + 1;
                let ls = text[..off].rfind('\n').map_or(0, |x| x + 1);
                let le = text[off..].find('\n').map_or(text.len(), |x| off + x);
                format!("{module}:{line} | {}", text[ls..le].trim())
            };
            let tn = taint(b);
            for (bb, (k, ok)) in &proved {
                if !*ok && !rep.discharged_blocks.contains(bb) {
                    kept_class.entry(k).or_default()[assert_class(b, &tn, *bb) as usize] += 1;
                }
                if show_kept && !*ok && !rep.discharged_blocks.contains(bb) {
                    println!(
                        "KEPT {} {} bb{bb} {k} c{} {}",
                        f.display(),
                        b.key,
                        assert_class(b, &tn, *bb),
                        src_line(*bb)
                    );
                }
                let t = by_kind.entry(k).or_default();
                t.total += 1;
                let m7 = rep.discharged_blocks.contains(bb);
                if m7 {
                    t.m7_removed += 1;
                    if *ok {
                        t.certified += 1;
                    } else if show_miss {
                        println!("MISS {} {} bb{bb} {k}", f.display(), b.key);
                    }
                } else if *ok {
                    t.extra += 1;
                    if show_extra {
                        println!("EXTRA {} {} bb{bb} {k}", f.display(), b.key);
                    }
                }
            }
        }
    }
    println!(
        "tệp: {} (bỏ qua {}), thân: {bodies}, bỏ cuộc: {gave_up}, ứng viên: {cands}, giữ (quy nạp): {kept}, truy vấn: {queries}, thời gian: {:.1}s",
        ok_files,
        skipped,
        t0.elapsed().as_secs_f64()
    );
    let mut sum = Tally::default();
    println!(
        "{:<12} {:>8} {:>10} {:>10} {:>8}",
        "loại", "tổng", "M7 xoá", "xác nhận", "thêm"
    );
    for (k, t) in &by_kind {
        println!(
            "{k:<12} {:>8} {:>10} {:>10} {:>8}",
            t.total, t.m7_removed, t.certified, t.extra
        );
        sum.total += t.total;
        sum.m7_removed += t.m7_removed;
        sum.certified += t.certified;
        sum.extra += t.extra;
    }
    println!(
        "{:<12} {:>8} {:>10} {:>10} {:>8}",
        "TỔNG", sum.total, sum.m7_removed, sum.certified, sum.extra
    );
    println!(
        "Assert còn giữ theo lớp phụ thuộc (xấp xỉ): cục bộ | tham số | kết quả lời gọi | cả hai"
    );
    let mut tot = [0usize; 4];
    for (k, c) in &kept_class {
        println!("{k:<12} {:>8} {:>8} {:>8} {:>8}", c[0], c[1], c[2], c[3]);
        for i in 0..4 {
            tot[i] += c[i];
        }
    }
    println!(
        "{:<12} {:>8} {:>8} {:>8} {:>8}",
        "TỔNG", tot[0], tot[1], tot[2], tot[3]
    );
    if ret_goals > 0 {
        println!("tóm tắt trả về (R9 §8): {ret_goals} của M7, invcheck xác nhận {ret_certified}");
    }
}
