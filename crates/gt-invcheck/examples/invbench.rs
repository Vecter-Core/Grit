//! NGHIÊN CỨU R1: đo tỉ lệ `Assert` mà M7 (`--checks=proven`) xoá và bộ kiểm độc lập gt-invcheck xác nhận được.
//! Dùng: `cargo run -p gt-invcheck --example invbench --release -- <tệp|thư mục .gt>… [--miss]`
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
    let dump = args
        .iter()
        .find_map(|a| a.strip_prefix("--dump="))
        .map(str::to_string);
    let mut files = Vec::new();
    for a in args.iter().filter(|a| !a.starts_with("--")) {
        collect(std::path::Path::new(a), &mut files);
    }
    let opts = gt_driver::Options {
        checks: Checks::Proven,
        ..gt_driver::Options::default()
    };
    let iopts = gt_invcheck::Options::default();
    let mut by_kind: BTreeMap<&'static str, Tally> = BTreeMap::new();
    let (mut ok_files, mut skipped, mut bodies, mut gave_up) = (0usize, 0usize, 0usize, 0usize);
    let (mut cands, mut kept, mut queries) = (0usize, 0usize, 0u64);
    let t0 = Instant::now();
    for f in &files {
        let Ok(text) = std::fs::read_to_string(f) else {
            continue;
        };
        let file = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let input = gt_resolve::SourceInput {
            name: gt_resolve::module_file_name_for(&file),
            text: text.replace("\r\n", "\n"),
        };
        let Ok(res) = gt_driver::check(&[input], &opts) else {
            skipped += 1;
            continue;
        };
        let Some(art) = res.open_gate() else {
            skipped += 1;
            continue;
        };
        ok_files += 1;
        let info = build_prog_info(&art.types, &art.mir);
        for (i, b) in art.mir.bodies.iter().enumerate() {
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
                ..gt_invcheck::options_for(b, &info)
            };
            let out = gt_invcheck::check_body(b, &cv, &bopts);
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
            for (bb, (k, ok)) in &proved {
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
}
