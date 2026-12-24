# Vướng mắc thư viện

## LB-1 Tên gói mới có thể làm gói KHÁC (kể cả std) không biên dịch được nếu gói kia có tên cục bộ trùng

- Ngày 2026-12-19, commit nền f5f04345.
- Muốn nạp gói bits cùng std. Tái hiện từ gốc kho trong thư mục mới, exit 1.

```sh
mkdir /tmp/lb1bits
cp lib/std/src/*.gt /tmp/lb1bits
echo 'ƒ one() → u64 ! ∅ { 1u64 }' >/tmp/lb1bits/bits.gt
target/debug/gritc check /tmp/lb1bits
```

```text
error[E0205]: biến `bits` che khuất tên cấp module (item, nhập hoặc prelude) cùng tên (D7: cấm shadowing)
   --> std.gt:736:3
```

- D7 (LANGUAGE_REFERENCE §18.4) thấy tên module-tệp toàn đồ thị. Thêm gói làm đổi API ngầm của mọi gói khác. Tác giả phải tránh tên cục bộ trùng tên gói đã biết.
- Cách vòng theo đặc tả là đổi tên thành bitops. Kiểm tra cùng toàn bộ thư viện trong lib_bitops.
- Đề xuất chỉ cho thấy module-tệp của gói ngoài qua đường dẫn hoặc giới hạn E0205 ở gói hiện tại và các gói nhập trực tiếp.
- Phân loại GIỚI HẠN ĐÃ BIẾT (thiết kế D7).

## LB-2 strutil::char_at — thiếu phép chuyển mã điểm sang char
- Ngày 2026-12-19, commit nền 63e23f9d.
- Muốn trả Option<char> từ mã điểm hợp lệ của decode_at.
- Tái hiện bằng `target/debug/gritc check /tmp/scalar.gt` (exit 1)
```gt
ƒ scalar(x: u32) → char ! ∅ { x as char }
```
```text
error[E0301]: không thể ép kiểu `u32` sang `char` bằng `as`
```
- LANGUAGE_REFERENCE mục ép kiểu cấm chiều này. STD_REFERENCE không có hàm dựng char từ mã điểm.
- Thử `target/debug/gritc check /tmp/convert.gt` (exit 1)
```gt
ƒ scalar(x: u32) → Option<char> ! ∅ { char::from_u32(x) }
```
```text
error[E0201]: tên `char` chưa được định nghĩa
```
- Đề xuất bổ sung phép chuyển u32 sang Option<char> kiểm miền Unicode scalar.
- Phân loại THIẾU TÍNH NĂNG.

## LB-3 Cap<ErrOut> không có write_bytes
- Ngày 2026-12-24, commit nền 2499cbaf. Gặp khi viết apps/logstat (`--fingerprint` ghi một dòng dựng trong Vec ra stderr).
- `Cap<Out>` có `write_bytes`, `Cap<ErrOut>` chỉ có `write_u64` và `write_str` (lib/core/prelude.gt).
```gt
ƒ main() ! {io} { e ≔ root_err(); e.write_bytes("x".as_bytes()); }
```
```text
error[E0309]: không có phương thức `write_bytes` cho kiểu này
```
- Cách vòng: `Text::from_utf8` rồi `write_str` (cần Arena, và byte không phải UTF-8 thì không ghi được).
- Đề xuất thêm `write_bytes` cho `Cap<ErrOut>` (cần hạ xuống ở hai backend và hợp đồng TCB). Phân loại THIẾU TÍNH NĂNG.

