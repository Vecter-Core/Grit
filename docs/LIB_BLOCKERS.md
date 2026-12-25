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

```gt
▢ S<'a> { d:Vec<'a,u32> }
ƒ f<'a>(x:&S<'a>) ! ∅ {
 μi ≔ 0usize;
 ⟳ i < x.d.len() ↓ x.d.len() - i { i ← i + 1usize; }
}
```

> error[E0702]: biểu thức `↓` không thuộc dạng tuyến tính theo biến nguyên (và `xs.len()`) mà bộ kiểm hỗ trợ

Thông báo nhắc `xs.len()` nhưng chưa chỉ rõ trường lồng nhau. Trong `bigint::mul`, lưu `nx ≔ x.d.len();` trước vòng rồi dùng `⟳ i < nx ↓ nx - i`. Bản này qua `rig test`.

Từ FLEN (2026-12-25, ADR-M8-11), `x.d.len()` dùng thẳng được khi `d` là `&[T]`, `&str` hoặc mảng. Trường `Vec` như mẫu trên vẫn phải lưu ra biến: M7 chưa theo dõi độ dài `Vec`.

Hai lưu ý khi viết với edition mặc định của các gói này.

- E0101 với `ƒ f(x:Result<u32,usize>) → Result<u32,usize> ! ∅ { Ok(x?) }`. Thông báo cho biết `?` thuộc edition 2. Gói glob dùng `⌥` và trả sớm khi Err.
- E0301 với `ƒ read(x:&u32) → u32 ! ∅ { *x } ƒ f(x:&!u32) → u32 ! ∅ { read(x) }`. Dùng `read(&*x)` để mượn lại như trong bigint.

Khi kiểm riêng tệp nguồn, `ƒ f<'a>(v:&!Vec<'a,u32>,s:&[u32]) ! {mem} { v.extend_from_slice(s); }` báo E0309 «không có phương thức `extend_from_slice` cho kiểu này». `gritc check minvec.gt` trả 1, kiểm thư mục gồm cùng tệp và `lib/std/src/*.gt` trả 0. Phương thức do std cung cấp. Dùng `rig test` với phụ thuộc std để nạp đủ nguồn.

## DOGF 2026-12-25

Các mẫu dưới đây dùng `/tmp/gritc-lo6`. Với từng mẫu độc lập, tạo thư mục
mới bằng lệnh sau, lưu mẫu vào `$d/main.gt`, rồi chạy
`/tmp/gritc-lo6 check "$d"` (exit 1). Các khối text là đầu ra nguyên văn.

```sh
d=$(mktemp -d)
cp lib/std/src/*.gt "$d/"
```

### 1. E0702 ngay cả khi giảm bộ đếm bằng hằng

Gặp khi quét các token số và chuỗi trong `tomlq/src/decimal.gt`. Mẫu rút gọn
vẫn bị từ chối khi dùng Result và gán lại chỉ số.

```gt
ƒ step(i: usize) → Result<usize,usize> ! ∅ {
  Ok(i+1)
}
ƒ scan(b: &[u8]) → Result<usize,usize> ! ∅ {
  μi ≔ 0usize;
  μleft ≔ b.len();
  ⟳ left > 0usize ↓ left {
    left ← left-1;
    next ≔ ⌥ step(i) {
      Ok(x) ↦ x,
      Err(pos) ↦ { ⏎ Err(pos); }
    };
    i ← next;
  }
  Ok(i)
}
ƒ main() ! ∅ { r ≔ scan("a".as_bytes()); }
```


```text
error[E0702]: không chứng minh được biến thể `↓` luôn ≥ 0 và giảm ít nhất 1 qua mỗi vòng; bước giảm cần cận dưới ≥ 1 thấy được ở đây: hằng, `⊳ d > 0`, `⊲ result > 0` của hàm được gọi, hoặc nhánh `⎇ d > 0`
  --> main.gt:7:3
   |
 7 |   ⟳ left > 0usize ↓ left {
   |   ^^^^^^^^^^^^^^^^^^^^^^^^
 8 |     left ← left-1;
   | ^^^^^^^^^^^^^^^^^^
...
14 |   }
   | ^^^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 136 ghi chú; backend: interpreter (ghi chú ẩn; GRIT_NOTES=1 hoặc --json để xem)
```

