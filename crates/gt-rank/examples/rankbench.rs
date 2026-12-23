//! R8: so M8 với "đoán-rồi-kiểm" (gt-rank đoán, gt-invcheck + kernel kiểm) trên chương trình của `term_oracle`, kèm ORACLE: không chương
//! trình nào được R8 nhận mà cạn nhiên liệu trên đầu vào trải cả số âm và gần cận kiểu.
//! Dùng: `rankbench N [strip] [narrow] [show=K]`. `narrow`: đổi kiểu của chương trình thành `u8`/`i8` (hằng của bộ sinh < 20) để chạy
//! tới biên kiểu nằm gọn trong nhiên liệu ⇒ "cạn nhiên liệu" gần như chắc chắn là lặp vô hạn thật (oracle có nghĩa với cả vòng dừng do abort).
#[path = "../../gt-mir/tests/common/mod.rs"]
mod common;
#[path = "../tests/support/coverage.rs"]
mod coverage;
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
/// Hàm xếp hạng đã chứng nhận: khoá thân → đầu vòng → (hàm, nguồn các cạnh lùi vào đầu, cận trên tĩnh `M` của f ở đầu — R7 bước 3,
/// cận theo tham số ổn định — R7 bước 4).
type Heads = BTreeMap<u32, (Vec<Term>, BTreeSet<u32>, Option<i128>, Vec<Term>)>;

/// `B = max(m + 1, 0)`: số cạnh lùi tối đa của một lần vào vòng khi `f ≤ m` ở mọi lần tới đầu.
fn per_entry(m: i128) -> Result<u128, &'static str> {
    if m < 0 {
        Ok(0)
    } else {
        Ok(u128::try_from(m).map_err(|_| "M quá lớn")? + 1)
    }
}

/// R7 bước 3: `B_L` hằng từ `M_L`.
fn b_const(hs: &Heads, h: u32) -> Result<u128, &'static str> {
    per_entry(hs[&h].2.ok_or("thiếu cận M ở đầu vòng")?)
}

/// R7 bước 4: `B_L = max(min(M_L, min_j g_j(tham số)) + 1, 0)`, `ls` = các local ở một lần tới đầu bất kỳ trong lần gọi (tham số ổn định
/// nên bằng giá trị lúc vào hàm).
fn b_param(hs: &Heads, h: u32, ls: &[V]) -> Result<u128, &'static str> {
    let (_, _, m, gs) = &hs[&h];
    let v = gs.iter().filter_map(|g| eval(g, ls)).chain(*m).min();
    per_entry(v.ok_or("thiếu cận ở đầu vòng")?)
}
type Ranks = BTreeMap<String, Heads>;

/// NGHIÊN CỨU R7 bước 3: cận tĩnh số cạnh lùi trong MỘT lần gọi thân (không tính hàm được gọi): `Σ_L vào(L) · B_L` với
/// `B_L = max(M_L + 1, 0)` (cận số vòng mỗi lần vào `L`) và `vào(L) = Π_{A ⊋ L} (B_A + 1)` (mỗi vòng `A` bao `L` tới đầu nó tối đa
/// `B_A + 1` lần mỗi lần vào; giữa hai lần tới đầu `A` liên tiếp, CFG khả quy cho vào `L` tối đa một lần). Vòng = vòng tự nhiên của
/// các cạnh lùi về cùng đầu; `Err` nếu thiếu `M` ở một đầu hoặc đầu không trội nguồn cạnh lùi (CFG bất khả quy).
fn body_bound(
    b: &gt_mir::Body,
    hs: &Heads,
    bl_of: &dyn Fn(u32) -> Result<u128, &'static str>,
) -> Result<u128, &'static str> {
    let n = b.blocks.len();
    let mut preds = vec![Vec::new(); n];
    for (i, bd) in b.blocks.iter().enumerate() {
        if let Some(t) = &bd.terminator {
            for s in t.kind.successors() {
                if s.index() < n {
                    preds[s.index()].push(i);
                }
            }
        }
    }
    let mut loops: Vec<(u32, u128, Vec<bool>)> = Vec::new();
    for (&h, (_, srcs, _, _)) in hs {
        let bl = bl_of(h)?;
        let mut inl = vec![false; n];
        inl[h as usize] = true;
        let mut st: Vec<usize> = srcs.iter().map(|&u| u as usize).collect();
        while let Some(x) = st.pop() {
            if inl[x] {
                continue;
            }
            if x == 0 {
                return Err("CFG bất khả quy");
            }
            inl[x] = true;
            st.extend(preds[x].iter().copied());
        }
        loops.push((h, bl, inl));
    }
    let mut tot: u128 = 0;
    for (h, bl, _) in &loops {
        let mut e: u128 = 1;
        for (h2, b2, in2) in &loops {
            if h2 != h && in2[*h as usize] {
                e = e.saturating_mul(b2 + 1);
            }
        }
        tot = tot.saturating_add(e.saturating_mul(*bl));
    }
    Ok(tot)
}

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

