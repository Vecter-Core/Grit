# Vướng mắc thư viện

**LIBT · 2026-12-26 · `8f3bef75`** (cây hiện tại, HEAD tại `origin/main30`). Các khối lỗi cũ bên dưới là lịch sử. Kết quả LIBT phân biệt mẫu gốc với cách gọi thay thế. Số sau lệnh là exit code. Tên tệp quan trọng vì D7. Dùng thư mục mới cho mỗi mẫu, chép các nguồn được ghi kèm vào cùng thư mục. Đường dẫn tương đối trong lệnh kiểm tính từ `/tmp/libt8`.

```sh
source /root/codex-tasks/env.sh
export CARGO_TARGET_DIR=/tmp/libt8/build
export PATH="$CARGO_TARGET_DIR/debug:$PATH" GRIT_RT_LIB="$CARGO_TARGET_DIR/release/libgt_rt.a"
flock /tmp/cargo.lock cargo build -p gt-driver -p rig --features llvm
flock /tmp/cargo.lock cargo build --release --manifest-path runtime/gt-rt/Cargo.toml
```

Cả hai lệnh dựng trả 0. Chạy từ gốc kho sau khi sửa thư viện và tách thư mục tạm theo tên test để hai luồng không xóa object của nhau.

```sh
flock /tmp/cargo.lock cargo test -p gt-driver --features llvm --test lib_all_packages --test lib_csv --test lib_strutil --test std_f64_fmt -- --test-threads=2
```

Exit 0, lần lượt 3/3, 2/2, 1/1 và 3/3. Test `libt_unicode_and_quoted_fields` chạy cả MIR và LLVM với module bits, CSV, TOML, chuyển UTF-8 và Unicode.

Thứ tự ảnh hưởng của phần còn phụ thuộc ngôn ngữ, từ cao xuống thấp (đường dẫn mã dưới đây tính từ `crates/`).

1. **Cao**. D7 có thể làm hỏng cả đồ thị khi thêm gói (LB-1, DOGF.5). Chứng minh dừng có thể chặn vòng lặp hợp lệ trong mã xử lý dữ liệu (DOGF.2, GLEX.2, LIBO, DOGG.2). Rust cho phép che tên cục bộ trong các ví dụ này và không yêu cầu chứng minh dừng cho `while`.
2. **Vừa**. Thiếu phép dựng char và ghi byte tùy ý ra stderr (LB-2, LB-3). Trả lát từ Text cục bộ cần thêm cấp phát để giữ Text (LB-5).
3. **Thấp**. Suy kiểu, mượn lại, edition và cú pháp chia có kiểm đều có cách viết ngắn hợp lệ (GLEX.3, LIBO, DOGG.1 và DOGG.4).

## LB-1 Tên gói mới có thể làm gói KHÁC (kể cả std) không biên dịch được nếu gói kia có tên cục bộ trùng

**LIBT · CÒN D7, ĐÃ HẾT với std + bits.** `gritc check bits` trên std gốc trả 1 E0205. Đổi biến trong `fmt_f64` thành `bits_`, `gritc check fixedbits` trả 0 với cùng bits.gt. Quy tắc vẫn ở `gt-resolve/src/walk.rs::check_shadow`, xem DOGF.5.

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

**LIBT · CÒN.** `gritc check scalar/main.gt` trả 1 E0301, `gritc check convert/main.gt` trả 1 E0201. Rust có `char::from_u32` loại surrogate và giá trị trên U+10FFFF. Grit kiểm ép kiểu tại `gt-types/src/check/expr.rs::cast`, phân giải đường dẫn ở `gt-resolve/src/walk.rs::resolve_path_inner`. `decode_at` chỉ trả số và độ dài.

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

**LIBT · CÒN.** `gritc check err/main.gt` trả 1 E0309. Rust có `Write::write_all` trên stderr. `gt-types/src/traits.rs::lookup_method` tra phương thức của kiểu nhận, prelude không khai báo bản này. Đường hạ ghi byte hiện có ở `gt-codegen-llvm/src/lower.rs` và `gt-glirgen/src/body.rs`. Chuyển UTF-8 không bảo toàn mọi dãy byte.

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

