//! R8: so M8 với "đoán-rồi-kiểm" (gt-rank đoán, gt-invcheck + kernel kiểm) trên chương trình của `term_oracle`, kèm ORACLE: không chương
//! trình nào được R8 nhận mà cạn nhiên liệu trên đầu vào trải cả số âm và gần cận kiểu.
//! Dùng: `rankbench N [strip] [narrow] [show=K]`. `narrow`: đổi kiểu của chương trình thành `u8`/`i8` (hằng của bộ sinh < 20) để chạy
//! tới biên kiểu nằm gọn trong nhiên liệu ⇒ "cạn nhiên liệu" gần như chắc chắn là lặp vô hạn thật (oracle có nghĩa với cả vòng dừng do abort).
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../../gt-term/tests/support/loopgen.rs"]
mod loopgen;
#[path = "../../gt-mir/tests/support/progen.rs"]
mod progen;
use gt_mir::interp::{Interp, Outcome, V};
use gt_oblig::analysis::DomainQuery;
use gt_oblig::driver::build_prog_info;
use gt_oblig::ir::{Prop, Term};
use gt_oblig::prover::ZoneProver;
use std::collections::{BTreeMap, BTreeSet};

fn ity_of(name: &str) -> gt_types::IntTy {
    match name {
        "i32" => gt_types::IntTy::I32,
        "u32" => gt_types::IntTy::U32,
        "i64" => gt_types::IntTy::I64,
        "u8" => gt_types::IntTy::U8,
        "i8" => gt_types::IntTy::I8,
        _ => gt_types::IntTy::I16,
    }
}

fn max_of(name: &str) -> i128 {
    match name {
        "i32" => i128::from(i32::MAX),
        "u32" => i128::from(u32::MAX),
        "i64" => i128::from(i64::MAX),
        "u8" => 255,
        "i8" => 127,
        _ => i128::from(i16::MAX),
    }
}

/// R8 trên mọi thân: đúng khi MỌI vòng có hàm xếp hạng được chứng nhận.
/// Hàm xếp hạng đã chứng nhận: khoá thân → đầu vòng → (hàm, nguồn các cạnh lùi vào đầu).
type Ranks = BTreeMap<String, BTreeMap<u32, (Vec<Term>, BTreeSet<u32>)>>;

/// NGHIÊN CỨU R7: giá trị của hàm xếp hạng trên các local lúc vào vòng (`None` nếu local không phải số nguyên).
fn eval(t: &Term, ls: &[V]) -> Option<i128> {
    Some(match t {
        Term::Int(k) => k.to_i128()?,
        Term::Var(v) => match ls.get(*v as usize)? {
            V::Int(x, _) => *x,
            _ => return None,
        },
        Term::Add(a, b) => eval(a, ls)?.checked_add(eval(b, ls)?)?,
        Term::Sub(a, b) => eval(a, ls)?.checked_sub(eval(b, ls)?)?,
        Term::Mul(a, b) => eval(a, ls)?.checked_mul(eval(b, ls)?)?,
        Term::Neg(a) => eval(a, ls)?.checked_neg()?,
        _ => return None,
    })
}

