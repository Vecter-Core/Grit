# bigint

Khai báo `bigint = { path = "../bigint" }` trong mục `[dependencies]` của gói cùng cấp.

Nat lưu các chữ số cơ số 2³² trong Vec trên Arena, chữ số thấp trước. Số 0 dùng Vec rỗng. Mọi phép toán tạo kết quả mới, trừ decimal_into nối byte vào bộ đệm. Bộ nhớ tạm sống đến khi giải phóng Arena.

- `parse(&a, s)` nhận một hay nhiều chữ số ASCII, cho phép số 0 đứng trước. Err chứa vị trí byte sai từ 0, chuỗi rỗng báo 0. `decimal_into(&a, &!out, &x)` in dạng chuẩn.
- `from_u64(&a, n)` và `to_u64(&x)` chuyển đổi hai chiều. Giá trị vượt u64 trả None.
- `compare(&x, &y)` thuần, trả −1, 0 hoặc 1. `add`, `sub`, `mul`, `div_rem` nhận `(&a, &x, &y)`. Trừ âm hoặc chia cho 0 trả None. Division có hai trường quotient và remainder. Chia dài theo bit, mỗi bước trừ tối đa một lần.
- `pow(&a, &x, e)` và `mod_pow(&a, &x, e, &m)` bình phương liên tiếp với e kiểu u32. Quy ước 0⁰ = 1. Mô-đun 0 trả None. Số mũ lớn có thể làm hết bộ nhớ, nhất là khi không lấy dư.

Test Rust dùng Python 3 và đối chiếu từng dòng kết quả.

Ví dụ chạy bằng `rig test` trong thư mục gói.

```grit
ƒ main() ! {mem, div} {
  a ≔ Arena::new();
  x ≔ bigint::from_u64(&a, 3u64);
  y ≔ bigint::pow(&a, &x, 4u32);
  ⎇ bigint::to_u64(&y) ≠ Some(81u64) { core::abort("pow") } ⇝ { }
  ⌥ bigint::parse(&a, "12x") {
    Err(i) ↦ { ⎇ i ≠ 2usize { core::abort("pos") } ⇝ { } },
    Ok(_) ↦ core::abort("parse"),
  }
  ⌥ bigint::parse(&a, "") {
    Err(0usize) ↦ { },
    _ ↦ core::abort("empty"),
  }
  zero ≔ bigint::from_u64(&a, 0u64);
  one ≔ bigint::from_u64(&a, 1u64);
  ⌥ bigint::mod_pow(&a, &zero, 0u32, &one) {
    Some(v) ↦ {
      ⎇ bigint::to_u64(&v) ≠ Some(0u64) { core::abort("mod one") } ⇝ { }
    },
    None ↦ core::abort("mod"),
  }
  ⌥ bigint::parse(&a, "00018446744073709551615") {
    Ok(v) ↦ {
      ⎇ bigint::to_u64(&v) ≠ Some(18446744073709551615u64) { core::abort("max") } ⇝ { }
    },
    Err(_) ↦ core::abort("zeros"),
  }
}
```