**LIBT · ĐÃ HẾT.** `gritc check view/main.gt` và `gritc check nested/main.gt` đều trả 0 cho hai mẫu nguyên văn. Không còn E0404 ở hai chiều đã nêu.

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

**LIBT · CÒN với mẫu gốc, ĐÃ HẾT nhu cầu trả lát.** `gritc check word/main.gt` trả 1 E0404. Thay bằng `a.alloc(t).as_str()`, `gritc check alloc/main.gt` trả 0. Dùng `strutil::from_utf8(a,b)` để nhận `Option<&'a str>`. Byte được sao chép và arena giữ thêm Text. Rust cũng không cho trả `String::as_str()` từ biến cục bộ, nhưng có `str::from_utf8` mượn trực tiếp đầu vào. Grit theo dõi khoản mượn tại `gt-borrowck/src/check.rs::report_conflict` và `check_return`.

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

**LIBT · CÒN với Vec.** `gritc check vec/main.gt` trả 1 E0702. Lưu độ dài trước vòng (`gritc check cache.gt`) hoặc đổi trường thành lát (`gritc check len.gt`) đều trả 0. Xem `gt-term/src/lib.rs::field_len_term` và `term`.

- **CÒN** theo edition. `gritc check try/main.gt` trả 1 E0101, thêm `--edition=2` trả 0. Rust cho truyền lỗi bằng `?` trên Result. Xem `gt-lexer/src/lexer.rs::lex_with_edition`.
- **CÒN** khi truyền tham chiếu khả biến. `gritc check ref/main.gt` trả 1 E0301, nay gợi ý đúng `&*x`. `gritc check reborrow.gt` trả 0. Rust tự ép `&mut T` sang `&T` tại đối số, xem `gt-types/src/check/call.rs::call` phía Grit.
- **CÒN** nếu thiếu std. `gritc check extend/main.gt` trả 1 E0309, nay gợi ý thêm std. `gritc check extended` với std trả 0. Rust có sẵn phương thức trên Vec, Grit cần nạp triển khai ở std (`gt-types/src/traits.rs::lookup_method`).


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

Từ FLEN (2026-12-25, ADR-M8-12), `x.d.len()` dùng thẳng được khi `d` là `&[T]`, `&str` hoặc mảng. Trường `Vec` như mẫu trên vẫn phải lưu ra biến: M7 chưa theo dõi độ dài `Vec`.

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

**LIBT · ĐÃ HẾT.** `gritc check step` và `gritc check moved` đều trả 0 với std, kể cả khi giảm trước lời gọi.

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

**LIBT · CÒN với biểu thức gốc, ĐÃ HẾT nhu cầu dùng fuel.** Vòng đã chuyển sang lib/toml. Trích ba tệp ứng dụng bằng `git show 470a5d10:apps/tomlq/src/<tệp>` (main, lex, decimal), thêm std và json hiện tại rồi áp dụng sed bên dưới. `gritc check old` trả 1 E0702. Với tomlq, std, json và toml của cây nền, áp dụng sed cho toml.gt, `gritc check current` cũng trả 1 E0702. Chẩn đoán báo vượt giới hạn theo dõi 24 biến tại `gt-term/src/lib.rs::check_termination`. Giữ nguyên thân, lưu `n ≔ b.len()` rồi dùng `i < n ↓ n-i` trả 0. Đã áp dụng vào `toml::read`. `python3 apps/check_app.py tomlq --gritc /tmp/libt8/build/debug/gritc` trả 0, khớp 638/638 ca.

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

**LIBT · ĐÃ HẾT.** `gritc check str` với std trả 0 khi dùng trực tiếp `s.len()-i`.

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

**LIBT · ĐÃ HẾT nhu cầu tìm byte.** `gritc check contains` trả 1 E0301 vì `contains` nhận lát con. `gritc check byte` với `contains_byte(97u8)` trả 0. Cả hai nạp std. Rust dùng `slice.contains(&97u8)`.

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

