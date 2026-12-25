//! Zone (DBM, Miné 2001): ràng buộc hiệu `x_i − x_j ≤ c` giữa các biến nguyên (ADR-025 §2). `m[i][j] = Some(c)` là cận trên của
//! `x_i − x_j`; `None` = không ràng buộc. Mọi số học trên hằng là `i128` CÓ KIỂM TRÀN: tràn ⇒ bỏ ràng buộc (None), không quấn vòng.
//! Luôn giữ ở dạng ĐÓNG BAO (bắc cầu) sau mỗi thao tác; âm chu trình ⇒ rỗng (không tới được).

use std::cell::RefCell;
use std::collections::HashMap;

/// Số ma trận đã đóng được nhớ (mỗi luồng) trước khi xoá làm lại.
const CLOSED_CAP: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zone {
    n: usize,
    m: Vec<Option<i128>>,
    empty: bool,
}

fn add(a: Option<i128>, b: Option<i128>) -> Option<i128> {
    a?.checked_add(b?)
}

/// Cận lớn hơn (nới lỏng): `None` (∞) thắng.
fn max(a: Option<i128>, b: Option<i128>) -> Option<i128> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.max(y)),
        _ => None,
    }
}

impl Zone {
    #[must_use]
    pub fn new(n: usize) -> Zone {
        let mut m = vec![None; n * n];
        for i in 0..n {
            m[i * n + i] = Some(0);
        }
        Zone { n, m, empty: false }
    }

    #[must_use]
    #[allow(clippy::len_without_is_empty)] // `n` là số biến, không phải số phần tử; rỗng là `is_empty_set`
    pub fn len(&self) -> usize {
        self.n
    }

    #[must_use]
    pub fn is_empty_set(&self) -> bool {
        self.empty
    }

    #[must_use]
    pub fn get(&self, i: usize, j: usize) -> Option<i128> {
        if self.empty {
            Some(i128::MIN)
        } else {
            self.m[i * self.n + j]
        }
    }

    fn set(&mut self, i: usize, j: usize, v: Option<i128>) {
        let n = self.n;
        self.m[i * n + j] = v;
    }

    /// Thêm `x_i − x_j ≤ c` rồi đóng bao tăng dần (O(n²)).
    pub fn add_le(&mut self, i: usize, j: usize, c: i128) {
        if self.empty || i == j && c >= 0 {
            return;
        }
        let n = self.n;
        if let Some(cur) = self.m[i * n + j]
            && cur <= c
        {
            return;
        }
        self.set(i, j, Some(c));
        for k in 0..n {
            for l in 0..n {
                // đường k → … x_k − x_i ≤ m[k][i]; cạnh i→j; x_j − x_l ≤ m[j][l]
                let via = add(add(self.m[k * n + i], Some(c)), self.m[j * n + l]);
                if let Some(v) = via {
                    let cur = self.m[k * n + l];
                    if cur.is_none_or(|x| v < x) {
                        self.m[k * n + l] = Some(v);
                    }
                }
            }
        }
        for k in 0..n {
            if self.m[k * n + k].is_some_and(|v| v < 0) {
                self.empty = true;
                return;
            }
        }
    }

    /// Quên biến `x` (gán đè không biết): xoá hàng và cột của nó.
    pub fn forget(&mut self, x: usize) {
        if self.empty {
            return;
        }
        let n = self.n;
        for k in 0..n {
            if k != x {
                self.m[x * n + k] = None;
                self.m[k * n + x] = None;
            }
        }
        self.m[x * n + x] = Some(0);
    }

    /// `x := x + c` (đã chứng minh không tràn): dịch hàng/cột.
    pub fn shift(&mut self, x: usize, c: i128) {
        if self.empty {
            return;
        }
        let n = self.n;
        for k in 0..n {
            if k == x {
                continue;
            }
            // x_new − x_k = (x_old + c) − x_k ≤ m[x][k] + c ;  x_k − x_new ≤ m[k][x] − c
            self.m[x * n + k] = add(self.m[x * n + k], Some(c));
            self.m[k * n + x] = add(self.m[k * n + x], c.checked_neg());
        }
    }

