//! Thứ tự khởi tạo `■` (docs/spec/semantics.md §16): mỗi bước khởi tạo static khai báo SỚM NHẤT trong số các static đã đủ phụ thuộc.
//! Thứ tự khai báo: tên module, rồi vị trí trong tệp. Chỉ phụ thuộc quan hệ "cần", nên cạnh trực tiếp hay bao đóng bắc cầu cho cùng kết quả.
use gt_ast::NodeId;
use std::collections::{BTreeMap, BTreeSet};

/// `deps`: mọi static cần khởi tạo và các static mà nó cần; `key`: khoá `module::TÊN` của static.
///
/// # Errors
/// Các static của một vòng phụ thuộc, đường đi tới một phụ thuộc không có trong `deps`, hoặc static không có khoá.
pub fn static_init_order(
    deps: &BTreeMap<NodeId, BTreeSet<NodeId>>,
    key: impl Fn(NodeId) -> Option<String>,
) -> Result<Vec<NodeId>, Vec<NodeId>> {
    let mut rank: BTreeMap<NodeId, (String, NodeId)> = BTreeMap::new();
    for n in deps.keys() {
        let mut module = key(*n).ok_or_else(|| vec![*n])?;
        match module.rfind("::") {
            Some(i) => module.truncate(i),
            None => module.clear(),
        }
        rank.insert(*n, (module, *n));
    }
    let mut missing: BTreeMap<NodeId, usize> = deps.iter().map(|(n, d)| (*n, d.len())).collect();
    let mut users: BTreeMap<NodeId, Vec<NodeId>> = BTreeMap::new();
    for (n, ds) in deps {
        for d in ds {
            users.entry(*d).or_default().push(*n);
        }
    }
    let mut ready: BTreeSet<(String, NodeId)> = missing
        .iter()
        .filter(|(_, c)| **c == 0)
        .filter_map(|(n, _)| rank.remove(n))
        .collect();
    let mut order = Vec::new();
    while let Some((_, n)) = ready.pop_first() {
        missing.remove(&n);
        order.push(n);
        for u in users.get(&n).into_iter().flatten() {
            if let Some(c) = missing.get_mut(u) {
                *c -= 1;
                if *c == 0 {
                    ready.extend(rank.remove(u));
                }
            }
        }
    }
    let Some((&first, _)) = missing.first_key_value() else {
        return Ok(order);
    };
    // static còn lại luôn có một phụ thuộc chưa khởi tạo: đi theo tới khi gặp lại
    let mut path: Vec<NodeId> = Vec::new();
    let mut next = Some(first);
    while let Some(n) = next {
        if let Some(at) = path.iter().position(|x| *x == n) {
            return Err(path.split_off(at));
        }
        path.push(n);
        next = deps
            .get(&n)
            .and_then(|ds| ds.iter().find(|d| !order.contains(d)))
            .copied();
    }
    Err(path)
}