**LIBT · CÒN D7, ĐÃ HẾT lỗi mô tả.** `gritc check lists` trả 1 E0205, nay ghi rõ tên module suy từ lists.gt. Đổi tham số thành stack, cùng lệnh trả 0. Xem LB-1.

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

**LIBT · ĐÃ HẾT ở API ghi hàng và ghi có ngoặc.** `gritc build csv -o csv.exe` rồi `./csv.exe | od -An -tx1` trả 0, vẫn ra `0a 22 20 61 20 22 0a` với hàm ghi ô mặc định. Dùng `write_record_into` cho hàng một ô hoặc `write_quoted_field_into` mới để buộc bao nháy khi tự ghép hàng.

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

**LIBT · ĐÃ HẾT ở thư viện, CÒN lỗi cú pháp.** `gritc check div/main.gt` và bản thêm `--edition=2` cùng trả 1 E0101 (lần lượt do edition và thiếu biểu thức). `intmath::checked_div_i64` đã phân biệt Zero và Overflow, kiểm trong `libq_byte_search_checked_arithmetic_and_toml`. Rust dùng `i64::checked_div` trả None cho cả hai. Grit tách token ở `gt-lexer/src/lexer.rs`, phân tích toán hạng ở `gt-parser/src/exprs.rs::parse_primary`.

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

**LIBT · CÒN với tích.** `gritc check prod/main.gt` trả 1 E0701, nay gợi ý đặt tên cận. `gritc check min.gt` với `size ≔ n*n` trả 0. Xem `gt-term/src/lib.rs::inferred_candidates` và `bound_hint`. Tách cận không loại nguy cơ tràn u8.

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

**LIBT · ĐÃ HẾT.** `gritc check field/main.gt` trả 0 với `i < s.n`.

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

**LIBT · CÒN theo thiết kế.** `rig check` trong gói tối thiểu có src/main.gt trả 11 với chuỗi, không có mã E, trả 0 với số 2. Cargo nhận edition dạng chuỗi năm, Rig kiểm số trần tại `rig/src/project.rs`.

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

**LIBT · ĐÃ HẾT vòng quét cũ.** Gom std và apps/sheet/src, `gritc build sheet --profile=release-o2 -o sheet.exe`, `./sheet.exe two` đều trả 0 và hai giá trị là 1. `./sheet.exe chain >out`, `python3 apps/sheet/reference.py /tmp/libt8/chain >/tmp/libt8/ref.out` (từ gốc kho) và `cmp out ref.out` trả 0 trên 2.574 ô. Mã hiện tại dùng stack. Không có binary cũ trong phép đo này, CHƯA KIỂM lại thời gian cũ.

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

**LIBT · ĐÃ HẾT.** `gritc check item/main.gt` trả 0 với literal chuỗi rỗng nguyên văn.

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

**LIBT · ĐÃ HẾT cho tra cứu và kiểm chuẩn.** Với hai tệp chỉ chứa các byte mô tả bên dưới, `gritc check mix.gt` và `gritc check mark.gt` trả 1, lần lượt E1203 và E1204 kèm E0101 vì token đứng ngoài item. Gom std, gritlex và apps/glex/src, `gritc build glex --edition=2 --profile=release-o2 -o newlex` trả 0. `./newlex mix.gt` và `./newlex mark.gt` trả 0, in E1203 và E1204 ở 1:1. Đã thêm `is_xid_start`, `is_xid_continue`, `unicode_script`, `is_nfc`, `is_nfkc` trong gritlex. Đối chiếu XID_Start, XID_Continue và Script với ICU 74 trên 1.114.112 giá trị từ 0 tới 0x10FFFF (đòi None cho Script của surrogate), 0 sai khác. Đối chiếu hai phép kiểm chuẩn với unicodedata 15.0.0 trên 56.780 chuỗi, 0 sai khác. CHƯA KIỂM toàn bộ tổ hợp Unicode. Xem [dữ liệu và giới hạn](../lib/gritlex/README.md).

