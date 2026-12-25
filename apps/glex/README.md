# GLEX

Chạy `glex file.gt [2]`. Mặc định edition 1. Đối số `2` bật `?` và `|` đứng riêng.
Đầu ra là dòng token như `tests/lexer/*.tokens`, bỏ EOF và trivia. Nếu có lỗi,
chỉ in lỗi đầu dạng `E0101 1 3` (dòng, cột đếm điểm mã từ 1). Thoát 2 khi thiếu tệp hoặc lỗi mở tệp.
Theo semantics §19, gặp `/*` hay `*/` báo E0101 kể cả khi có cặp lồng nhau.
UTF-8 hỏng được kiểm trước khi tách, báo E0101 tại đầu dãy byte hỏng.
Đó là quy ước của hai CLI vì API Rust nhận chuỗi UTF-8 hợp lệ.

Từ gốc kho, dựng hai chương trình rồi chạy

```sh
python3 apps/check_app.py glex --gritc /tmp/gritc-lo7
source /root/codex-tasks/env.sh
CARGO_TARGET_DIR=/tmp/glexcargo flock /tmp/cargo.lock cargo build --release -p gt-lexer --example dump
python3 apps/glex/compare.py /tmp/glex /tmp/glexcargo/release/examples/dump 1
python3 apps/glex/compare.py /tmp/glex /tmp/glexcargo/release/examples/dump 2
```

`reference.py` đọc tệp vàng và các kỳ vọng cố định. `compare.py` đối chiếu trực tiếp
hai CLI trên tệp thật và 2.000 biến dạng với seed 20261225. Thời gian đo gồm khởi động,
mở tệp và lấy stdout, mỗi tệp một tiến trình. Chỉ đo tệp thật.
Bảng Unicode được đưa vào mã nguồn, người dùng không cần ICU hay Python để chạy.
Để sinh lại dùng `python3 lib/gritlex/unicode_tables.py` với ICU 74 và Python 3.12.
Bảng này có thể khác phiên bản Unicode của các crate Rust. Kiểm NFC dùng cặp ghép và thứ tự
dấu kết hợp, chưa bao quát mọi trường hợp cần phân rã ký tự đã ghép.