    /// `x_mới ≤ x_cũ + c` (GÓI 12; dùng cho `x ← x / k`, `x ← a % x`): MỌI cận trên của `x` so với biến khác dịch `+c`, mọi cận dưới bị
    /// bỏ (giá trị mới có thể nhỏ hơn bất kỳ). Giữ bao đóng: `m'[x][j] = m[x][j] + c ≤ m[x][k] + c + m[k][j] = m'[x][k] + m'[k][j]`;
    /// đường qua cột `x` đều vô cực. Tràn khi cộng ⇒ bỏ ràng buộc (yếu hơn, vẫn sound).
    pub fn shift_upper(&mut self, x: usize, c: i128) {
        if self.empty {
            return;
        }
        let n = self.n;
        for k in 0..n {
            if k == x {
                continue;
            }
            self.m[x * n + k] = add(self.m[x * n + k], Some(c));
            self.m[k * n + x] = None;
        }
    }

    /// `x_mới = x_cũ + δ` với `δ ∈ [lo, hi]` (`None` = không chặn phía đó; cần `lo ≤ hi`) — Kiểm kê GĐ1 2026-11-30, `x ← k·x + c` (k ≥ 2):
    /// `x_mới − x_k ≤ m[x][k] + hi`, `x_k − x_mới ≤ m[k][x] − lo`. Giữ bao đóng như `shift_upper` (đường qua `x` cộng `hi − lo ≥ 0`).
    /// Tràn khi cộng ⇒ bỏ ràng buộc (yếu hơn, vẫn sound).
    pub fn shift_range(&mut self, x: usize, lo: Option<i128>, hi: Option<i128>) {
        if self.empty {
            return;
        }
        if let (Some(l), Some(h)) = (lo, hi)
            && l > h
        {
            self.forget(x);
            return;
        }
        let n = self.n;
        for k in 0..n {
            if k == x {
                continue;
            }
            self.m[x * n + k] = add(self.m[x * n + k], hi);
            self.m[k * n + x] = add(self.m[k * n + x], lo.and_then(i128::checked_neg));
        }
    }

    /// `x := y + c` (x ≠ y): quên `x` rồi thêm hai ràng buộc, đóng bao.
    pub fn assign_copy(&mut self, x: usize, y: usize, c: i128) {
        self.forget(x);
        self.add_le(x, y, c);
        if let Some(nc) = c.checked_neg() {
            self.add_le(y, x, nc);
        }
    }

    #[must_use]
    pub fn join(&self, o: &Zone) -> Zone {
        if self.empty {
            return o.clone();
        }
        if o.empty {
            return self.clone();
        }
        let mut r = self.clone();
        for k in 0..self.m.len() {
            r.m[k] = max(self.m[k], o.m[k]);
        }
        r
    }

    /// R9 §6b: thêm `x_i − x_j ≤ hi_i − lo_j` cho mọi cặp có cận hữu hạn (sự thật suy từ khoảng), rồi đóng bao Floyd–Warshall O(n³).
    pub fn tighten_unary(&mut self, lo: &[Option<i128>], hi: &[Option<i128>]) {
        if self.empty {
            return;
        }
        let n = self.n;
        for (i, hi_i) in hi.iter().enumerate().take(n) {
            let Some(h) = *hi_i else { continue };
            for (j, lo_j) in lo.iter().enumerate().take(n) {
                if i == j {
                    continue;
                }
                let Some(c) = lo_j.and_then(|l| h.checked_sub(l)) else {
                    continue;
                };
                if self.m[i * n + j].is_none_or(|x| c < x) {
                    self.m[i * n + j] = Some(c);
                }
            }
        }
        self.close();
        for k in 0..n {
            if self.m[k * n + k].is_some_and(|v| v < 0) {
                self.empty = true;
                return;
            }
        }
    }