Chuyển dòng `left ← left-1;` xuống ngay sau `i ← next;`, giữ nguyên
mọi thứ khác. Cùng lệnh check trả 0, 0 lỗi và 0 cảnh báo.
Nên giữ được quan hệ của biến không bị sửa qua lời gọi và các nhánh
trả sớm, hoặc chỉ ra điểm mất thông tin khi không chứng minh được.

### 2. E0702 trong vòng tách dòng dù find_byte_or_end có hậu điều kiện

Trong `tomlq/src/main.gt` chỉ cần đổi biến thể và bỏ bộ đếm phụ.
Đoạn chính của vòng bị từ chối như sau.

```gt
  ⟳ i < b.len() ↓ b.len()-i {
    row ← row+1;
    j ≔ b.find_byte_or_end(i,10u8);
    raw ≔ s.slice(i,j);
    line ≔ lex::strip(raw);
    col ≔ raw.len()-raw.trim_start().len()+1;
    i ← j+1;
    // Phần kiểm bảng và khóa giữ nguyên như trong main.gt.
  }
```

Tái hiện với đủ thân hàm (vòng chỉ còn tìm LF và tăng i thì check trả 0).

```sh
d=$(mktemp -d)
cp lib/std/src/*.gt lib/json/src/*.gt apps/tomlq/src/*.gt "$d/"
sed -i '/μfuel/d; /fuel ←/d; s/ ∧ fuel > 0usize ↓ fuel/ ↓ b.len()-i/' "$d/main.gt"
/tmp/gritc-lo6 check "$d"
```


```text
error[E0702]: không chứng minh được biến thể `↓` luôn ≥ 0 và giảm ít nhất 1 qua mỗi vòng; bước giảm cần cận dưới ≥ 1 thấy được ở đây: hằng, `⊳ d > 0`, `⊲ result > 0` của hàm được gọi, hoặc nhánh `⎇ d > 0`
   --> main.gt:107:3
    |
107 |   ⟳ i < b.len() ↓ b.len()-i {
    |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^
108 |     row ← row + 1;
    | ^^^^^^^^^^^^^^^^^^
...
136 |   }
    | ^^^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 200 ghi chú; backend: interpreter (ghi chú ẩn; GRIT_NOTES=1 hoặc --json để xem)
```

Cách vòng là dùng fuel khởi tạo bằng số byte vì mỗi dòng tiêu thụ ít nhất
một byte kể cả LF. Nên chỉ rõ nhánh nào mất cận dưới của j. Chưa xác
định cơ chế có giống mục 1 hay không.

### 3. E0702 khi xs là str

Thông báo có nhắc xs.len() nhưng không nói rõ kiểu nào dùng được.

```gt
ƒ scan(s: &str) ! ∅ {
  μi ≔ 0usize;
  ⟳ i < s.len() ↓ s.len()-i { i ← i+1; }
}
ƒ main() ! ∅ { scan("a"); }
```


```text
error[E0702]: biểu thức `↓` không thuộc dạng tuyến tính theo biến nguyên (và `xs.len()`) mà bộ kiểm hỗ trợ
 --> main.gt:3:19
  |
3 |   ⟳ i < s.len() ↓ s.len()-i { i ← i+1; }
  |                   ^^^^^^^^^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 136 ghi chú; backend: interpreter (ghi chú ẩn; GRIT_NOTES=1 hoặc --json để xem)
```

Trong `tomlq/src/main.gt`, hàm blocks lưu `n ≔ table.len();` trước vòng
rồi dùng `i < n ↓ n-i`. Nên hỗ trợ độ dài byte của str như của lát byte
hoặc gợi ý đặt biến cục bộ ngay trong chẩn đoán.

### 4. Lát byte không có contains như Vec

Gặp khi kiểm tra tập byte hợp lệ trong `tomlq/src/decimal.gt`.

```gt
ƒ main() ! ∅ { ok ≔ "abc".as_bytes().contains(97u8); }
```


```text
error[E0309]: không có phương thức `contains` cho kiểu này
 --> main.gt:1:38
  |
1 | ƒ main() ! ∅ { ok ≔ "abc".as_bytes().contains(97u8); }
  |                                      ^^^^^^^^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 0 ghi chú; backend: interpreter
```

