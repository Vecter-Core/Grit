//! R2 (NGHIÊN CỨU, chỉ khi bật feature `research-polonius`): khoản vay sống theo VỊ TRÍ, kiểu Polonius "naive".
//!
//! Cùng đầu vào với NLL (ràng buộc outlives của `regions::Gen`, liveness theo local của `solve::live_before`), nhưng thay câu hỏi
//! "điểm P có thuộc giá trị region của khoản vay không" (NLL, không phân biệt vị trí) bằng quan hệ theo từng điểm:
//!
//! ```text
//! subset(a,b,P)   :- cons a:b tại P (hoặc không vị trí ⇒ mọi P)
//! subset(a,c,P)   :- subset(a,b,P), subset(b,c,P)
//! subset(a,b,Q)   :- subset(a,b,P), cạnh P→Q, sống(a,Q), sống(b,Q)
//! chứa_ra(o,L,P)  :- vay L vào o tại P
//! chứa_ra(o,L,P)  :- chứa_vào(o,L,P), ¬giết(L,P)
//! chứa_ra(b,L,P)  :- chứa_ra(a,L,P), subset(a,b,P)
//! chứa_vào(o,L,Q) :- chứa_ra(o,L,P), cạnh P→Q, sống(o,Q)
//! sống_vay(L,P)   :- chứa_vào(o,L,P)            (mọi o ở đây đều sống tại P)
//! ```
//!
//! `a : b` (a outlive b) nghĩa là khoản vay chảy từ `a` sang `b` (tập khoản vay của `a` ⊆ của `b`). Region phổ quát sống ở mọi điểm.
//! Giết khoản vay: như `LoanScope` của NLL (gán đè local gốc ⇒ khoản vay đi qua `*` của nó; `StorageDead` ⇒ mọi khoản vay của local).
use crate::regions::Gen;
use crate::solve::Points;
use gt_dataflow::{BitSet, JoinSemiLattice};
use gt_mir::*;
use std::collections::{BTreeMap, BTreeSet};

/// NGHIÊN CỨU (kiểm thử đột biến): `GT_POLO_MUT=<tên>` bật đúng một đột biến; rỗng = mã thật.
fn mutant(k: &str) -> bool {
    std::env::var("GT_POLO_MUT").is_ok_and(|v| v == k)
}

/// Khoản vay sống NGAY TRƯỚC mỗi điểm.
pub(crate) struct LoanLive {
    pub at: Vec<BitSet>,
}

fn successors(body: &Body, pts: &Points) -> Vec<Vec<usize>> {
    let mut s = vec![Vec::new(); pts.total];
    for (bi, bb) in body.blocks.iter().enumerate() {
        let b = BasicBlock(bi as u32);
        for j in 0..bb.statements.len() {
            let p = pts.idx(Location {
                block: b,
                statement: j,
            });
            s[p].push(pts.idx(Location {
                block: b,
                statement: j + 1,
            }));
        }
        if let Some(t) = &bb.terminator {
            let p = pts.idx(Location {
                block: b,
                statement: bb.statements.len(),
            });
            for (qi, q) in t.kind.successors().into_iter().enumerate() {
                if qi > 0 && mutant("first_succ") {
                    break;
                }
                s[p].push(pts.idx(Location {
                    block: q,
                    statement: 0,
                }));
            }
        }
    }
    s
}

/// Bao đóng bắc cầu của một tập cạnh.
fn close(edges: &BTreeSet<(usize, usize)>) -> BTreeSet<(usize, usize)> {
    if mutant("noclose") {
        return edges.iter().copied().filter(|(a, b)| a != b).collect();
    }
    let mut adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &(a, b) in edges {
        adj.entry(a).or_default().push(b);
    }
    let mut out = BTreeSet::new();
    for &a in adj.keys() {
        let mut seen = BTreeSet::new();
        let mut stack = vec![a];
        while let Some(x) = stack.pop() {
            if let Some(ns) = adj.get(&x) {
                for &y in ns {
                    if seen.insert(y) {
                        stack.push(y);
                    }
                }
            }
        }
        for y in seen {
            if y != a {
                out.insert((a, y));
            }
        }
    }
    out
}