## LB-4 Không suy `'a: 'g` từ `&'g G<'a>`
- Ngày 2026-12-24, commit nền 2499cbaf. Muốn trả lát mượn từ Vec nằm trong struct đang được mượn. Rust nhận bản tương đương.
```gt
▢ G<'a> { v: Vec<'a, u8> }
ƒ view<'a, 'g>(g: &'g G<'a>) → &'g [u8] ! ∅ { g.v.as_slice() }
```
```text
error[E0404]: tham chiếu có region 'a bị dùng ở nơi cần 'g: chữ ký không hứa 'a sống lâu hơn 'g
```
- Cùng gốc: `Vec<'a, Item<'g>>` làm trường của `Out<'a, 'g>` bị E0404 theo cả hai chiều. Tái hiện:
```gt
▢ Item<'g> { key: &'g [u8] }
⊐ <'g> Copy for Item<'g> { }
▢ Out<'a, 'g> { items: Vec<'a, Item<'g>> }
ƒ build<'a, 'g>(a: &'a Arena, k: &'g [u8]) → Out<'a, 'g> ! {mem} {
  μitems ≔ Vec::new(a);
  items.push(Item { key: k });
  Out { items: items }
}
```
- Cách vòng: nơi gọi lấy `as_slice()` một lần, truyền các lát chung một vùng đời (`logload::View<'t>`), và dùng một vùng đời `'a` cho cả arena lẫn dữ liệu.
- Phân loại TỪ CHỐI OAN hoặc giới hạn thiết kế (chủ dự án phân loại), mức "có cách né". Fail-closed.

## LB-5 Không lấy được `&'a str` từ byte qua Text
- Ngày 2026-12-24, commit nền 2499cbaf.
```gt
ƒ word<'a>(a: &'a Arena, b: &[u8]) → &'a str ! {mem} {
  ⌥ Text::from_utf8(a, b) { Some(t) ↦ t.as_str(), None ↦ "?" }
}
```
```text
error[E0404]: `t` không sống đủ lâu
```
- `as_str` buộc kết quả vào `&self` của Text cục bộ dù byte nằm trong arena `'a`. Hệ quả: hàm strutil nhận `&str` khó dùng với dữ liệu đọc vào dạng byte.
- Cách vòng: dùng `t.as_str()` ngay trong nhánh, hoặc thêm bản nhận byte (`strutil::byte_char_count`, `pad_left_bytes_into`, `pad_right_bytes_into`).
- Đề xuất: `Text::into_str(self) → &'a str`. Phân loại THIẾU TÍNH NĂNG.

## LIBO 2026-12-24 — độ dài của trường trong biểu thức giảm

`gritc check minlibo.gt` trả 1 với mẫu sau.

```grit
▢ S<'a> { d:Vec<'a,u32> }
ƒ f<'a>(x:&S<'a>) ! ∅ {
 μi ≔ 0usize;
 ⟳ i < x.d.len() ↓ x.d.len() - i { i ← i + 1usize; }
}
```

> error[E0702]: biểu thức `↓` không thuộc dạng tuyến tính theo biến nguyên (và `xs.len()`) mà bộ kiểm hỗ trợ

Thông báo nhắc `xs.len()` nhưng chưa chỉ rõ trường lồng nhau. Trong `bigint::mul`, lưu `nx ≔ x.d.len();` trước vòng rồi dùng `⟳ i < nx ↓ nx - i`. Bản này qua `rig test`.

Hai lưu ý khi viết với edition mặc định của các gói này.

- E0101 với `ƒ f(x:Result<u32,usize>) → Result<u32,usize> ! ∅ { Ok(x?) }`. Thông báo cho biết `?` thuộc edition 2. Gói glob dùng `⌥` và trả sớm khi Err.
- E0301 với `ƒ read(x:&u32) → u32 ! ∅ { *x } ƒ f(x:&!u32) → u32 ! ∅ { read(x) }`. Dùng `read(&*x)` để mượn lại như trong bigint.

Khi kiểm riêng tệp nguồn, `ƒ f<'a>(v:&!Vec<'a,u32>,s:&[u32]) ! {mem} { v.extend_from_slice(s); }` báo E0309 «không có phương thức `extend_from_slice` cho kiểu này». `gritc check minvec.gt` trả 1, kiểm thư mục gồm cùng tệp và `lib/std/src/*.gt` trả 0. Phương thức do std cung cấp. Dùng `rig test` với phụ thuộc std để nạp đủ nguồn.