Dùng `¬"abc".as_bytes().find_byte(0usize,97u8).is_none()`.
Nên có contains cho lát byte hoặc gợi ý find_byte.

### 5. E0205 khi tên tham số trùng tên tệp module

Gặp khi tách phần danh sách của mdhtml. Riêng mẫu này lưu vào
`$d/lists.gt` và ghi `ƒ main() ! ∅ {}` vào `$d/main.gt`.

```gt
◈ ƒ active(lists: usize) → bool ! ∅ { lists > 0usize }
```


```text
error[E0205]: tham số `lists` che khuất tên cấp module (item, nhập hoặc prelude) cùng tên (D7: cấm shadowing)
 --> lists.gt:1:12
  |
1 | ◈ ƒ active(lists: usize) → bool ! ∅ { lists > 0usize }
  | - bị che khuất ở đây
  |            ^^^^^ tên mới
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 0 ghi chú; backend: interpreter
```

Đổi tên tham số thành stack. Quy tắc D7 đã được nêu đúng, nhưng vị trí
khai báo cũ chỉ vào dòng đầu tệp, có thể là chú thích. Nên ghi rõ
tên module suy từ đường dẫn.

### 6. Một ô CSV rỗng duy nhất thành dòng trống

Trong minisql, Python csv.writer ghi hai nháy cho hàng một ô rỗng,
còn csv::write_field_into không biết độ rộng hàng. Trường có khoảng
trắng ở biên cũng khác cách bao nháy. Đây là khác biệt quy ước ghi.
Lưu mẫu vào main.gt trong thư mục mới có std và csv.

```gt
ƒ main() ! {io, mem} {
  out ≔ root_out();
  μa ≔ Arena::new();
  μv ≔ Vec::new(&a);
  csv::write_field_into(&!v, "".as_bytes(), 44u8);
  v.push_str("\n");
  csv::write_field_into(&!v, " a ".as_bytes(), 44u8);
  v.push_str("\n");
  out.write_bytes(v.as_slice());
}
```

```sh
d=$(mktemp -d)
cp lib/{std,csv}/src/*.gt "$d/"
# Lưu mẫu trên vào "$d/main.gt".
source /root/codex-tasks/env.sh
/tmp/gritc-lo6 build "$d" -o /tmp/dfwriter
/tmp/dfwriter | od -An -tx1
```

Đầu ra của lệnh cuối (exit 0).

```text
 0a 22 20 61 20 22 0a
```

Ứng dụng tự ghi hai nháy nếu hàng chỉ có một ô rỗng. Bản Python
bao nháy cả trường có khoảng trắng biên theo đặc tả đầu ra của
minisql. Nên có tùy chọn buộc bao nháy khi ghi từng trường và mô tả
riêng hàng một ô rỗng trong tài liệu CSV.

## DOGG 2026-12-25

### 1. sheet cần chia i64 có kiểm tra

Lưu vào `/tmp/div.gt`.

```gt
ƒ f() ! ∅ { 0/?0; }
```

~~~sh
/tmp/gritc-lo7 check /tmp/div.gt
~~~

Exit 1.

```text
error[E0101]: ký hiệu `?` thuộc edition 2; dùng `--edition=2` hoặc đặt `edition = 2` trong `rig.toml`
 --> div.gt:1:15
  |
1 | ƒ f() ! ∅ { 0/?0; }
  |               ^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 0 ghi chú; backend: interpreter
```

~~~sh
/tmp/gritc-lo7 check /tmp/div.gt --edition=2
~~~

Exit 1.

```text
error[E0101]: mong đợi biểu thức, gặp `?`
 --> div.gt:1:15
  |
1 | ƒ f() ! ∅ { 0/?0; }
  |               ^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 0 ghi chú; backend: interpreter
```

Sau +?, -?, *? tôi thử /?. Chuyển edition theo gợi ý vẫn lỗi cú pháp. sheet kiểm riêng mẫu số 0 và MIN / -1 trước khi chia. Nên có hàm checked_div_i64 trong std trả lỗi phân biệt hai trường hợp và chẩn đoán rõ khi viết /?.

### 2. graphq quét ma trận với cận tích