    /// Đóng bao Floyd–Warshall. Điểm bất động lặp đi lặp lại cùng vài ma trận (đo trên hàm 18 vòng lặp: 12410 lượt, 343 ma trận khác
    /// nhau, lượt nào cũng đã đóng sẵn), nên nhớ các ma trận ĐÃ đóng bằng đường hẹp (không tràn, không chu trình âm): gặp lại đúng từng ô thì đóng bao không
    /// đổi gì. Băm chỉ để tìm; quyết định bằng so sánh cả ma trận.
    fn close(&mut self) {
        thread_local! {
            static CLOSED: RefCell<HashMap<u64, Vec<Option<i128>>>> = RefCell::default();
        }
        let key = |m: &[Option<i128>]| {
            m.iter().fold(0u64, |h, c| {
                let v = c.map_or(1 << 127, |v| v as u128);
                (h.rotate_left(5) ^ (v as u64) ^ (v >> 64) as u64)
                    .wrapping_mul(0x517c_c1b7_2722_0a95)
            })
        };
        if CLOSED.with_borrow(|c| c.get(&key(&self.m)) == Some(&self.m)) {
            return;
        }
        if !self.close_narrow() {
            // tràn hoặc chu trình âm: một lượt Floyd–Warshall chưa chắc là điểm bất động, nên KHÔNG nhớ.
            self.close_checked();
            return;
        }
        CLOSED.with_borrow_mut(|c| {
            if c.len() >= CLOSED_CAP {
                c.clear();
            }
            c.insert(key(&self.m), self.m.clone());
        });
    }

    /// Floyd–Warshall tại chỗ, cộng có kiểm tràn (tràn ⇒ không ràng buộc).
    fn close_checked(&mut self) {
        let n = self.n;
        for k in 0..n {
            for i in 0..n {
                for j in 0..n {
                    if let Some(v) = add(self.m[i * n + k], self.m[k * n + j])
                        && self.m[i * n + j].is_none_or(|x| v < x)
                    {
                        self.m[i * n + j] = Some(v);
                    }
                }
            }
        }
    }

    /// Cùng phép đóng bao như `close_checked`, nhanh hơn: ô 16 byte thay vì 32, không kiểm tràn vì mọi giá trị đủ nhỏ. Trả `false`
    /// (KHÔNG sửa gì) khi có cận quá lớn hoặc có chu trình âm: `close_checked` chạy thay, nên kết quả luôn trùng từng ô.
    fn close_narrow(&mut self) -> bool {
        // |cận| < LIMIT và số biến nhỏ ⇒ mọi đường đơn ≪ NONE/2, `NONE + cận` không tràn và vẫn > NONE/2.
        const LIMIT: i128 = 1 << 96;
        const NONE: i128 = 1 << 120;
        const CUT: i128 = NONE / 2;
        let n = self.n;
        if n > 64 {
            return false;
        }
        let mut d = Vec::with_capacity(self.m.len());
        for c in &self.m {
            match *c {
                None => d.push(NONE),
                Some(v) if v > -LIMIT && v < LIMIT => d.push(v),
                Some(_) => return false,
            }
        }
        let mut row = vec![NONE; n];
        for k in 0..n {
            // đường chéo không âm ⇒ hàng k và cột k không đổi trong lượt k, nên bản chép của hàng là đủ.
            row.copy_from_slice(&d[k * n..(k + 1) * n]);
            if row[k] < 0 {
                return false;
            }
            for cells in d.chunks_exact_mut(n) {
                let ik = cells[k];
                if ik >= CUT {
                    continue;
                }
                for (cell, &kj) in cells.iter_mut().zip(&row) {
                    *cell = (*cell).min(ik + kj);
                }
            }
        }
        if (0..n).any(|k| d[k * n + k] < 0) {
            return false;
        }
        for (c, v) in self.m.iter_mut().zip(d) {
            *c = (v < CUT).then_some(v);
        }
        true
    }

    /// Widening chuẩn: giữ ràng buộc của `self` chỉ khi `new` không làm nó lỏng hơn; ngược lại bỏ.
    #[must_use]
    pub fn widen(&self, new: &Zone) -> Zone {
        if self.empty {
            return new.clone();
        }
        if new.empty {
            return self.clone();
        }
        let mut r = self.clone();
        for k in 0..self.m.len() {
            r.m[k] = match (self.m[k], new.m[k]) {
                (Some(a), Some(b)) if b <= a => Some(a),
                _ => None,
            };
        }
        r
    }