fn r8(m: &gt_mir::MirOutput, info: &gt_oblig::analysis::ProgInfo) -> Option<Ranks> {
    let mut ranks: Ranks = BTreeMap::new();
    gt_rank::CONG_ON.store(
        std::env::var_os("GT_CONG").is_some(),
        std::sync::atomic::Ordering::Relaxed,
    );
    for b in &m.bodies {
        let gs = gt_rank::guess(b);
        let mut cv: Vec<Vec<Prop>> = match DomainQuery::new(b, info) {
            Some(q) => (0..b.blocks.len())
                .map(|bb| q.block_candidates(bb))
                .collect(),
            None => vec![Vec::new(); b.blocks.len()],
        };
        for (bb, extra) in gs.cands.into_iter().enumerate() {
            cv[bb].extend(extra);
        }
        // oracle chạy `entry` với đầu vào tuỳ ý và không kiểm `⊳` ở nơi gọi ⇒ KHÔNG dùng giả thiết cạnh vào
        let mut opts = gt_invcheck::options_for(b, info);
        opts.entry_assumptions.clear();
        // `GT_NODEAD=1`: tắt "đường không khả thi" (đo so sánh R8 bước 2)
        opts.dead_paths = std::env::var_os("GT_NODEAD").is_none();
        // `GT_CONG=1`: mặt cắt nguyên + ứng viên đồng dư (R8 bước 3, §9)
        opts.int_cuts = std::env::var_os("GT_CONG").is_some();
        let (o, t) = gt_invcheck::check_body_term(b, &cv, &gs.rf, &opts);
        if std::env::var_os("GT_VERBOSE").is_some() {
            eprintln!(
                "thân {}: ứng viên {} giữ {} truy vấn {} dead {} bỏ cuộc {:?}",
                b.key, o.candidates, o.kept, o.queries, o.dead_hits, o.gave_up
            );
            for h in &t.heads {
                eprintln!("  đầu bb{}: thử {} xếp hạng {:?}", h.head, h.tried, h.rank);
            }
        }
        if !t.all_proven() {
            return None;
        }
        let back = gt_invcheck::retreating_edges(b);
        let e = ranks.entry(b.key.clone()).or_default();
        for h in &t.heads {
            let srcs: BTreeSet<u32> = back
                .iter()
                .filter(|(_, hh)| *hh == h.head as usize)
                .map(|(u, _)| *u as u32)
                .collect();
            h.rank.as_ref()?;
            e.insert(h.head, (h.ranks.clone(), srcs));
        }
    }
    Some(ranks)
}

