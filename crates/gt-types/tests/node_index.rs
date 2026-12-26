//! FB-QUAD-2: tra chữ ký theo NodeId của hàm tự do và thành viên impl không được duyệt cả bảng. Đếm số lần duyệt (không đo đồng hồ).
mod common;
use common::*;

#[test]
fn looking_up_a_function_or_impl_member_does_not_scan_the_tables_fb_quad_2() {
    let out = ok(
        "▢ S { a: u64 }\n⊐ S { ƒ m(&self) → u64 ! ∅ { self.a } }\n⊏ T { ƒ t(&self) → u64 ! ∅; }\n⊐ T for S { ƒ t(&self) → u64 ! ∅ { self.a } }\nƒ f() ! ∅ { }\nƒ g<V>(v: V) ! ∅ { }\n",
    );
    let nodes: Vec<_> = out
        .db
        .fns
        .values()
        .map(|(s, _)| s.node)
        .chain(
            out.db
                .impls
                .iter()
                .flat_map(|i| i.members.iter().map(|m| m.node)),
        )
        .collect();
    assert!(nodes.len() > 4);
    let before = gt_types::node_scans_for_test();
    for n in nodes {
        assert!(out.db.sig_by_node(n).is_some_and(|s| s.node == n));
        let _ = out.db.fn_params(n);
    }
    assert_eq!(gt_types::node_scans_for_test(), before);
}