Lưu vào `/tmp/min.gt`.

```gt
ƒ f(n: u8) ! ∅ { μi ≔ 0u8; ⟳ i < n*n { i ← i+1; } }
```

~~~sh
/tmp/gritc-lo7 check /tmp/min.gt
~~~

Exit 1.

```text
error[E0701]: vòng lặp không có `↓` và không suy ra được biến thể từ điều kiện (cần một vế `a < b`, `a <= b`, `a > b` hoặc `a >= b` theo biến nguyên)
 --> min.gt:1:28
  |
1 | ƒ f(n: u8) ! ∅ { μi ≔ 0u8; ⟳ i < n*n { i ← i+1; } }
  |                            ^^^^^^^^^^^^^^^^^^^^^^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 2 ghi chú; backend: interpreter (ghi chú ẩn; GRIT_NOTES=1 hoặc --json để xem)
```

Đổi n*n thành n thì qua. Đặt size ≔ n*n trước vòng rồi dùng i < size cũng qua. Nên gợi ý đặt tên cận bất biến khi đã có phép so sánh trong điều kiện.

### 3. graphq quét hàng đợi với cận là trường

Lưu vào `/tmp/field.gt`.

```gt
▢ S { n: u8 }
ƒ f(s: S) ! ∅ { μi ≔ 0u8; ⟳ i < s.n { i ← i+1; } }
```

~~~sh
/tmp/gritc-lo7 check /tmp/field.gt
~~~

Exit 1.

```text
error[E0701]: vòng lặp không có `↓` và không suy ra được biến thể từ điều kiện (cần một vế `a < b`, `a <= b`, `a > b` hoặc `a >= b` theo biến nguyên)
 --> field.gt:2:27
  |
2 | ƒ f(s: S) ! ∅ { μi ≔ 0u8; ⟳ i < s.n { i ← i+1; } }
  |                           ^^^^^^^^^^^^^^^^^^^^^^
gritc: phán quyết red; 1 lỗi, 0 cảnh báo, 0 ghi chú; backend: interpreter
```

Đã rút bỏ trait, phương thức và cả mượn khả biến. graphq đọc self.n vào limit trước vòng. Nên suy ra biến thể cho trường bất biến hoặc chỉ ra trường gây vướng.

### 4. Rig yêu cầu edition dạng số

Lưu vào `/tmp/dogg-rig/rig.toml`.

```toml
[package]
name = "g"
edition = "2"
version = "0.1.0"
```

~~~sh
cd /tmp/dogg-rig && /root/codex-revx/target/debug/rig check
~~~

Exit 11.

```text
rig: /tmp/dogg-rig/rig.toml: dòng 3: `edition` phải là số nguyên dương trần (vd `edition = 1`), không phải chuỗi/bảng
```

Bỏ tên hoặc phiên bản sẽ gặp lỗi thiếu trường trước. Dùng edition = 2 theo ADR, rig check qua. Nên dùng đúng dạng số trong đề bài. apps/check_app.py trước đây bỏ qua khóa này khi gom nguồn, nên graphq gặp E0101 với cú pháp edition 2. Đã truyền edition của gói gốc cho gritc build.

### 5. sheet quét lại toàn bảng khi phụ thuộc ngược

Hai dòng là đủ để buộc cách duyệt cũ chạy lượt thứ hai. Bỏ một dòng thì hết phụ thuộc ngược.

```text
A1=B1
B1=1
```

Gọi bản release-o2 trước khi thay vòng quét là /tmp/doggchain.

~~~sh
printf 'A1=B1\nB1=1\n' >/tmp/two
/tmp/doggchain /tmp/two
~~~

Exit 0.

```text
A1 = 1
B1 = 1
```

Mỗi lượt cũ duyệt từ A1 tới Z99, thử tính lại mọi ô chưa giải. Với n ô nối tiếp theo chiều ngược, có n lượt. Để đo, dùng chuỗi trong cases.py, theo thứ tự A1, A2, …, Z99 khi dùng cả bảng.

