//! Bộ giải của bộ soát đệ quy (ADR-M8-47): khử Fourier–Motzkin trên các bất đẳng thức `Σ aᵢxᵢ + k ≤ 0` với ẩn nguyên.
//! Chỉ trả lời "chắc chắn vô nghiệm". Tràn số, quá lớn hay không biết đều trả `false`.

use super::{Cond, Lin};
use std::cell::Cell;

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
fn cross(mut a: Vec<Vec<Lin>>, b: &[Vec<Lin>]) -> Vec<Vec<Lin>> {
    // một nhánh thì nối tại chỗ: phần lớn điều kiện là hội, chép cả đống mỗi lần thì tốn bậc hai
    if let [y] = b {
        a.iter_mut().for_each(|x| x.extend(y.iter().cloned()));
        return a;
    }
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

/// `work` là ngân sách theo số hàng bộ khử đi qua (và số điều kiện đọc vào): hết thì trả `false`.
pub(super) fn unsat(
    all: &[Cond],
    bounds: &[(Option<i128>, Option<i128>)],
    work: &Cell<u64>,
) -> bool {
    if !charge(work, all.len()) {
        return false;
    }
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
    // thử riêng phần hội trước: hầu hết mục tiêu không cần nhánh `∨` nào, và tách nhánh nhân thời gian lên
    if !splits.is_empty() && total.iter().all(|conj| infeasible(conj, bounds, work)) {
        return true;
    }
    for k in splits.iter().rev() {
        total = cross(total, k);
    }
    total.iter().all(|conj| infeasible(conj, bounds, work))
}

fn charge(work: &Cell<u64>, n: usize) -> bool {
    let n = u64::try_from(n).unwrap_or(u64::MAX).saturating_add(1);
    let left = work.get().saturating_sub(n);
    work.set(left);
    left > 0
}

fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i128::try_from(a).unwrap_or(1)
}

/// Chia cho ước chung; vì ẩn nguyên nên hằng được làm tròn lên.
fn tighten(l: &mut Row) {
    let g = l.0.iter().fold(0, |g, a| gcd(g, a.1));
    if g > 1 {
        l.0.iter_mut().for_each(|a| a.1 /= g);
        l.1 = l.1.div_euclid(g) + i128::from(l.1.rem_euclid(g) != 0);
    }
}

fn infeasible(conj: &[Lin], bounds: &[(Option<i128>, Option<i128>)], work: &Cell<u64>) -> bool {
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
    // hàng phẳng (ẩn tăng dần, hệ số): so, gộp và duyệt rẻ hơn nhiều so với `BTreeMap` trong vòng khử
    let mut set: Vec<Row> = set
        .into_iter()
        .map(|l| (l.t.into_iter().collect(), l.k))
        .collect();
    loop {
        if !charge(work, set.len()) {
            return false;
        }
        let mut next = Vec::with_capacity(set.len());
        for mut l in set {
            tighten(&mut l);
            if l.0.is_empty() {
                if l.1 > 0 {
                    return true;
                }
                continue;
            }
            next.push(l);
        }
        // cùng vế trái: giữ cận chặt nhất
        next.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1)));
        next.dedup_by(|a, b| a.0 == b.0);
        // khử ẩn sinh ít bất đẳng thức nhất
        let mut signs: Vec<(u32, bool)> = next
            .iter()
            .flat_map(|l| l.0.iter().map(|(v, a)| (*v, *a > 0)))
            .collect();
        signs.sort_unstable();
        let Some(v) = signs
            .chunk_by(|a, b| a.0 == b.0)
            .min_by_key(|c| {
                let down = c.partition_point(|x| !x.1);
                (c.len() - down) * down
            })
            .map(|c| c[0].0)
        else {
            return false;
        };
        let mut without = Vec::new();
        let (mut up, mut down) = (Vec::new(), Vec::new());
        for l in next {
            match l.0.binary_search_by_key(&v, |x| x.0) {
                Ok(i) if l.0[i].1 > 0 => up.push((l.0[i].1, l)),
                Ok(i) => down.push((-l.0[i].1, l)),
                Err(_) => without.push(l),
            }
        }
        if up.len().saturating_mul(down.len()) + without.len() > LIMIT {
            return false;
        }
        if !charge(work, up.len().saturating_mul(down.len())) {
            return false;
        }
        for (a, u) in &up {
            for (b, d) in &down {
                let g = gcd(*a, *b);
                if let Some(s) = combine(u, b / g, d, a / g) {
                    without.push(s);
                }
            }
        }
        set = without;
    }
}

/// `Σ aᵢxᵢ + k ≤ 0` dạng phẳng.
type Row = (Vec<(u32, i128)>, i128);

/// `m·a + n·b`; tràn số thì bỏ hàng (yếu giả thiết đi).
fn combine(a: &Row, m: i128, b: &Row, n: i128) -> Option<Row> {
    let mut t = Vec::with_capacity(a.0.len() + b.0.len());
    let (mut i, mut j) = (0, 0);
    while i < a.0.len() || j < b.0.len() {
        let x = a.0.get(i).map_or(u32::MAX, |p| p.0);
        let y = b.0.get(j).map_or(u32::MAX, |p| p.0);
        let v = x.min(y);
        let mut c = 0i128;
        if x == v && i < a.0.len() {
            c = c.checked_add(a.0[i].1.checked_mul(m)?)?;
            i += 1;
        }
        if y == v && j < b.0.len() {
            c = c.checked_add(b.0[j].1.checked_mul(n)?)?;
            j += 1;
        }
        if c != 0 {
            t.push((v, c));
        }
    }
    let k = a.1.checked_mul(m)?.checked_add(b.1.checked_mul(n)?)?;
    Some((t, k))
}