fn main() {
    let n: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(1500);
    let strip = std::env::args().any(|a| a == "strip");
    let narrow = std::env::args().any(|a| a == "narrow");
    let show: usize = std::env::args()
        .find_map(|a| a.strip_prefix("show=").and_then(|v| v.parse().ok()))
        .unwrap_or(0);
    if let Some(path) = std::env::var_os("GT_SRC") {
        let src = std::fs::read_to_string(path).expect("đọc GT_SRC");
        let t = common::run(&[("main.gt", src.as_str())]);
        assert!(t.report.diagnostics.is_empty(), "lỗi kiểu");
        let m = gt_mir::lower_program(&t);
        let info = build_prog_info(&t, &m);
        println!("R8 = {}", r8(&m, &info).is_some());
        return;
    }
    let t0 = std::time::Instant::now();
    let mut tally: BTreeMap<&'static str, u64> = BTreeMap::new();
    let mut shown = 0;
    for seed in 1..=n {
        let mut g = loopgen::LGen::new(seed);
        let mut p = g.program();
        if strip {
            p.src = strip_loop_variants(&p.src);
        }
        if narrow {
            let to = if p.ty.starts_with('i') { "i8" } else { "u8" };
            p.src = narrow_ty(&p.src, p.ty, to);
            p.ty = to;
        }
        let t = common::run(&[("main.gt", p.src.as_str())]);
        if !t.report.diagnostics.is_empty() {
            *tally.entry("lỗi kiểu (bỏ)").or_default() += 1;
            continue;
        }
        let m = gt_mir::lower_program(&t);
        let info = build_prog_info(&t, &m);
        let o = gt_term::check_termination(&t, &m, &info, &mut ZoneProver::new(24));
        let m8 = o.report.diagnostics.is_empty();
        let rec = o
            .report
            .diagnostics
            .iter()
            .any(|d| d.code.as_str() == "E0703")
            || strip_loop_variants(&p.src).contains('↓');
        let ranks = if rec { None } else { r8(&m, &info) };
        let r8ok = ranks.is_some();
        // `GT_BOUND=1` (R7): ghi mỗi lần vào vòng và kiểm số vòng ≤ f(lúc vào) + 1
        let bound = std::env::var_os("GT_BOUND").is_some();
        // chạy thử: 16 đầu vào — 8 nhỏ (0..25), 8 trải số âm (kiểu có dấu) hoặc sát cận trên (kiểu không dấu)
        let ty = ity_of(p.ty);
        let signed = p.ty.starts_with('i');
        // kiểu hẹp: chạy tới biên kiểu (dừng do abort) vẫn trong nhiên liệu ⇒ oracle có nghĩa cả với vòng "chỉ nhờ cận kiểu"
        let small = p.ty == "u8" || p.ty == "i16" || p.ty == "i8";
        let fuel = if narrow {
            2_000_000
        } else if small {
            3_000_000
        } else {
            300_000
        };
        let mut rng = progen::Rng(seed ^ 0x2468_ACE0_1357_9BDF | 1);
        let mut diverged = false;
        for k in 0..16 {
            let args: Vec<V> = (0..p.entry_params)
                .map(|_| {
                    let v = if narrow {
                        if signed {
                            rng.below(256) as i128 - 128
                        } else {
                            rng.below(256) as i128
                        }
                    } else if k < 8 {
                        rng.below(26) as i128
                    } else if signed {
                        rng.below(81) as i128 - 40
                    } else if small {
                        max_of(p.ty) - rng.below(6) as i128
                    } else {
                        rng.below(26) as i128
                    };
                    V::Int(v, ty)
                })
                .collect();
            let mut it = Interp::new(&m, fuel);
            if bound && let Some(rk) = &ranks {
                it.loop_trace = rk
                    .iter()
                    .map(|(k, hs)| {
                        (
                            k.clone(),
                            hs.iter().map(|(h, (_, s))| (*h, s.clone())).collect(),
                        )
                    })
                    .collect();
            }
            let out = it.call_key("main::entry", args);
            if bound && let Some(rk) = &ranks {
                for (key, h, snap, k) in &it.loop_log {
                    let fs = &rk[key][h].0;
                    *tally.entry("R7 lần vào vòng").or_default() += 1;
                    // bước 1: hàm ĐẦU TIÊN qua được; bước 2 (`GT_BOUND_MIN=1`): min trên mọi hàm qua được (min của các cận hợp lệ)
                    // (hàm nhắc tới local chưa khởi tạo lúc vào ⇒ không cho cận, bỏ qua hàm đó)
                    let v = if std::env::var_os("GT_BOUND_MIN").is_some() {
                        fs.iter().filter_map(|f| eval(f, snap)).min()
                    } else {
                        fs.first().and_then(|f| eval(f, snap))
                    };
                    let Some(v) = v else {
                        *tally.entry("R7 không tính được f lúc vào").or_default() += 1;
                        continue;
                    };
                    let k = i128::from(*k);
                    // đối chứng `GT_BOUND_BREAK=1`: đòi cận chặt hơn mức đúng (v/2) để xem bộ kiểm có bắt được không
                    let lim = if std::env::var_os("GT_BOUND_BREAK").is_some() {
                        v / 2
                    } else {
                        v + 1
                    };
                    let ok = k == 0 || (v >= 0 && k <= lim);
                    if !ok {
                        *tally.entry("!!! R7 VƯỢT CẬN").or_default() += 1;
                        println!(
                            "!!! R7 #{seed} {key} bb{h}: {k} vòng > f = {v} (+1)\n{}",
                            p.src
                        );
                    }
                    if v >= 0 {
                        *tally.entry("R7 tổng số vòng").or_default() += k as u64;
                        *tally.entry("R7 tổng cận f+1").or_default() += (v + 1) as u64;
                        if k == v + 1 {
                            *tally.entry("R7 cận khít (số vòng = f+1)").or_default() += 1;
                        }
                    }
                }
            }
            match out {
                Outcome::OutOfFuel => diverged = true,
                Outcome::Bug(b) if b.contains("đệ quy quá sâu") => diverged = true,
                _ => {}
            }
            if diverged {
                break;
            }
        }
        *tally.entry("chương trình").or_default() += 1;
        if m8 {
            *tally.entry("M8 nhận").or_default() += 1;
        }
        if rec {
            *tally.entry("có đệ quy (R8 không xét)").or_default() += 1;
        }
        if r8ok {
            *tally.entry("R8 nhận").or_default() += 1;
        }
        if r8ok && !m8 {
            *tally.entry("R8 nhận, M8 bác").or_default() += 1;
        }
        if m8 && !r8ok && !rec {
            *tally.entry("M8 nhận, R8 bác (không đệ quy)").or_default() += 1;
            if shown < show {
                shown += 1;
                println!("#{seed} M8 nhận, R8 bác\n{}", p.src);
            }
        }
        if diverged {
            *tally.entry("cạn nhiên liệu trên đầu vào thử").or_default() += 1;
        }
        if r8ok && diverged {
            // kiểu 32/64 bit: vòng dừng do abort ở biên kiểu có thể cần ~2^31 bước ⇒ cạn nhiên liệu KHÔNG chứng tỏ lặp vô hạn
            let k = if small {
                "!!! R8 NHẬN, kiểu hẹp, MÀ CẠN NHIÊN LIỆU"
            } else {
                "R8 nhận, kiểu 32/64 bit, cạn nhiên liệu (có thể dừng do abort sau rất nhiều bước)"
            };
            *tally.entry(k).or_default() += 1;
            if k.starts_with("!!!") {
                println!("!!! #{seed} ({k})\n{}", p.src);
            }
        }
        if m8 && diverged && small {
            println!("!!! M8 #{seed} r8={r8ok}\n{}", p.src);
        }
        if m8 && diverged {
            *tally
                .entry(if small {
                    "!!! M8 NHẬN, kiểu hẹp, MÀ CẠN NHIÊN LIỆU"
                } else {
                    "M8 nhận, kiểu 32/64 bit, cạn nhiên liệu"
                })
                .or_default() += 1;
        }
        if !m8 && !r8ok && !rec && !diverged {
            *tally
                .entry("cả hai bác, không đệ quy, dừng trên thử")
                .or_default() += 1;
            if shown < show {
                shown += 1;
                println!("#{seed} cả hai bác\n{}", p.src);
            }
        }
    }
    for (k, v) in &tally {
        println!("{v:6}  {k}");
    }
    println!("thời gian {:.1}s", t0.elapsed().as_secs_f64());
}

