//! Bộ gom chẩn đoán: thứ tự xác định, bỏ trùng, giới hạn số lượng (D19), phán quyết (D17).
use crate::code::Level;
use crate::diag::Diagnostic;

/// Bộ gom. `limit` = số chẩn đoán thường tối đa giữ lại (ICE luôn được giữ).
#[derive(Debug)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
    limit: usize,
    /// Số chẩn đoán đã bị cắt ở bộ gom con (giữ nguyên khi gộp, V3-01).
    carried_truncated: usize,
}

/// Kết quả cuối: đã sắp xếp, đã bỏ trùng, đã cắt theo giới hạn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub diagnostics: Vec<Diagnostic>,
    /// Số chẩn đoán bị cắt do giới hạn.
    pub truncated: usize,
}

impl Diagnostics {
    #[must_use]
    pub fn new(limit: usize) -> Diagnostics {
        Diagnostics {
            items: Vec::new(),
            limit,
            carried_truncated: 0,
        }
    }

    /// Cộng số chẩn đoán đã bị cắt ở bộ gom con (không được mất khi gộp báo cáo).
    pub fn add_truncated(&mut self, n: usize) {
        self.carried_truncated += n;
    }

    pub fn push(&mut self, d: Diagnostic) {
        self.items.push(d);
    }

    /// Sắp theo (tệp, vị trí, mã, thông điệp), bỏ bản trùng hệt, cắt theo giới hạn theo mức ưu tiên
    /// ICE > Error > Warn > Note (không bao giờ cắt ICE; Error chỉ bị cắt sau khi hết chỗ cho ICE+Error).
    #[must_use]
    /// Chẩn đoán đã gom TỚI LÚC NÀY (chưa sắp, chưa bỏ trùng): để báo tiến độ giữa chừng, không dùng làm kết quả cuối.
    #[must_use]
    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    pub fn finish(self) -> Report {
        let mut v = self.items;
        v.sort_by(|a, b| {
            (
                &a.file,
                a.span.start,
                a.span.end,
                a.code.as_str(),
                &a.message,
            )
                .cmp(&(
                    &b.file,
                    b.span.start,
                    b.span.end,
                    b.code.as_str(),
                    &b.message,
                ))
        });
        v.dedup();
        let total = v.len();
        // V3-01: cắt theo MỨC ƯU TIÊN (ICE > Error > Warn > Note), không theo vị trí; nhờ đó
        // chẩn đoán nặng hơn không bao giờ bị chẩn đoán nhẹ hơn đẩy ra ngoài giới hạn.
        let rank = |d: &Diagnostic| -> u8 {
            if d.code.is_ice() {
                0
            } else {
                match d.level {
                    Level::Error => 1,
                    Level::Warn => 2,
                    Level::Note => 3,
                }
            }
        };
        let mut keep = vec![false; total];
        let mut normal = 0usize;
        for r in 0..=3u8 {
            for (i, d) in v.iter().enumerate() {
                if rank(d) != r {
                    continue;
                }
                if r == 0 || normal < self.limit {
                    if r != 0 {
                        normal += 1;
                    }
                    keep[i] = true;
                }
            }
        }
        let kept: Vec<Diagnostic> = v
            .into_iter()
            .zip(keep)
            .filter_map(|(d, k)| k.then_some(d))
            .collect();
        let truncated = total - kept.len() + self.carried_truncated;
        Report {
            diagnostics: kept,
            truncated,
        }
    }
}

impl Report {
    fn count(&self, level: Level) -> usize {
        self.diagnostics.iter().filter(|d| d.level == level).count()
    }

    #[must_use]
    pub fn errors(&self) -> usize {
        self.count(Level::Error)
    }

    #[must_use]
    pub fn warnings(&self) -> usize {
        self.count(Level::Warn)
    }

    #[must_use]
    pub fn notes(&self) -> usize {
        self.count(Level::Note)
    }

    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.errors() > 0
    }

    /// D17: 0 = qua (có thể kèm VÀNG), 1 = có ĐỎ, 2 = ICE. `deny_yellow` nâng VÀNG thành ĐỎ.
    #[must_use]
    pub fn exit_code(&self, deny_yellow: bool) -> i32 {
        if self.diagnostics.iter().any(|d| d.code.is_ice()) {
            2
        } else if self.errors() > 0 || (deny_yellow && self.warnings() > 0) {
            1
        } else {
            0
        }
    }
}