/// R7 bước 4: số đầu vòng (của chương trình R8 nhận hay không) có ít nhất một cận theo tham số.
static PARAM_HEADS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn r8(m: &gt_mir::MirOutput, info: &gt_oblig::analysis::ProgInfo) -> Option<Ranks> {
    let mut ranks: Ranks = BTreeMap::new();
    gt_rank::CONG_ON.store(
        std::env::var_os("GT_CONG").is_some(),
        std::sync::atomic::Ordering::Relaxed,
    );
    let mut coverage = coverage::Coverage::default();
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
        // đối chứng `GT_BREAK_CONG=1` (lỗi cố ý, xem `Options::break_cong`): bộ đo PHẢI bắt được nhận sai
        opts.break_cong = std::env::var_os("GT_BREAK_CONG").is_some();
        // `GT_BOUND_STATIC=1`: cận trên tĩnh của f ở đầu vòng (R7 bước 3)
        opts.rank_max = std::env::var_os("GT_BOUND_STATIC").is_some();
        // `GT_STATIC_NOINV=1`: chỉ cận kiểu, không bất biến (đo phần đóng góp của bất biến)
        opts.rank_max_noinv = std::env::var_os("GT_STATIC_NOINV").is_some();
        // `GT_BOUND_PARAM=1`: cận theo tham số ổn định (R7 bước 4)
        opts.rank_param = std::env::var_os("GT_BOUND_PARAM").is_some();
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
        if !coverage.check(b, &o, &t) {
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
            if !h.param_bounds.is_empty() {
                PARAM_HEADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            e.insert(
                h.head,
                (h.ranks.clone(), srcs, h.max_at_head, h.param_bounds.clone()),
            );
        }
    }
    coverage.ranked.then_some(ranks)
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
        if std::env::var_os("GT_DUMP").is_some() {
            let pcx = gt_mir::print::PrintCx {
                defs: &t.resolve.defs,
                db: &t.db,
                keys: &m.keys,
            };
            for b in &m.bodies {
                println!("{}", gt_mir::print::print_body(&pcx, b));
            }
        }
        println!("R8 = {}", r8(&m, &info).is_some());
        // so với M8 trên cùng chương trình (mã lỗi, rỗng = nhận)
        let o = gt_term::check_termination(&t, &m, &info, &mut ZoneProver::new(24));
        let codes: Vec<&str> = o
            .report
            .diagnostics
            .iter()
            .map(|d| d.code.as_str())
            .collect();
        println!("M8 = {codes:?}");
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
        // R7 bước 3: cận tĩnh cho cả thân (mỗi lần gọi), tính một lần cho chương trình
        let stat = bound && std::env::var_os("GT_BOUND_STATIC").is_some();
        let mut bbs: BTreeMap<String, Result<u128, &'static str>> = BTreeMap::new();
        if stat && let Some(rk) = &ranks {
            for b in &m.bodies {
                if let Some(hs) = rk.get(&b.key) {
                    let r = body_bound(b, hs, &|h| b_const(hs, h));
                    match &r {
                        Ok(v) => {
                            *tally.entry("R7b3 thân có cận tĩnh").or_default() += 1;
                            if *v <= 256 {
                                *tally.entry("R7b3 thân có cận tĩnh ≤ 256").or_default() += 1;
                            }
                        }
                        Err(e) => {
                            *tally
                                .entry(if *e == "CFG bất khả quy" {
                                    "R7b3 thân CFG bất khả quy"
                                } else {
                                    "R7b3 thân thiếu cận tĩnh"
                                })
                                .or_default() += 1;
                        }
                    }
                    bbs.insert(b.key.clone(), r);
                }
            }
        }
        let mut seen_max: BTreeMap<String, u128> = BTreeMap::new();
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
                            hs.iter().map(|(h, (_, s, _, _))| (*h, s.clone())).collect(),
                        )
                    })
                    .collect();
            }
            let out = it.call_key("main::entry", args);
            if bound && let Some(rk) = &ranks {
                // R7 bước 3: tổng cạnh lùi mỗi lần gọi thân ≤ cận tĩnh của thân; mỗi lần vào vòng ≤ max(M + 1, 0)
                if stat {
                    let mut per_call: BTreeMap<u64, (&String, u128, &Vec<V>)> = BTreeMap::new();
                    let par = std::env::var_os("GT_BOUND_PARAM").is_some();
                    for (key, h, snap, k, call) in &it.loop_log {
                        per_call.entry(*call).or_insert((key, 0, snap)).1 += u128::from(*k);
                        // R7 bước 4: mỗi lần vào ≤ cận theo tham số tính ở lúc vào
                        if par
                            && let Ok(bp) = b_param(&rk[key], *h, snap)
                            && u128::from(*k) > bp
                        {
                            *tally
                                .entry("!!! R7b4 VƯỢT CẬN VÒNG THEO THAM SỐ")
                                .or_default() += 1;
                            println!("!!! R7b4 #{seed} {key} bb{h}: {k} vòng > {bp}\n{}", p.src);
                        }
                        if let Some(mm) = rk[key][h].2 {
                            let bl = if mm < 0 { 0 } else { mm + 1 };
                            if i128::from(*k) > bl {
                                *tally.entry("!!! R7b3 VƯỢT CẬN TĨNH VÒNG").or_default() += 1;
                                println!(
                                    "!!! R7b3 #{seed} {key} bb{h}: {k} vòng > M+1 = {bl}\n{}",
                                    p.src
                                );
                            }
                        }
                    }
                    for (key, tot, snap) in per_call.values() {
                        let Some(Ok(lim)) = bbs.get(*key) else {
                            continue;
                        };
                        // R7 bước 4: cận thân theo tham số của lần gọi này (luôn ≤ cận hằng vì lấy min với M)
                        if par
                            && let Some(b) = m.bodies.iter().find(|b| &b.key == *key)
                            && let Ok(pl) =
                                body_bound(b, &rk[*key], &|h| b_param(&rk[*key], h, snap))
                        {
                            *tally.entry("R7b4 tổng cận thân theo tham số").or_default() +=
                                u64::try_from(pl).unwrap_or(u64::MAX);
                            if *tot == pl {
                                *tally
                                    .entry("R7b4 lần gọi đạt đúng cận tham số")
                                    .or_default() += 1;
                            }
                            if *tot == *lim {
                                *tally.entry("R7b3 lần gọi đạt đúng cận hằng").or_default() += 1;
                            }
                            let pl2 = if std::env::var_os("GT_PARAM_BREAK").is_some() {
                                pl / 2
                            } else {
                                pl
                            };
                            if *tot > pl2 {
                                *tally
                                    .entry("!!! R7b4 VƯỢT CẬN THÂN THEO THAM SỐ")
                                    .or_default() += 1;
                                if std::env::var_os("GT_PARAM_BREAK").is_none() {
                                    println!(
                                        "!!! R7b4 #{seed} {key}: {tot} > cận tham số {pl}\n{}",
                                        p.src
                                    );
                                }
                            }
                        }
                        *tally.entry("R7b3 lần gọi thân có vòng").or_default() += 1;
                        *tally.entry("R7b3 tổng cạnh lùi").or_default() += *tot as u64;
                        *tally.entry("R7b3 tổng cận thân").or_default() +=
                            u64::try_from(*lim).unwrap_or(u64::MAX);
                        let e = seen_max.entry((*key).clone()).or_default();
                        *e = (*e).max(*tot);
                        // đối chứng `GT_STATIC_BREAK=1`: đòi cận bằng nửa cận đúng
                        let lim2 = if std::env::var_os("GT_STATIC_BREAK").is_some() {
                            lim / 2
                        } else {
                            *lim
                        };
                        if *tot > lim2 {
                            *tally.entry("!!! R7b3 VƯỢT CẬN THÂN").or_default() += 1;
                            if std::env::var_os("GT_STATIC_BREAK").is_none() {
                                println!(
                                    "!!! R7b3 #{seed} {key}: {tot} cạnh lùi > cận {lim}\n{}",
                                    p.src
                                );
                            }
                        }
                    }
                }
                for (key, h, snap, k, _) in &it.loop_log {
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
        for (key, mx) in &seen_max {
            if let Some(Ok(lim)) = bbs.get(key) {
                *tally.entry("R7b3 thân đã chạy vòng").or_default() += 1;
                if mx == lim {
                    *tally
                        .entry("R7b3 thân đạt đúng cận (khít ca xấu nhất)")
                        .or_default() += 1;
                }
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
    let ph = PARAM_HEADS.load(std::sync::atomic::Ordering::Relaxed);
    if ph > 0 {
        tally.insert("R7b4 đầu vòng có cận theo tham số", ph);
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