fn strip_loop_variants(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(k) = rest.find('⟳') {
        out.push_str(&rest[..k]);
        let tail = &rest[k..];
        let brace = tail.find('{').unwrap_or(tail.len());
        let head = &tail[..brace];
        match head.find(" ↓ ") {
            Some(v) => {
                out.push_str(&head[..v]);
                out.push(' ');
            }
            None => out.push_str(head),
        }
        rest = &tail[brace..];
    }
    out.push_str(rest);
    out
}

/// Đổi kiểu `from` → `to` ở chú thích kiểu (`: T`, `→ T`) và hậu tố hằng (`3T`); không đụng tên biến.
fn narrow_ty(src: &str, from: &str, to: &str) -> String {
    let mut out = String::new();
    let mut i = 0;
    let b = src.as_bytes();
    while i < src.len() {
        if src[i..].starts_with(from) {
            let prev = src[..i].chars().next_back();
            let next_ok = src[i + from.len()..]
                .chars()
                .next()
                .is_none_or(|c| !c.is_alphanumeric());
            let prev_ok = prev.is_some_and(|c| {
                c.is_ascii_digit()
                    || c == ' ' && (src[..i].ends_with(": ") || src[..i].ends_with("→ "))
            });
            if next_ok && prev_ok {
                out.push_str(to);
                i += from.len();
                continue;
            }
        }
        let c = src[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8().max(1);
        let _ = b;
    }
    out
}
