//! Bộ giải của bộ soát đệ quy (ADR-M8-47): khử Fourier–Motzkin trên các bất đẳng thức `Σ aᵢxᵢ + k ≤ 0` với ẩn nguyên.
//! Chỉ trả lời "chắc chắn vô nghiệm". Tràn số, quá lớn hay không biết đều trả `false`.

use super::{Cond, Lin};

/// Số nhánh `∨` tối đa được tách; phần vượt bị bỏ (yếu giả thiết đi, không mạnh lên).
const CASES: usize = 64;
/// Số bất đẳng thức tối đa trong lúc khử.
const LIMIT: usize = 1500;

/// Đưa về dạng chuẩn phủ định rỗng: trả danh sách "tuyển" của một điều kiện, mỗi nhánh là một hội các `≤ 0`.
fn cases(c: &Cond, positive: bool) -> Vec<Vec<Lin>> {
    let one = |v: Vec<Lin>| vec![v];
    match (c, positive) {
        (Cond::Unknown, _) | (Cond::True, true) => one(Vec::new()),
        (Cond::True, false) => Vec::new(),
        (Cond::Not(x), p) => cases(x, !p),
        (Cond::Le(l), true) => one(vec![l.clone()]),
        // ¬(l ≤ 0) ⇔ 1 − l ≤ 0
        (Cond::Le(l), false) => Lin::num(1)
            .add(l, -1)
            .map_or_else(|| one(Vec::new()), |n| one(vec![n])),
        (Cond::Eq(l), true) => match Lin::num(0).add(l, -1) {
            Some(n) => one(vec![l.clone(), n]),
            None => one(Vec::new()),
        },
        (Cond::Eq(l), false) => match (l.add(&Lin::num(1), 1), Lin::num(1).add(l, -1)) {
            (Some(a), Some(b)) => vec![vec![a], vec![b]],
            _ => one(Vec::new()),
        },
        (Cond::And(v), true) => product(v, true),
        (Cond::Or(v), false) => product(v, false),
        (Cond::Or(v), true) | (Cond::And(v), false) => {
            let mut out = Vec::new();
            for x in v {
                out.extend(cases(x, positive));
                if out.len() > CASES {
                    return one(Vec::new());
                }
            }
            out
        }
    }
}

fn product(v: &[Cond], positive: bool) -> Vec<Vec<Lin>> {
    let mut out: Vec<Vec<Lin>> = vec![Vec::new()];
    for x in v {
        out = cross(out, &cases(x, positive));
    }
    out
}

/// `(∨ a) ∧ (∨ b)`; quá nhiều nhánh thì bỏ `b` (trừ khi `b` chỉ có một nhánh).
fn cross(a: Vec<Vec<Lin>>, b: &[Vec<Lin>]) -> Vec<Vec<Lin>> {
    if a.len().saturating_mul(b.len()) > CASES {
        return a;
    }
    let mut out = Vec::new();
    for x in &a {
        for y in b {
            let mut z = x.clone();
            z.extend(y.iter().cloned());
            out.push(z);
        }
    }
    out
}

pub(super) fn unsat(all: &[Cond], bounds: &[(Option<i128>, Option<i128>)]) -> bool {
    // giả thiết một nhánh trước, để nhánh `∨` bị bỏ (nếu có) là phần ít chắc chắn; mục tiêu (cuối) luôn được giữ
    let Some((goal, rest)) = all.split_last() else {
        return false;
    };
    let mut total = cases(goal, true);
    let mut splits = Vec::new();
    for c in rest {
        let k = cases(c, true);
        match k.len() {
            1 => total = cross(total, &k),
            _ => splits.push(k),
        }
    }
    for k in splits.iter().rev() {
        total = cross(total, k);
    }
    total.iter().all(|conj| infeasible(conj, bounds))
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i128::try_from(a).unwrap_or(1)
}

/// Chia cho ước chung; vì ẩn nguyên nên hằng được làm tròn lên.
fn tighten(mut l: Lin) -> Lin {
    let g = l.t.values().fold(0, |g, a| gcd(g, *a));
    if g > 1 {
        l.t.values_mut().for_each(|a| *a /= g);
        l.k = l.k.div_euclid(g) + i128::from(l.k.rem_euclid(g) != 0);
    }
    l
}

fn infeasible(conj: &[Lin], bounds: &[(Option<i128>, Option<i128>)]) -> bool {
    let mut set: Vec<Lin> = conj.to_vec();
    let mut vars: Vec<u32> = set.iter().flat_map(|l| l.t.keys().copied()).collect();
    vars.sort_unstable();
    vars.dedup();
    for v in &vars {
        let (lo, hi) = bounds.get(*v as usize).copied().unwrap_or((None, None));
        if let Some(n) = lo.and_then(|lo| Lin::num(lo).add(&Lin::var(*v), -1)) {
            set.push(n);
        }
        if let Some(n) = hi.and_then(|hi| Lin::var(*v).add(&Lin::num(hi), -1)) {
            set.push(n);
        }
    }
    loop {
        let mut next: std::collections::BTreeMap<std::collections::BTreeMap<u32, i128>, i128> =
            std::collections::BTreeMap::new();
        for l in set {
            let l = tighten(l);
            if l.t.is_empty() {
                if l.k > 0 {
                    return true;
                }
                continue;
            }
            // cùng vế trái: giữ cận chặt nhất
            let k = next.entry(l.t).or_insert(l.k);
            *k = (*k).max(l.k);
        }
        let set_now: Vec<Lin> = next.into_iter().map(|(t, k)| Lin { t, k }).collect();
        // khử ẩn sinh ít bất đẳng thức nhất
        let mut count: std::collections::BTreeMap<u32, (usize, usize)> =
            std::collections::BTreeMap::new();
        for l in &set_now {
            for (v, a) in &l.t {
                let c = count.entry(*v).or_default();
                if *a > 0 {
                    c.0 += 1;
                } else {
                    c.1 += 1;
                }
            }
        }
        let Some((&v, _)) = count.iter().min_by_key(|(_, (p, n))| p * n) else {
            return false;
        };
        let (with, mut without): (Vec<Lin>, Vec<Lin>) =
            set_now.into_iter().partition(|l| l.t.contains_key(&v));
        let (up, down): (Vec<Lin>, Vec<Lin>) = with.into_iter().partition(|l| l.t[&v] > 0);
        if up.len().saturating_mul(down.len()) + without.len() > LIMIT {
            return false;
        }
        for u in &up {
            for d in &down {
                let (a, b) = (u.t[&v], -d.t[&v]);
                let g = gcd(a, b);
                let sum = Lin::num(0).add(u, b / g).and_then(|s| s.add(d, a / g));
                if let Some(s) = sum {
                    without.push(s);
                }
            }
        }
        set = without;
    }
}