1. Thiếu API XID, script, NFC/NFKC trong các gói đã dùng. Chỉ với `xа` (chữ thứ hai U+0430)
đã phải biết script để trả E1203. `e` và U+0301 liền nhau phải trả E1204, nhưng không thể
cấm mọi dấu kết hợp. Gói gritlex mang theo bảng sinh từ ICU/Python và tra cứu bằng Grit.
Hai rủi ro là lệch phiên bản Unicode và kiểm NFC chưa đầy đủ cho chuỗi dấu phức tạp.

**LIBT · CÒN.** `gritc check walk/main.gt` trả 1 E0702. Chỉ thêm `⊲ result > i` vẫn trả 1 E0702. Giữ hậu điều kiện và dùng `j ≔ step(i); i ← j;`, `gritc check contract.gt` trả 0. Xem `gt-term/src/lib.rs::check_termination`.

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

**LIBT · CÒN.** `gritc check stack` với std trả 1 E0301, sau khi ghi `μv: Vec<Item>` trả 0. Rust cũng có thể đòi chú thích khi đọc trường trước khi xác định kiểu. Xem `gt-types/src/check/expr.rs::field`.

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

**LIBT · Đối chiếu GLEX.** `python3 apps/glex/compare.py /tmp/libt8/newlex /tmp/libt8/dump 1` và lệnh tương tự với 2 đều trả 0. Mỗi edition khớp 1.945 tệp và 2.000 đột biến. Dựng dump bằng rustc từ `crates/gt-lexer/examples/dump.rs` với thư viện debug của lần dựng này. CHƯA KIỂM lại tỷ lệ thời gian với Rust release.

Đo cả CLI trên 1.888 tệp ngày 2026-12-25 bằng `apps/glex/compare.py`, Grit release-o2,
Rust release, cùng máy, mỗi tệp một tiến trình. Edition 1 mất 5,078 s so với 3,349 s
(1,52 lần), edition 2 mất 5,992 s so với 3,280 s (1,83 lần). Mỗi edition đo một lượt,
gồm khởi động, đọc tệp và thu stdout. Chưa tách riêng chi phí lexer.
GLEX gom đầu ra vào Vec rồi gọi write_bytes một lần.

## DOGH 2026-12-26

1. Duyệt Vec chỉ đọc vẫn cần tách độ dài ra biến riêng. Mẫu độc lập
   dưới đây chạy `gritc check` trả E0701, exit 1. Thay điều kiện bằng
   `n ≔ v.len(); ⟳ i < n` thì exit 0. Gặp ở hai lượt sửa địa chỉ trong
   gvm. Rust cho viết trực tiếp `while i < v.len()` hoặc `for x in v`.

```gt
ƒ walk(v: &Vec<i64>) ! ∅ {
  μi ≔ 0usize;
  ⟳ i < v.len() { i ← i+1; }
}
ƒ main() ! ∅ { }
```

2. Tách lệnh và toán hạng theo khoảng trắng. Gvm phải tìm riêng tab và
   dấu cách bằng hai lần `find_byte_or_end`, lấy min rồi trim. Rust có
   `str::split_ascii_whitespace()`, với byte có thể dùng
   `b.split(u8::is_ascii_whitespace).filter(|s| !s.is_empty())`.
   Mẫu sau đặt cạnh std và strutil, `gritc check` trả E0309, exit 1.

```gt
ƒ words(b: &str) ! ∅ { b.split_ascii_whitespace(); }
ƒ main() ! ∅ { }
```

**WORDS 2026-12-26 · ĐÃ CÓ API thư viện cho chuỗi.** Gọi
`strutil::split_ascii_whitespace_into(&!out, s)` để nối các từ mượn từ
`s` vào Vec. Hàm có hiệu ứng `{mem}`, bỏ các phần rỗng và giữ VT trong từ.
Mẫu gọi phương thức ở trên vẫn ngoài phạm vi API này. Gvm đọc lát byte,
chỉ tách ở tab hoặc dấu cách và giữ phần còn lại để kiểm tra toán hạng.
Dùng trực tiếp hàm mới sẽ tách thêm ở FF và CR bên trong dòng.
