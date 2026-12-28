//! Gợi ý "ý bạn là …?" khi gõ sai tên. Gợi ý sai tệ hơn không gợi ý, nên chỉ nói khi có ĐÚNG MỘT tên rất gần.

/// Tên ngắn hơn mức này có quá nhiều "hàng xóm" để đoán.
const MIN_CHARS: usize = 3;
/// Trần độ dài: tên dài bất thường không đáng để so.
const MAX_CHARS: usize = 64;
/// Từ độ dài này cho phép sai hai chỗ.
const TWO_EDITS_FROM: usize = 8;

/// Khoảng cách sửa: thêm, bớt, thay một ký tự hoặc đảo hai ký tự kề nhau.
fn distance(a: &[char], b: &[char]) -> usize {
    // bỏ phần đầu và đuôi giống nhau: nhiều ứng viên chỉ khác nhau vài ký tự, khỏi tính cả bảng
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[head..], &b[head..]);
    let tail = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, b) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    let mut two_back: Vec<usize> = vec![0; b.len() + 1];
    let mut back: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            row[j] = (back[j] + 1).min(row[j - 1] + 1).min(back[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(two_back[j - 2] + 1);
            }
        }
        two_back = std::mem::replace(&mut back, row);
    }
    back[b.len()]
}

fn without_digits(s: &str) -> impl Iterator<Item = char> {
    s.chars().filter(|c| !c.is_ascii_digit())
}

/// Tên gần `typed` nhất trong `candidates`, nếu chỉ có một và đủ gần.
#[must_use]
pub fn similar_name<'a>(
    typed: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let t: Vec<char> = typed.chars().collect();
    if t.len() < MIN_CHARS || t.len() > MAX_CHARS {
        return None;
    }
    let limit = if t.len() >= TWO_EDITS_FROM { 2 } else { 1 };
    let upper = |s: &str| s.chars().next().is_some_and(char::is_uppercase);
    let mut best: Option<(usize, &'a str)> = None;
    let mut tie = false;
    for c in candidates {
        let n = c.chars().count();
        if c == typed || n.abs_diff(t.len()) > limit {
            continue;
        }
        // chữ hoa đầu phân biệt kiểu/biến thể với biến/hàm; `node1`/`node2` là hai thứ khác nhau
        if upper(c) != upper(typed) && !c.eq_ignore_ascii_case(typed) {
            continue;
        }
        if without_digits(c).eq(without_digits(typed)) {
            continue;
        }
        let d = distance(&t, &c.chars().collect::<Vec<_>>());
        if d > limit {
            continue;
        }
        match best {
            Some((bd, b)) if d == bd => tie |= b != c,
            Some((bd, _)) if d > bd => {}
            _ => {
                best = Some((d, c));
                tie = false;
            }
        }
    }
    best.filter(|_| !tie).map(|(_, c)| c)
}

/// Đuôi thông báo: `"; ý bạn là `x`?"`, hoặc rỗng.
#[must_use]
pub fn did_you_mean<'a>(typed: &str, candidates: impl IntoIterator<Item = &'a str>) -> String {
    similar_name(typed, candidates).map_or_else(String::new, |c| format!("; ý bạn là `{c}`?"))
}

#[cfg(test)]
mod tests {
    use super::similar_name;

    #[test]
    fn one_close_name_or_nothing() {
        assert_eq!(similar_name("vaule", ["value", "other"]), Some("value"));
        assert_eq!(
            similar_name("compute_tota", ["compute_total"]),
            Some("compute_total")
        );
        assert_eq!(similar_name("point", ["Point"]), Some("Point"));
        assert_eq!(similar_name("lef", ["left", "leg"]), None);
        assert_eq!(similar_name("value", ["vale", "vale"]), Some("vale"));
        assert_eq!(similar_name("ac", ["ab"]), None);
        assert_eq!(similar_name("node2", ["node1", "node"]), None);
        assert_eq!(similar_name("abcdef", ["abcxyf"]), None);
    }
}