    /// `self ⊑ o` (self mạnh hơn hoặc bằng o).
    #[must_use]
    pub fn leq(&self, o: &Zone) -> bool {
        if self.empty {
            return true;
        }
        if o.empty {
            return false;
        }
        (0..self.m.len()).all(|k| match (self.m[k], o.m[k]) {
            (_, None) => true,
            (Some(a), Some(b)) => a <= b,
            (None, Some(_)) => false,
        })
    }

    /// Giao (`meet`) với ràng buộc của `o`.
    pub fn meet_with(&mut self, o: &Zone) {
        if self.empty {
            return;
        }
        if o.empty {
            self.empty = true;
            return;
        }
        let n = self.n;
        for i in 0..n {
            for j in 0..n {
                if let Some(c) = o.m[i * n + j] {
                    self.add_le(i, j, c);
                }
            }
        }
    }

    /// Bỏ MỌI quan hệ (chỉ còn khoảng): dùng khi hết ngân sách (D20).
    pub fn drop_all(&mut self) {
        if self.empty {
            return;
        }
        let n = self.n;
        for i in 0..n {
            for j in 0..n {
                self.m[i * n + j] = if i == j { Some(0) } else { None };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Đường đóng bao nhanh (ô hẹp, nhớ ma trận đã đóng) phải trùng TỪNG Ô với Floyd–Warshall cộng-có-kiểm-tràn, kể cả cận sát biên
    /// `i128`, chu trình âm, và lượt gặp lại.
    #[test]
    fn fast_closure_matches_checked_closure_cell_for_cell() {
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut rnd = |m: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % m
        };
        let huge = [
            (1i128 << 96) - 1,
            1 << 96,
            -(1 << 96),
            1 - (1 << 96),
            i128::MAX,
            i128::MIN,
            u64::MAX as i128,
        ];
        let (mut narrow, mut wide, mut negative) = (0u32, 0u32, 0u32);
        for round in 0..4000 {
            let n = 1 + rnd(7) as usize;
            let mut z = Zone::new(n);
            for k in 0..n * n {
                if rnd(2) == 0 {
                    z.m[k] = Some(if round % 3 == 0 && rnd(5) == 0 {
                        huge[rnd(huge.len() as u64) as usize]
                    } else if round % 2 == 0 {
                        rnd(20) as i128
                    } else {
                        rnd(20) as i128 - 4
                    });
                }
            }
            let mut want = z.clone();
            want.close_checked();
            let mut fast = z.clone();
            if fast.close_narrow() {
                narrow += 1;
                assert_eq!(fast, want, "close_narrow lệch: {z:?}");
            } else {
                wide += 1;
                assert_eq!(fast, z, "close_narrow từ chối mà đã sửa: {z:?}");
            }
            for _ in 0..2 {
                let mut got = z.clone();
                got.close();
                assert_eq!(got, want, "close lệch: {z:?}");
                // đóng lại kết quả (đường nhớ) cũng phải như Floyd–Warshall
                let mut again = got.clone();
                let mut want_again = want.clone();
                again.close();
                want_again.close_checked();
                assert_eq!(again, want_again, "đóng lại lệch: {z:?}");
            }
            if (0..n).any(|k| want.m[k * n + k].is_some_and(|v| v < 0)) {
                negative += 1;
            }
        }
        // quá 64 biến: đường hẹp từ chối, `close` vẫn đóng bao đúng
        let mut big = Zone::new(70);
        for i in 0..69 {
            big.m[i * 70 + i + 1] = Some(1);
        }
        let mut untouched = big.clone();
        assert!(!untouched.close_narrow() && untouched == big);
        big.close();
        assert_eq!(big.get(0, 69), Some(69));

        assert!(
            narrow > 500 && wide > 500 && negative > 100,
            "thiếu ca: {narrow} {wide} {negative}"
        );
    }

    #[test]
    fn closure_is_transitive_and_detects_emptiness() {
        let mut z = Zone::new(3);
        z.add_le(0, 1, -1); // x0 − x1 ≤ −1
        z.add_le(1, 2, -2); // x1 − x2 ≤ −2
        assert_eq!(z.get(0, 2), Some(-3));
        z.add_le(2, 0, 2); // x2 − x0 ≤ 2 ⇒ chu trình −3 + 2 < 0
        assert!(z.is_empty_set());
    }

    /// ORACLE (GÓI 12): `shift_upper` sound — với mọi nghiệm nguyên nhỏ thoả zone ngẫu nhiên (đã đóng bao) và mọi giá trị mới
    /// `x' ≤ x + c`, nghiệm mới thoả zone sau biến đổi; và zone sau biến đổi vẫn đóng bao (bằng zone đóng bao lại từ đầu).
    #[test]
    fn shift_upper_is_sound_on_all_small_valuations() {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut rnd = |m: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % m
        };
        let mut checked = 0u32;
        for _ in 0..400 {
            let n = 3;
            let mut z = Zone::new(n);
            for _ in 0..4 {
                let (i, j) = (rnd(3) as usize, rnd(3) as usize);
                if i != j {
                    z.add_le(i, j, rnd(7) as i128 - 3);
                }
            }
            if z.is_empty_set() {
                continue;
            }
            let x = rnd(3) as usize;
            let c = -(rnd(3) as i128);
            let mut z2 = z.clone();
            z2.shift_upper(x, c);
            let sat = |z: &Zone, v: &[i128]| {
                (0..n).all(|i| (0..n).all(|j| z.get(i, j).is_none_or(|b| v[i] - v[j] <= b)))
            };
            for a in -3i128..=3 {
                for b in -3i128..=3 {
                    for d in -3i128..=3 {
                        let v = [a, b, d];
                        if !sat(&z, &v) {
                            continue;
                        }
                        for nx in -8i128..=v[x] + c {
                            let mut w = v;
                            w[x] = nx;
                            assert!(
                                sat(&z2, &w),
                                "shift_upper unsound: {z:?} x={x} c={c} {v:?} -> {w:?}"
                            );
                            checked += 1;
                        }
                    }
                }
            }
            // bao đóng giữ nguyên: đóng lại từ đầu không làm chặt hơn
            let mut re = Zone::new(n);
            for i in 0..n {
                for j in 0..n {
                    if let Some(b) = z2.get(i, j) {
                        re.add_le(i, j, b);
                    }
                }
            }
            for i in 0..n {
                for j in 0..n {
                    assert_eq!(re.get(i, j), z2.get(i, j), "shift_upper làm mất bao đóng");
                }
            }
        }
        assert!(checked > 10_000, "quá ít nghiệm được kiểm: {checked}");
    }

    #[test]
    fn assignment_shift_and_forget() {
        let mut z = Zone::new(3);
        z.assign_copy(0, 1, 0); // x0 = x1
        assert_eq!(z.get(0, 1), Some(0));
        assert_eq!(z.get(1, 0), Some(0));
        z.shift(0, 1); // x0 = x1 + 1
        assert_eq!(z.get(0, 1), Some(1));
        assert_eq!(z.get(1, 0), Some(-1));
        z.forget(0);
        assert_eq!(z.get(0, 1), None);
    }

    #[test]
    fn join_widen_and_order() {
        let mut a = Zone::new(2);
        a.add_le(0, 1, -1);
        let mut b = Zone::new(2);
        b.add_le(0, 1, -3);
        let j = a.join(&b);
        assert_eq!(j.get(0, 1), Some(-1));
        assert!(b.leq(&j) && a.leq(&j));
        let w = b.widen(&a); // −1 lỏng hơn −3 ⇒ bỏ
        assert_eq!(w.get(0, 1), None);
        assert!(a.widen(&b).get(0, 1) == Some(-1));
    }

    #[test]
    fn overflow_drops_constraints_instead_of_wrapping() {
        let mut z = Zone::new(3);
        z.add_le(0, 1, i128::MAX);
        z.add_le(1, 2, i128::MAX);
        assert_eq!(z.get(0, 2), None); // MAX + MAX tràn ⇒ không ràng buộc
        z.shift(0, i128::MAX);
        z.shift(0, i128::MAX);
        assert_eq!(z.get(0, 1), None);
    }
}
