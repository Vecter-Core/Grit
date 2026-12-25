# glob

Khai báo `glob = { path = "../glob" }` trong mục `[dependencies]` của gói cùng cấp.

Hàm thuần `matches(pattern, name)` so toàn tên, phân biệt hoa thường. Dấu * khớp từ 0 điểm mã, ? khớp một điểm mã. Lớp [a-z] gồm cả hai đầu, [!a-z] lấy phần bù. Dấu gạch chéo ngược thoát điểm mã tiếp theo cả trong lớp. Dấu / là ký tự thường.

Err chứa vị trí byte từ 0 của dấu thoát cuối, dấu [ mở lớp rỗng hoặc chưa đóng, hay dấu - của khoảng đảo. Kiểm toàn mẫu trước khi so. Khi thất bại chỉ thử tăng phần khớp của sao cuối, tối đa O((1 + số byte tên) × (1 + số byte mẫu)) thời gian và O(1) bộ nhớ phụ.

Ví dụ chạy bằng `rig test` trong thư mục gói.

```grit
ƒ main() ! {div} {
  ⌥ glob::matches("*a*a*a*b", "aaaaab") {
    Ok(true) ↦ { },
    _ ↦ core::abort("star"),
  }
  ⌥ glob::matches("[!a-z]?", "đ🙂") {
    Ok(true) ↦ { },
    _ ↦ core::abort("utf8"),
  }
  ⌥ glob::matches("x[z-a]", "") {
    Err(3usize) ↦ { },
    _ ↦ core::abort("pos"),
  }
  ⌥ glob::matches("a\\", "a") {
    Err(1usize) ↦ { },
    _ ↦ core::abort("escape"),
  }
  ⌥ glob::matches("[]", "a") {
    Err(0usize) ↦ { },
    _ ↦ core::abort("empty"),
  }
  ⌥ glob::matches("é[!", "x") {
    Err(2usize) ↦ { },
    _ ↦ core::abort("class"),
  }
  ⌥ glob::matches("*a*a*a*b", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa") {
    Ok(false) ↦ { },
    _ ↦ core::abort("miss"),
  }
}
```