pub(crate) fn loan_live(g: &Gen<'_>, pts: &Points, live: &[BitSet]) -> LoanLive {
    // ĐỐI CHỨNG cho test vi sai (chỉ nghiên cứu): làm hỏng có chủ ý để xem oracle có bắt được không.
    // "flow" = bỏ bao đóng subset tại điểm (khoản vay không rời origin của phép mượn); "edge" = không đưa subset qua cạnh CFG.
    let brk = std::env::var("GT_POLO_BREAK").unwrap_or_default();
    let body = g.body;
    let n = pts.total;
    let nloans = body.borrows.len();
    let succ = successors(body, pts);
    // sống(o, P)
    let mut olive: Vec<BitSet> = (0..n).map(|_| BitSet::empty(g.n)).collect();
    for (p, lv) in live.iter().enumerate() {
        for x in lv.iter() {
            for r in &body.locals[x].regions {
                olive[p].insert(r.0 as usize);
            }
        }
        if !mutant("nouniv") {
            for (u, _) in &g.univ {
                olive[p].insert(*u);
            }
        }
    }
    // subset gốc
    let mut every: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut base: Vec<BTreeSet<(usize, usize)>> = vec![BTreeSet::new(); n];
    for c in &g.cons {
        if c.a == c.b {
            continue;
        }
        match c.at {
            Some(l) => {
                base[pts.idx(l)].insert((c.a, c.b));
            }
            None => {
                if !mutant("noevery") {
                    every.insert((c.a, c.b));
                }
            }
        }
    }
    // subset theo điểm: điểm cố định
    let mut sub: Vec<BTreeSet<(usize, usize)>> = (0..n)
        .map(|p| {
            let mut e = base[p].clone();
            e.extend(every.iter().copied());
            close(&e)
        })
        .collect();
    let mut work: BTreeSet<usize> = if brk == "edge" {
        BTreeSet::new()
    } else {
        (0..n).collect()
    };
    while let Some(&p) = work.iter().next() {
        work.remove(&p);
        for &q in &succ[p] {
            let add: Vec<(usize, usize)> = sub[p]
                .iter()
                .filter(|(a, b)| {
                    let la = olive[q].contains(*a);
                    let lb = olive[q].contains(*b);
                    let live = if mutant("subset_a") {
                        la
                    } else if mutant("subset_none") {
                        true
                    } else if mutant("subset_or") {
                        la || lb
                    } else {
                        la && lb
                    };
                    live && !sub[q].contains(&(*a, *b))
                })
                .copied()
                .collect();
            if add.is_empty() {
                continue;
            }
            let mut e = sub[q].clone();
            e.extend(add);
            sub[q] = close(&e);
            if !mutant("subset_once") {
                work.insert(q);
            }
        }
    }
    // vay và giết theo điểm
    let mut issued: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut killed: Vec<BitSet> = (0..n).map(|_| BitSet::empty(nloans)).collect();
    let kill_deref = |k: &mut BitSet, l: Local| {
        for (i, b) in body.borrows.iter().enumerate() {
            if b.place.local == l && b.place.has_deref() {
                k.insert(i);
            }
        }
    };
    for (bi, bb) in body.blocks.iter().enumerate() {
        let b = BasicBlock(bi as u32);
        for (j, s) in bb.statements.iter().enumerate() {
            let p = pts.idx(Location {
                block: b,
                statement: j,
            });
            match &s.kind {
                StatementKind::Assign(dst, rv) => {
                    if mutant("kill_local") {
                        for (i, bd) in body.borrows.iter().enumerate() {
                            if bd.place.local == dst.local {
                                killed[p].insert(i);
                            }
                        }
                    } else if dst.projection.is_empty() || mutant("kill_proj") {
                        kill_deref(&mut killed[p], dst.local);
                    }
                    if let Rvalue::Ref(bid, ..) = rv {
                        let i = bid.index();
                        let bd = &body.borrows[i];
                        // `r ← &!*r`: ghi đè `r` diệt luôn khoản vừa tạo (cùng thứ tự với LoanScope)
                        if !(dst.projection.is_empty()
                            && bd.place.local == dst.local
                            && bd.place.has_deref())
                        {
                            issued[p].push((bd.region.0 as usize, i));
                        }
                    }
                }
                StatementKind::StorageDead(l) if !mutant("nostoragedead") => {
                    for (i, bd) in body.borrows.iter().enumerate() {
                        if bd.place.local == *l {
                            killed[p].insert(i);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(t) = &bb.terminator
            && let TerminatorKind::Call { dest, .. } = &t.kind
            && dest.projection.is_empty()
            && !mutant("nocallkill")
        {
            let p = pts.idx(Location {
                block: b,
                statement: bb.statements.len(),
            });
            kill_deref(&mut killed[p], dest.local);
        }
    }
    // khoản vay theo origin: điểm cố định
    let mut cin: Vec<BTreeMap<usize, BitSet>> = vec![BTreeMap::new(); n];
    let mut work: BTreeSet<usize> = (0..n).collect();
    while let Some(&p) = work.iter().next() {
        work.remove(&p);
        let mut out: BTreeMap<usize, BitSet> = BTreeMap::new();
        for (o, ls) in &cin[p] {
            let mut s = ls.clone();
            for k in killed[p].iter() {
                s.remove(k);
            }
            out.insert(*o, s);
        }
        if !mutant("issue_after_flow") {
            for &(o, l) in &issued[p] {
                out.entry(o)
                    .or_insert_with(|| BitSet::empty(nloans))
                    .insert(l);
            }
        }
        if mutant("kill_after_issue") {
            for ls in out.values_mut() {
                for k in killed[p].iter() {
                    ls.remove(k);
                }
            }
        }
        let mut flowed: BTreeMap<usize, BitSet> = out.clone();
        if mutant("issue_after_flow") {
            for &(o, l) in &issued[p] {
                flowed
                    .entry(o)
                    .or_insert_with(|| BitSet::empty(nloans))
                    .insert(l);
            }
        }
        for &(a, b) in &sub[p] {
            if brk == "flow" {
                break;
            }
            if let Some(la) = out.get(&a) {
                flowed
                    .entry(b)
                    .or_insert_with(|| BitSet::empty(nloans))
                    .join(la);
            }
        }
        for &q in &succ[p] {
            let mut changed = false;
            for (o, ls) in &flowed {
                let live = if mutant("flow_live_p") {
                    olive[p].contains(*o)
                } else {
                    mutant("flow_nolive") || olive[q].contains(*o)
                };
                if !live || ls.is_empty() {
                    continue;
                }
                let e = cin[q].entry(*o).or_insert_with(|| BitSet::empty(nloans));
                if e.join(ls) {
                    changed = true;
                }
            }
            if changed && !mutant("loan_once") {
                work.insert(q);
            }
        }
    }
    let at = cin
        .iter()
        .map(|m| {
            let mut s = BitSet::empty(nloans);
            for ls in m.values() {
                s.join(ls);
            }
            s
        })
        .collect();
    LoanLive { at }
}
