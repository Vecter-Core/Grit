//! Khối lồng nhau ở vị trí đuôi từng được in HAI lần mỗi tầng (thử một dòng rồi in lại): 30 tầng `⎇` là `gritc fmt` chạy không dừng.

/// Chạy trong luồng riêng có hạn giờ, để bản hỏng báo đỏ chứ không treo cả bộ test.
fn formats_in_time(source: String) -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let out = gt_fmt::format_with_edition("main.gt", &source, 2);
        let _ = tx.send(out.map_err(|e| format!("{e:?}")));
    });
    rx.recv_timeout(std::time::Duration::from_secs(20))
        .expect("gt-fmt không xong trong 20 s")
        .expect("định dạng được")
}

#[test]
fn nested_blocks_in_tail_position_format_in_linear_time() {
    for (open, close) in [
        ("⎇ x > 0u64 { ", "} "),
        ("⟳ i in 0u64..1u64 { ", "} "),
        ("{ ", "} "),
    ] {
        let source = format!(
            "ƒ main() ! ∅ {{ x ≔ 1u64; μs ≔ 0u64; {}s ← s +% 1u64; {}}}\n",
            open.repeat(60),
            close.repeat(60)
        );
        let once = formats_in_time(source);
        assert_eq!(formats_in_time(once.clone()), once, "không ổn định: {open}");
    }
}