~~~sh
python3 - <<'PY'
keys = [f'{c}{i}' for c in 'ABCDEFGHIJKLMNOPQRSTUVWXYZ' for i in range(1,100)]
open('/tmp/chain','w').write(''.join(f'{k}={v}+1\n' for k,v in zip(keys,keys[1:]+['0'])))
PY
/tmp/doggchain /tmp/chain >/tmp/old-values
python3 apps/sheet/reference.py /tmp/chain >/tmp/ref-values
cmp /tmp/old-values /tmp/ref-values
~~~

Cả hai tiến trình trả 0. Thời gian giây từng lượt đo bằng time.perf_counter quanh subprocess.run với capture_output, gồm khởi động. Dưới đây là mảng số đo in ra cho mỗi bên.

```text
[0.30813958507496864, 0.30509310006164014, 0.4267295290483162, 0.43098660197574645]
[0.06458242202643305, 0.06199472304433584, 0.05883033399004489, 0.06163961603306234]
```

Đây là chi phí thuật toán ứng dụng. Đã thay bằng DFS lặp trên ngăn xếp, chỉ tính lại ô khi phụ thuộc đầu tiên còn chờ đã xong. Trung vị 7 lượt sau một lượt làm nóng trên chuỗi 2.574 ô còn 16,904 ms (Grit) và 65,401 ms (Python). Nên giữ ca này khi thay thuật toán sắp tô-pô.

## LIBQ 2026-12-25

Khi lưu tiêu đề bảng TOML, `/tmp/gritc-lo7 check /tmp/lqmin.gt` trả 1,
E0404 tại literal Item, đòi 'a sống lâu hơn 'static. Dùng
`key: s.slice(0usize, 0usize)` để hai chuỗi cùng mượn nguồn.

```gt
▢ Item<'a> { section: &'a str, value: Option<&'a Vec<'a,u8>>, key: &'a str }
ƒ read<'a>(a: &'a Arena, s: &'a str) → Vec<'a, Item<'a>> ! {mem} {
  μseen ≔ Vec::new(a);
  seen.push(Item { section: s, key: "", value: None });
  seen
}
ƒ main() ! ∅ { }
```

## GLEX 2026-12-25

1. Thiếu API XID, script, NFC/NFKC trong các gói đã dùng. Chỉ với `xа` (chữ thứ hai U+0430)
đã phải biết script để trả E1203. `e` và U+0301 liền nhau phải trả E1204, nhưng không thể
cấm mọi dấu kết hợp. Gói gritlex mang theo bảng sinh từ ICU/Python và tra cứu bằng Grit.
Hai rủi ro là lệch phiên bản Unicode và kiểm NFC chưa đầy đủ cho chuỗi dấu phức tạp.

2. Đi theo con trỏ byte do hàm trả về. Mẫu rút gọn dưới đây chạy
`/tmp/gritc-lo7 check /tmp/gxmini.gt` trả E0702, exit 1. Trình kiểm tra không suy ra
bước tăng qua lời gọi. Trong bộ quét dùng vòng với điều kiện thoát tường minh và hiệu ứng div.

```gt
ƒ step(i: usize) → usize ! ∅ { i + 1 }
ƒ walk(n: usize) ! {div} {
  μi ≔ 0usize;
  ⟳ i < n ↓ n-i { i ← step(i); }
}
```

3. Kiểu phần tử của ngăn xếp phải có trước lần đọc trường. Mẫu sau đặt cùng std,
`gritc check` trả E0301 tại `v[0].x`, exit 1. Thay `μv` bằng `μv: Vec<Item>` thì exit 0.

```gt
▢ Item { x: usize }
⊐ Copy for Item { }
ƒ main() ! {mem} {
  a ≔ Arena::new();
  μv ≔ Vec::new(&a);
  ⎇ ¬v.is_empty() { x ≔ v[0].x; } ⇝ { }
  v.push(Item { x: 1usize });
}
```

Đo cả CLI trên 1.888 tệp ngày 2026-12-25 bằng `apps/glex/compare.py`, Grit release-o2,
Rust release, cùng máy, mỗi tệp một tiến trình. Edition 1 mất 5,078 s so với 3,349 s
(1,52 lần), edition 2 mất 5,992 s so với 3,280 s (1,83 lần). Mỗi edition đo một lượt,
gồm khởi động, đọc tệp và thu stdout. Chưa tách riêng chi phí lexer.
GLEX gom đầu ra vào Vec rồi gọi write_bytes một lần.
