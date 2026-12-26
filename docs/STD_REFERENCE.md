# STD_REFERENCE — tham chiếu thư viện chuẩn (SINH TỰ ĐỘNG)

> Tệp này được SINH bởi `python3 tools/gen_docs.py` từ `lib/core/prelude.gt` và `lib/std/src/std.gt`; test `std_reference_matches_generator` khoá từng byte.
> KHÔNG sửa tay: sửa nguồn (chữ ký, chú thích `//` ngay trên mục) hoặc bảng điều kiện abort trong `tools/gen_docs.py`, rồi sinh lại.

## Cách đọc
- Chữ ký: `ƒ tên(tham số) → kiểu trả về ! hiệu-ứng [⊳ tiền-điều-kiện]`. Hiệu ứng `∅` = thuần; `{io}` = I/O (cần capability); `{mem}` = cấp phát Arena; `{div}` = có thể không dừng/thoát.
- **abort**: cách chương trình dừng KHẨN CẤP (mã thoát 70) khi vi phạm — `overflow` (số học tràn), `bounds` (chỉ số/lát ngoài biên), `precondition` (`⊳` bị vi phạm), `slice_range`, `io_error`, `arg_out_of_range`, `fuel_exhausted`, `cast_lossy`. "không" = hàm toàn phần.
- `{detach}` và `{poly}` là hiệu ứng NỘI BỘ của prelude: mã người dùng viết vào chữ ký bị E1002. Hàm gọi `spawn` chỉ khai hiệu ứng của worker truyền vào (vd `{lock(L)}`, `{io}`); gọi `Mutex::with` khai `lock(L)` và hiệu ứng của hàm truyền vào.
- Hàm **prelude** có sẵn không cần nhập. Hàm của gói **`std`** là gói Rig `lib/std`: `rig new` tự thêm; tên tự do phải gọi `std::tên` (`std::HashMap::new`, `std::fmt_u64`); phương thức trên kiểu có sẵn (`Vec`, `[u8]`, `str`, `Option`, …) dùng được ngay khi gói std có trong đồ thị.
- Mọi tham chiếu đến `Arena`: `Vec<'a, T>`/`Text<'a>` giữ `&'a Arena` CHIA SẺ; phần tử `Vec` phải không cần drop (`Copy`): E0318.
- Mã lỗi giải thích ở `docs/errors/` và `docs/spec/error_codes.md`.

## Prelude (lib/core/prelude.gt)

### Kiểu

- `⊔ Option<T> { None, Some(T) }`
- `⊔ Result<T, E> { Ok(T), Err(E) }`
- `▢ Range<T> { start: T, end: T }`
- `▢ RangeInclusive<T> { start: T, end: T }`
- `⊏ Copy { }`
- `⊏ Eq { }`
- `⊏ Send { }`
- `⊏ Sync { }`
- `⊔ AtomicOrdering { Relaxed, Acquire, Release, AcqRel, SeqCst }`
- `⊔ Ordering { Less, Equal, Greater }` — Kết quả so sánh ba chiều (ADR-032, Q71): enum thay cho số để không có giá trị không hợp lệ. Enum nguyên tử là `AtomicOrdering`.
- `⊏ Ord { ƒ cmp(&self, o: &Self) → Ordering ! ∅; }` — Thứ tự toàn phần do NGƯỜI DÙNG cài (`⊐ Ord for X`); lib/core không cài sẵn cho kiểu nào (thân prelude không có MIR). `a < b` (`>`, `≤`, `≥`) trên kiểu có `Ord` = `Ord::cmp(&a, &b)` so với `Less`/`Greater` (M5 khai triển; Kiểm kê GĐ1).
- `⊏ AtomicInt { }`
- `▢ Atomic<T: AtomicInt> { v: T }`
- `▢ Mutex<T, L> { v: T }`
- `▢ Cell<T> { v: T }`
- `⊏ Drop { ƒ drop(&!self) ! ∅; }`
- `▢ Buf { n: i32 }`
- `▢ Guard { ◈ inner: Buf, ◈ n: i32 }`
- `▢ Secret<T> { v: T }` — Secret<T> (D13; ADR-P2-03): `new` bọc dữ liệu (không lộ gì); `declassify` mở (S201). Cần drop: glue XOÁ toàn bộ byte khi chết; chỗ nguồn bị xoá sau mỗi move (gritrt_secret_wipe, TCB). Vec/Arena không bao giờ xoá ⇒ không chứa được Secret (E0318). `Secret<T>` chỉ nhận `T` xoá hết được (B6 §30).
- `▢ Cap<T> { v: T }`
- `▢ Fs { x: i32 }`
- `▢ Net { x: i32 }`
- `▢ Env { x: i32 }`
- `▢ Clock { x: i32 }`
- `▢ Alloc { x: i32 }`
- `▢ Out { x: i32 }`
- `▢ In { x: i32 }` — stdin (Seed 1.0 G5): capability đọc đầu vào chuẩn; `Cap<In>::read_all` đọc NGUYÊN stdin tới EOF (lỗi ⇒ `Err`)
- `▢ ErrOut { x: i32 }` — stderr riêng. Tên `ErrOut` (không phải `Err`) vì `Err` là biến thể của `Result` và sẽ bị che/che khuất (xem DOGFOOD #11).
- `▢ Host { x: i32 }`
- `▢ Arena { x: i32 }`
- `▢ Owned<T> { ptr: *μ T }`
- `▢ Vec<'a, T> { arena: &'a Arena, ptr: *μ T, len: usize, cap: usize }`
- `▢ File { x: i32 }`
- `⊔ IoError { NotFound, Denied, Invalid, Other }`
- `▢ Text<'a> { bytes: Vec<'a, u8> }`

### Hàm tự do

- `ƒ spawn<A: Send>(f: ƒ(A) ! {detach}, a: A) ! {detach}`
  - hiệu ứng: `{detach}`; abort: nếu không tạo được luồng; không có `join`; đối số phải `Send` (E0501)
- `ƒ mk_buf() → Buf ! ∅`
  - hiệu ứng: `∅`; abort: (chỉ cho test)
- `ƒ mk_guard() → Guard ! ∅`
  - hiệu ứng: `∅`; abort: (chỉ cho test)
- `ƒ shl(x: u32, n: u32) → u32 ! ∅ ⊳ n < 32`
  - hiệu ứng: `∅`; abort: `⊳ n < 32`: vi phạm ⇒ E0901 lúc biên dịch hoặc abort `precondition` lúc chạy
- `ƒ shr(x: u32, n: u32) → u32 ! ∅ ⊳ n < 32`
  - hiệu ứng: `∅`; abort: `⊳ n < 32`: vi phạm ⇒ E0901 lúc biên dịch hoặc abort `precondition` lúc chạy
- `ƒ band(a: u32, b: u32) → u32 ! ∅` — phép bit trên u32 (Q9: là HÀM của lib/core, không phải toán tử): AND/OR/XOR/NOT, xoay phải/trái; xoay và dịch đòi n < 32 (⊳)
  - hiệu ứng: `∅`; abort: không
- `ƒ bor(a: u32, b: u32) → u32 ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ bxor(a: u32, b: u32) → u32 ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ bnot(a: u32) → u32 ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ rotr(x: u32, n: u32) → u32 ! ∅ ⊳ n < 32`
  - hiệu ứng: `∅`; abort: `⊳ n < 32`: vi phạm ⇒ E0901 lúc biên dịch hoặc abort `precondition` lúc chạy
- `ƒ rotl(x: u32, n: u32) → u32 ! ∅ ⊳ n < 32`
  - hiệu ứng: `∅`; abort: `⊳ n < 32`: vi phạm ⇒ E0901 lúc biên dịch hoặc abort `precondition` lúc chạy
- `ƒ root_fs() → Cap<Fs> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main` được gọi: E0310)
- `ƒ root_net() → Cap<Net> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ root_env() → Cap<Env> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ root_clock() → Cap<Clock> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ root_alloc() → Cap<Alloc> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ root_out() → Cap<Out> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ root_in() → Cap<In> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ root_err() → Cap<ErrOut> ! ∅`
  - hiệu ứng: `∅`; abort: không (chỉ `main`)
- `ƒ raw_read(p: usize) → i32 ! ∅`
  - hiệu ứng: `∅`; abort: (chỉ cho thử nghiệm bộ nhớ thô)

### `⊐ <T: AtomicInt> Atomic<T>`

- `ƒ new(v: T) → Atomic<T> ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ load(&self, o: AtomicOrdering) → T ! ∅`
  - hiệu ứng: `∅`; abort: không (thứ tự bộ nhớ phải là hằng tại chỗ gọi, E0503)
- `ƒ store(&self, v: T, o: AtomicOrdering) ! ∅`
  - hiệu ứng: `∅`; abort: không (thứ tự là hằng, E0503)
- `ƒ swap(&self, v: T, o: AtomicOrdering) → T ! ∅`
  - hiệu ứng: `∅`; abort: không (thứ tự là hằng, E0503)
- `ƒ fetch_add(&self, v: T, o: AtomicOrdering) → T ! ∅`
  - hiệu ứng: `∅`; abort: không (thứ tự là hằng, E0503)
- `ƒ fetch_sub(&self, v: T, o: AtomicOrdering) → T ! ∅`
  - hiệu ứng: `∅`; abort: không (thứ tự là hằng, E0503)
- `ƒ compare_exchange(&self, cur: T, new: T, s: AtomicOrdering, f: AtomicOrdering) → Result<T, T> ! ∅`
  - hiệu ứng: `∅`; abort: không (thứ tự là hằng, E0503)

### `⊐ <T, L> Mutex<T, L>`

- `ƒ new(v: T) → Mutex<T, L> ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ with<R: Send, Arg: Send>(&self, f: ƒ(&!T, Arg) → R ! {poly}, a: Arg) → R ! {poly, lock(L)}`
  - hiệu ứng: `{poly, lock(L)}`; abort: không (khoá giữ suốt lời gọi `f`; thứ tự khoá kiểm tĩnh E0502)

### `⊐ <T> Cell<T>`

- `ƒ new(v: T) → Cell<T> ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ set(&self, x: T) ! ∅`
  - hiệu ứng: `∅`; abort: không

### `⊐ <T: Copy> Cell<T>`

- `ƒ get(&self) → T ! ∅`
  - hiệu ứng: `∅`; abort: không

### `⊐ Drop for Buf`

- `ƒ drop(&!self) ! ∅`
  - hiệu ứng: `∅`; abort: (chưa ghi)

### `⊐ Drop for Guard`

- `ƒ drop(&!self) ! ∅`
  - hiệu ứng: `∅`; abort: (chưa ghi)

### `⊐ <T> Secret<T>`

- `ƒ new(v: T) → Secret<T> ! ∅`
  - hiệu ứng: `∅`; abort: không (bọc dữ liệu; bản này bị xoá khi chết và sau mỗi move — ADR-P2-03)
- `ƒ declassify(self) → T ! ∅`
  - hiệu ứng: `∅`; abort: (chưa ghi)

### `⊐ <T> Drop for Secret<T>`

- `ƒ drop(&!self) ! ∅`
  - hiệu ứng: `∅`; abort: (chưa ghi)

### `⊐ <T> Owned<T>`

- `ƒ new(a: &Cap<Alloc>, v: T) → Owned<T> ! {mem}`
  - hiệu ứng: `{mem}`; abort: hết bộ nhớ ⇒ abort `heap_exhausted` (ADR-C18 bước 2; cần `&Cap<Alloc>`, hiệu ứng `mem`)
- `ƒ get(&self) → &T ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ get_mut(&!self) → &!T ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ into_inner(self) → T ! ∅`
  - hiệu ứng: `∅`; abort: không (trả khối heap; Owned bị move)

### `⊐ <T> Drop for Owned<T>`

- `ƒ drop(&!self) ! ∅`
  - hiệu ứng: `∅`; abort: (chưa ghi)

### `⊐ <T> [T]`

- `ƒ len(&self) → usize ! ∅`
  - hiệu ứng: `∅`; abort: không

### `⊐ File`

- `ƒ len(&self) → usize ! ∅`
  - hiệu ứng: `∅`; abort: không (tay cầm do `read`/`open` tạo luôn hợp lệ)
- `ƒ bytes(&self) → &'static [u8] ! ∅` — nội dung tệp: bộ nhớ RÒ RỈ CÓ CHỦ ĐÍCH sống tới hết tiến trình (gt-rt) nên là `'static` — có thể lưu trong cấu trúc dài hơn `File` (Seed 1.0 G10)
  - hiệu ứng: `∅`; abort: không

### `⊐ <T> Option<T>`

- `ƒ is_some(&self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ unwrap(self) → T ! ∅ ⊳ self.is_some()`
  - hiệu ứng: `∅`; abort: không (hợp đồng `⊳ self.is_some()` phải CHỨNG MINH tại chỗ gọi vì `Option` không Copy — thiếu ⇒ E0902; backend kiểm lại thẻ, `None` ⇒ abort `precondition`)

### `⊐ Cap<Fs>`

- `ƒ read(&self, p: &str) → File ! {io}`
  - hiệu ứng: `{io}`; abort: `io_error` nếu không đọc được (dùng `open` để nhận `Result`)
- `ƒ open(&self, p: &str) → Result<File, IoError> ! {io}`
  - hiệu ứng: `{io}`; abort: không (lỗi I/O trả `Err(IoError)`)
- `ƒ write(&self, p: &str, b: &[u8]) → Result<(), IoError> ! {io}` — ghi NGUYÊN tệp (tạo/cắt cụt); lỗi ⇒ `Err` (Seed 1.0 G6)
  - hiệu ứng: `{io}`; abort: không (lỗi I/O trả `Err(IoError)`)

### `⊐ Cap<Env>`

- `ƒ var(&self, n: &str) → Option<&'static str> ! {io}` — biến môi trường: `None` khi không có (hoặc tên rỗng/chứa `=`/NUL); giá trị không UTF-8 được chuyển lossy như `arg`; bộ nhớ rò rỉ có chủ đích nên `'static` (TCB A, 2026-11-30)
  - hiệu ứng: `{io}`; abort: không (vắng, tên rỗng/chứa `=`/NUL ⇒ `None`; giá trị không UTF-8 chuyển lossy)
- `ƒ arg(&self, i: usize) → &str ! {io}`
  - hiệu ứng: `{io}`; abort: `arg_out_of_range` nếu `i ≥ arg_count()`
- `ƒ arg_count(&self) → usize ! {io}`
  - hiệu ứng: `{io}`; abort: không

### `⊐ Cap<Out>`

- `ƒ write_u64(&self, n: u64) ! {io}`
  - hiệu ứng: `{io}`; abort: `io_error` nếu ghi stdout thất bại
- `ƒ write_str(&self, s: &str) ! {io}`
  - hiệu ứng: `{io}`; abort: `io_error` nếu ghi stdout thất bại
- `ƒ write_bytes(&self, b: &[u8]) ! {io}`
  - hiệu ứng: `{io}`; abort: `io_error` nếu ghi stdout thất bại

### `⊐ Cap<In>`

- `ƒ read_all(&self) → Result<File, IoError> ! {io}`
  - hiệu ứng: `{io}`; abort: không (lỗi I/O trả `Err(IoError)`)

### `⊐ Cap<ErrOut>`

- `ƒ write_u64(&self, n: u64) ! {io}`
  - hiệu ứng: `{io}`; abort: không (lỗi ghi stderr bị bỏ qua)
- `ƒ write_str(&self, s: &str) ! {io}`
  - hiệu ứng: `{io}`; abort: không (lỗi ghi stderr bị bỏ qua)

### `⊐ Cap<Clock>`

- `ƒ now(&self) → u64 ! {io}`
  - hiệu ứng: `{io}`; abort: không (nano giây đồng hồ TƯỜNG từ mốc Unix; trước mốc ⇒ 0; KHÔNG đơn điệu)

### `⊐ Cap<Alloc>`

- `ƒ arena(&self) → Arena ! {mem}`
  - hiệu ứng: `{mem}`; abort: không

### `⊐ Host`

- `ƒ fs() → Cap<Fs> ! {io}`
  - hiệu ứng: `{io}`; abort: không

### `⊐ Arena`

- `ƒ new() → Arena ! {mem}`
  - hiệu ứng: `{mem}`; abort: không
- `ƒ alloc<T>(&self, v: T) → &T ! {mem}`
  - hiệu ứng: `{mem}`; abort: `arena_exhausted` nếu hết bộ nhớ (hoặc vượt `GRITRT_ARENA_LIMIT`)
- `ƒ reset(&!self) ! {mem}`
  - hiệu ứng: `{mem}`; abort: không (vô hiệu hoá MỌI `&T`/`Vec`/`Text` lấy từ arena: M6 chặn tĩnh)

### `⊐ <'a, T> Vec<'a, T>`

- `ƒ new(a: &'a Arena) → Vec<'a, T> ! {mem}`
  - hiệu ứng: `{mem}`; abort: không (không cấp phát)
- `ƒ push(&!self, x: T) ! {mem}`
  - hiệu ứng: `{mem}`; abort: `overflow` nếu `len + 1` hoặc dung lượng tràn; abort nếu cấp phát arena thất bại
- `ƒ reserve(&!self, n: usize) ! {mem}`
  - hiệu ứng: `{mem}`; abort: `overflow` nếu dung lượng tràn; abort nếu cấp phát thất bại
- `ƒ len(&self) → usize ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ as_slice(&self) → &[T] ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ as_mut_slice(&!self) → &![T] ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ truncate(&!self, n: usize) ! ∅` — cắt bớt còn `min(n, len)` phần tử (không bao giờ tăng; T không cần drop nên không chạy destructor) — Seed 1.0 G3
  - hiệu ứng: `∅`; abort: không (cắt còn `min(n, len)`, không bao giờ tăng)

### `⊐ <'a> Text<'a>`

- `ƒ new(a: &'a Arena) → Text<'a> ! {mem}`
  - hiệu ứng: `{mem}`; abort: không
- `ƒ push_str(&!self, s: &str) ! {mem}`
  - hiệu ứng: `{mem}`; abort: `overflow`/cấp phát thất bại như `Vec::push`
- `ƒ push_char(&!self, c: char) ! {mem}`
  - hiệu ứng: `{mem}`; abort: `overflow`/cấp phát thất bại như `Vec::push`
- `ƒ push_utf8(&!self, b: &[u8]) → bool ! {mem}`
  - hiệu ứng: `{mem}`; abort: như `push_str`; trả `false` (không ghi gì) nếu `b` không phải UTF-8 hợp lệ
- `ƒ from_utf8(a: &'a Arena, b: &[u8]) → Option<Text<'a>> ! {mem}`
  - hiệu ứng: `{mem}`; abort: trả `None` nếu không phải UTF-8 hợp lệ; abort nếu cấp phát thất bại
- `ƒ len(&self) → usize ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ as_str(&self) → &str ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ as_bytes(&self) → &[u8] ! ∅`
  - hiệu ứng: `∅`; abort: không

### `⊐ f64`

- `ƒ sqrt(self) → f64 ! ∅`
  - hiệu ứng: `∅`; abort: không (NaN cho số âm)
- `ƒ to_i64(self) → Option<i64> ! ∅`
  - hiệu ứng: `∅`; abort: không (trả `None` nếu NaN/∞/ngoài miền)
- `ƒ to_bits(self) → u64 ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ is_nan(self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không

### `⊐ str`

- `ƒ as_bytes(&self) → &[u8] ! ∅` — khung nhìn byte của chuỗi (cùng bộ nhớ, không sao chép) — Seed 1.0 G4
  - hiệu ứng: `∅`; abort: không
- `ƒ len(&self) → usize ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ slice(&self, from: usize, to: usize) → &str ! ∅`
  - hiệu ứng: `∅`; abort: `slice_range` nếu `from > to`, `to > len` hoặc một đầu nằm giữa ký tự nhiều byte

### `▦ core`

- `ƒ abort(msg: &str) → ! ! {div}`
  - hiệu ứng: `{div}`; abort: luôn abort (mã 70) kèm thông điệp
- `ƒ exit(code: u32) → ! ! {div}`
  - hiệu ứng: `{div}`; abort: không bao giờ trả về; thoát CÓ KIỂM SOÁT với `min(code, 255)` (không phải abort)
- `ƒ f64_from_bits(b: u64) → f64 ! ∅` — bitcast u64 → f64 (mẫu bit IEEE-754; mọi mẫu hợp lệ, kể cả NaN/±∞/dưới chuẩn)
  - hiệu ứng: `∅`; abort: không
- `ƒ fuel_left(n: u64) ! ∅` — nhiên liệu của vòng lặp: gọi SAU vòng lặp `⟳ fuel > 0 … ↓ fuel`; `fuel == 0` (cạn) ⇒ abort `fuel_exhausted` (check lúc chạy, M7 có thể xoá, ghi chú N0905)
  - hiệu ứng: `∅`; abort: `fuel_exhausted` nếu `n == 0` (M7 xoá nếu chứng minh được)
- `ƒ hidden() ! ∅` — KHÔNG ◈: hàm riêng của module, chỉ để test E0203 (quy tắc nhìn thấy) của gt-resolve dùng chính prelude thật
  - hiệu ứng: `∅`; abort: (chỉ để test)

## Gói `std` (lib/std/src/std.gt)

Mặc định cho hàm không có ghi chú riêng: TOÀN PHẦN theo thiết kế: mọi chỉ số/tràn trong thân đều được bảo vệ logic; kiểm tra lúc chạy còn lại (ghi chú N0601/N0602 khi biên dịch gói std) chỉ là lưới an toàn — chạm vào nó nghĩa là lỗi của std (hãy báo). Hàm cần Arena có thể abort khi cấp phát thất bại.

### Kiểu

- `◈ ⊔ ParseError { Empty, Invalid, Overflow }` — lỗi phân tích số nguyên: Empty (không có ký tự), Invalid (có ký tự không phải chữ số), Overflow (ngoài miền kiểu). Ưu tiên: Empty > Invalid > Overflow.
- `◈ ▢ F64Dec { d: [u8; 768], nd: usize, dp: i64, trunc: bool }` — Đọc `f64` bằng đường chậm-mà-đúng "simple decimal conversion" (như `decimal.go` của Go / đường chậm `dec2flt` của Rust): số thập phân tối đa 768 chữ số + cờ cắt, dịch nhị phân từng đoạn ≤ 28 bit tới khi thành mantissa 53 bit rồi làm tròn hoà-về-chẵn. Văn phạm và kết quả TRÙNG BIT với `str::parse::<f64>()` của Rust trên mọi chuỗi mà Rust đúng toán (khác duy nhất: Rust cắt số mũ ở 65 536 nên sai với mantissa ≥ ~65 536 chữ số cùng số mũ ≥ 65 536; Grit đúng toán — V4-11): dấu `+`/`-` tuỳ chọn; `inf`/`infinity`/`nan` không phân biệt hoa thường; `d`, `d.`, `.d`, `d.d` rồi `e`/`E` + dấu tuỳ chọn + ≥ 1 chữ số; tràn ⇒ `±inf`, quá nhỏ ⇒ `±0` (không phải lỗi). Rỗng ⇒ `Empty`; sai ⇒ `Invalid`; không bao giờ `Overflow`. Chữ số lưu dạng giá trị 0..9, chữ số có nghĩa nhất ở `d[0]`; giá trị = 0.d₀d₁… × 10^dp. Mọi hàm TOÀN PHẦN; vòng lặp có `↓` (đếm vòng có chặn cứng cho các vòng mà số bước phụ thuộc giá trị, chặn thật chỉ cần ≤ 30–45).
- `◈ ⊏ Hash { ƒ hash(&self) → u64 ! ∅; }`
- `◈ ▢ Bytes<'a> { ◈ b: &'a [u8] }` — khoá/giá trị là lát byte (vd. nội dung `File::bytes()` hoặc một `&[u8]` nào đó): dùng được làm khoá của HashMap, so theo thứ tự từ điển byte
- `◈ ▢ HashMap<'a, K, V> { slots: Vec<'a, usize>, ents: Vec<'a, Ent<K, V>>, live: usize }`
- `◈ ▢ SlabKey { idx: usize, gen: u64 }` — Kho đối tượng SỐNG LÂU có tay cầm thế hệ — như `MemoryPool` của Zig và `slotmap` của Rust: thêm / xoá TỪNG phần tử O(1), ô bị xoá được TÁI DÙNG trước khi cấp ô mới (nên số ô từng cấp == số phần tử sống tối đa: thêm/xoá liên tục suốt đời chương trình không làm bộ nhớ tăng quá đỉnh, dù Arena không trả lại từng khối). Khoá cũ của một ô đã xoá KHÔNG BAO GIỜ đọc được phần tử mới đặt vào ô đó (thế hệ `u64` tăng mỗi lần xoá). Dùng cho bảng kết nối, nút cây/đồ thị (trỏ nhau bằng `SlabKey` thay vì tham chiếu), thực thể. Phần tử `Copy` như `Vec`. Viết bằng Grit thường, đi qua cùng cổng như mã người dùng: KHÔNG thuộc TCB.
- `▢ SlabSlot<T> { v: T, gen: u64, live: bool, next_free: usize }`
- `◈ ▢ Slab<'a, T> { slots: Vec<'a, SlabSlot<T>>, free: usize, live: usize }` — `free` = 1 + chỉ số ô trống đầu danh sách (0 = không còn ô trống); danh sách nối qua `next_free` (cùng quy ước 1 + chỉ số)

### Hàm tự do

- `ƒ min<T: Ord + Copy>(a: T, b: T) → T ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ max<T: Ord + Copy>(a: T, b: T) → T ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ min_i64(a: i64, b: i64) → i64 ! ∅ ⊲ result <= a ∧ result <= b ∧ (result == a ∨ result == b)` — Giá trị nhỏ hơn của hai số i64. Trả ngay ở mỗi nhánh để giữ sự kiện so sánh khi chứng minh.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ max_i64(a: i64, b: i64) → i64 ! ∅ ⊲ result >= a ∧ result >= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ min_u64(a: u64, b: u64) → u64 ! ∅ ⊲ result <= a ∧ result <= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ max_u64(a: u64, b: u64) → u64 ! ∅ ⊲ result >= a ∧ result >= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ min_usize(a: usize, b: usize) → usize ! ∅ ⊲ result <= a ∧ result <= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ max_usize(a: usize, b: usize) → usize ! ∅ ⊲ result >= a ∧ result >= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ min_i32(a: i32, b: i32) → i32 ! ∅ ⊲ result <= a ∧ result <= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ max_i32(a: i32, b: i32) → i32 ! ∅ ⊲ result >= a ∧ result >= b ∧ (result == a ∨ result == b)`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ is_ascii_ws(c: u8) → bool ! ∅` — ký tự khoảng trắng ASCII: ` `, `\t`, `\n`, `\r`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ fmt_u64(buf_: &![u8; 24], n: u64) → usize ! ∅` — các chữ số thập phân của `n` căn PHẢI trong `buf_` (24 byte); trả chỉ số bắt đầu (0 ở đầu không in; n = 0 ⇒ một chữ số `0`)
  - hiệu ứng: `∅`; abort: không (`buf` 24 byte đủ cho mọi u64)
- `ƒ fmt_i64(buf_: &![u8; 24], n: i64) → usize ! ∅` — như `fmt_u64` nhưng có dấu `-` cho số âm (`i64::MIN` đúng)
  - hiệu ứng: `∅`; abort: không
- `ƒ fmt_hex(buf_: &![u8; 24], n: u64) → usize ! ∅` — 16 chữ số hex (chữ thường) của `n` căn phải trong `buf_`; trả chỉ số bắt đầu (n = 0 ⇒ một chữ số `0`)
  - hiệu ứng: `∅`; abort: không
- `ƒ split_once<'a>(s: &'a str, sep: &str) → Option<(&'a str, &'a str)> ! ∅` — tách tại lần xuất hiện ĐẦU TIÊN của `sep` (không rỗng hay rỗng): `Some((trước, sau))`, không có ⇒ `None`. `sep` rỗng ⇒ `Some(("", s))`.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ abs_i64(x: i64) → Option<i64> ! ∅` — số học kiểm tràn không abort
  - hiệu ứng: `∅`; abort: không (trả `None` cho `i64::MIN`)
- `ƒ pow_u64(base_: u64, exp_: u32) → Option<u64> ! ∅`
  - hiệu ứng: `∅`; abort: không (trả `None` khi tràn)
- `ƒ bn_zero(a: &![u32; 40]) ! ∅` — Số lớn không dấu cố định 40 limb u32 (little-endian) = 1280 bit, trên mảng `[u32; 40]`. Đủ cho thuật toán Dragon4 của f64: mô phỏng số nguyên Python trên MỌI số mũ (mantissa 0, 1, 2^52−1, ngẫu nhiên) cho tối đa 1082 bit kể cả nhân 10 mỗi vòng. Mọi phép TOÀN PHẦN: bit tràn quá 1280 bị bỏ (không xảy ra với đầu vào của `fmt_f64`; không là abort). Vòng lặp luôn có `↓` và hàm nhỏ (zone ≤ 24 biến).
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_from_u64(a: &![u32; 40], v: u64) ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_mul_small(a: &![u32; 40], m: u32) ! ∅` — a ← a · m
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_add(a: &![u32; 40], b: &[u32; 40]) ! ∅` — a ← a + b
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_sub(a: &![u32; 40], b: &[u32; 40]) ! ∅` — a ← a − b (đòi a ≥ b; nếu không, kết quả là a − b mod 2^1280)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_add_into(t: &![u32; 40], a: &[u32; 40], b: &[u32; 40]) ! ∅` — t ← a + b
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_cmp(a: &[u32; 40], b: &[u32; 40]) → Ordering ! ∅` — so sánh a với b
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_mul_pow2(a: &![u32; 40], n: usize) ! ∅` — a ← a · 2^n V4-25: a · 2^n mod 2^1280 = 0 khi n ≥ 1280 (a là [u32; 40] = 1280 bit, phép nhân cuộn): trả 0 NGAY, không lặp O(n/31) (n = 10^10 từng treo)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ bn_mul_pow10(a: &![u32; 40], n: usize) ! ∅` — a ← a · 10^n V4-25: 10^n chia hết cho 2^n nên a · 10^n mod 2^1280 = 0 khi n ≥ 1280: trả 0 ngay
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_lt(c: Ordering, incl: bool) → bool ! ∅` — 1 nếu `c < rounding` (rounding = Greater khi khoảng đóng `incl`, Equal khi mở)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_est(x: u64, e: i64) → i64 ! ∅` — ước lượng (thiếu hoặc đúng, không quá 1) k = ⌈log10(x · 2^e)⌉ bằng `(bitlen(x − 1) + e) · log10(2)` làm tròn xuống
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_digit(mant: &![u32; 40], scale: &[u32; 40]) → u8 ! ∅` — chữ số kế tiếp: d = ⌊mant / scale⌋ (0..9), mant ← mant mod scale. Đòi mant < 10·scale.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_round_up(ds: &![u8; 24], cnt: usize) → bool ! ∅` — làm tròn lên số thập phân `ds[0..cnt]`; true nếu thêm một chữ số (toàn 9 ⇒ "100…0" dài cnt + 1)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_times10(a: &![u32; 40], b: &![u32; 40], c: &![u32; 40]) ! ∅` — nhân cả ba số lớn với 10
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_setup(mant: &![u32; 40], minus: &![u32; 40], plus: &![u32; 40], scale: &![u32; 40], tmp: &![u32; 40], m0: u64, mi: u64, pl: u64, e: i64, incl: bool) → i64 ! ∅` — khởi tạo mant/minus/plus/scale theo Rust: mant·2^e, rồi chia cho 10^k; trả k (sau khi sửa ước lượng) — `v = 0.d1d2… · 10^k`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_loop(ds: &![u8; 24], mant: &![u32; 40], minus: &![u32; 40], plus: &![u32; 40], scale: &![u32; 40], tmp: &![u32; 40], incl: bool) → (usize, bool) ! ∅` — vòng sinh chữ số của Dragon4 trên trạng thái đã `dr_setup`; chữ số ASCII vào `ds`; trả (số chữ số, true nếu làm tròn lên thêm một chữ số ⇒ k + 1)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dr_shortest(ds: &![u8; 24], m0: u64, mi: u64, pl: u64, e: i64, incl: bool) → (usize, i64) ! ∅` — chữ số ngắn nhất của m0·2^e với khoảng [v − mi·2^e, v + pl·2^e] (đóng nếu `incl`): chữ số ASCII vào `ds`; trả (số chữ số, k) với v ≈ 0.d1d2… · 10^k. Đòi m0 > 0.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ f64_put(buf_: &![u8; 32], p: usize, ds: &[u8; 24], a: usize, b: usize) → usize ! ∅` — chép `ds[a..b]` vào `buf_` từ vị trí `p`; trả vị trí mới
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ f64_fill(buf_: &![u8; 32], p: usize, c: u8, cnt: usize) → usize ! ∅` — `c` lặp `cnt` lần
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ f64_put_exp(buf_: &![u8; 32], p: usize, ex: i64) → usize ! ∅` — số mũ thập phân của dạng khoa học: dấu `-` nếu âm, rồi các chữ số (V4-30: độ lớn `(−(ex+1)) + 1` như `fmt_i64` ⇒ đúng cả với `i64::MIN`). Cần tối đa 20 ô từ `p`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ f64_layout(buf_: &![u8; 32], p0: usize, ds: &[u8; 24], n: usize, k: i64) → usize ! ∅` — bố cục của `{:?}`: k > 16 hoặc k < −3 (|x| ≥ 1e16 hoặc < 1e-4) ⇒ dạng khoa học `d.ddde±x`, ngược lại thập phân với ít nhất một chữ số sau dấu chấm
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ fmt_f64(buf_: &![u8; 32], x: f64) → usize ! ∅` — `x` dạng chữ như `format!("{:?}", x)` của Rust (`NaN`, `inf`, `-inf`, `0.0`, `-0.0`, `1e16`, `0.1`, `1.5e-7`, …) trong `buf_[0..len]`; trả `len` (≤ 24)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_trim(a: &!F64Dec) ! ∅` — bỏ chữ số 0 ở cuối; không còn chữ số ⇒ dp = 0
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_rshift(a: &!F64Dec, k: u32) ! ∅` — a ← a / 2^k (1 ≤ k ≤ 28)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_lshift(a: &!F64Dec, k: u32) ! ∅` — a ← a · 2^k (1 ≤ k ≤ 28): từ chữ số thấp nhất lên, ghi ngược vào `t`, rồi chép lại (chữ số thấp rơi khỏi 768 ⇒ cờ cắt nếu khác 0)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_shift(a: &!F64Dec, k: i64) ! ∅` — k > 0: nhân 2^k; k < 0: chia 2^(−k); từng đoạn ≤ 28 bit
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_round_up(a: &F64Dec, nd: i64) → bool ! ∅` — có làm tròn LÊN tại chữ số thứ `nd` (đếm từ 0)? hoà đúng nửa ⇒ về chẵn (cờ cắt ⇒ lên)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_rounded_int(a: &F64Dec, dp: i64, ndg: usize) → u64 ! ∅` — phần nguyên đã làm tròn (dp ≤ 19, tránh tràn; lớn hơn thì bão hoà); dp < 0 ⇒ 0 (giá trị < 0,1 không làm tròn lên)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_normalize(a: &!F64Dec) → i64 ! ∅` — dịch tới khi 0,5 ≤ giá trị < 1 (dp = 0, d[0] ≥ 5); trả số mũ nhị phân đã cộng
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_to_bits(a: &!F64Dec) → u64 ! ∅` — bit IEEE (không dấu) của số thập phân đã đọc; `a` bị dịch (huỷ)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ ci_rest_eq(s: &[u8], p: usize, lit: &[u8]) → bool ! ∅` — so khớp không phân biệt hoa thường `s[p..]` với `lit` (chữ thường ASCII), toàn bộ phần còn lại; `p > s.len()` ⇒ `false` (V4-30: không underflow)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ dec_read(s: &[u8], p0: usize, a: &!F64Dec) → bool ! ∅` — đọc phần mantissa (+ mũ) của `s[p0..]` vào `a`; `false` nếu sai văn phạm
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ parse_f64_bits(b: &[u8]) → Result<u64, ParseError> ! ∅` — bit IEEE của chuỗi `b` theo văn phạm của Rust, giá trị ĐÚNG TOÁN (trùng bit `str::parse` trừ vùng Rust cắt số mũ ở 65 536); `Err(Empty)` rỗng, `Err(Invalid)` sai
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ hash_bytes(b: &[u8]) → u64 ! ∅` — băm đa thức cuộn trên byte (không có xor u64 ở Phase 1) + trộn cuối
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ Ordering`

- `ƒ reverse(self) → Ordering ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ then(self, o: Ordering) → Ordering ! ∅` — `a.cmp(b).then(c.cmp(d))`: nếu bằng thì lấy `o`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ is_lt(self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ is_eq(self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ is_gt(self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <T> Option<T>`

- `ƒ is_none(&self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ unwrap_or(self, d: T) → T ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ map<U>(self, f: ƒ(T) → U ! ∅) → Option<U> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ and_then<U>(self, f: ƒ(T) → Option<U> ! ∅) → Option<U> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ or(self, o: Option<T>) → Option<T> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ ok_or<E>(self, e: E) → Result<T, E> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <T, E> Result<T, E>`

- `ƒ is_ok(&self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ is_err(&self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ unwrap_or(self, d: T) → T ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ map<U>(self, f: ƒ(T) → U ! ∅) → Result<U, E> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ map_err<F>(self, f: ƒ(E) → F ! ∅) → Result<T, F> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ and_then<U>(self, f: ƒ(T) → Result<U, E> ! ∅) → Result<U, E> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ ok(self) → Option<T> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ err(self) → Option<E> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <'a, T: Copy> Vec<'a, T>`

- `ƒ is_empty(&self) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ get(&self, i: usize) → Option<T> ! ∅` — phần tử thứ `i` (None nếu ngoài biên)
  - hiệu ứng: `∅`; abort: không (trả `None` nếu ngoài biên)
- `ƒ first(&self) → Option<T> ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ last(&self) → Option<T> ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ pop(&!self) → Option<T> ! ∅` — bỏ và trả phần tử cuối
  - hiệu ứng: `∅`; abort: không (trả `None` khi rỗng)
- `ƒ clear(&!self) ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ extend_from_slice(&!self, s: &[T]) ! {mem}` — thêm mọi phần tử của `s` vào cuối
  - hiệu ứng: `{mem}`; abort: như `push` cho từng phần tử
- `ƒ insert(&!self, i: usize, x: T) ! {mem}` — chèn `x` tại `min(i, len)` (dịch phần sau sang phải). Không dùng `⊳ i ≤ len`: hợp đồng trên `&!self` không kiểm được lúc chạy (E0902) nên sẽ đòi chứng minh ở MỌI chỗ gọi; kẹp chỉ số làm hàm TOÀN PHẦN, không bao giờ abort
  - hiệu ứng: `{mem}`; abort: kẹp chỉ số `min(i, len)`; không abort ngoài cấp phát (như `push`)
- `ƒ remove(&!self, i: usize) → Option<T> ! ∅` — bỏ và trả phần tử thứ `i` (dịch phần sau sang trái); None nếu `i ≥ len`
  - hiệu ứng: `∅`; abort: không (trả `None` nếu `i ≥ len`)

### `⊐ <'a, T: Ord + Copy> Vec<'a, T>`

- `ƒ contains(&self, x: &T) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không

### `⊐ [u8]`

- `ƒ starts_with(&self, p: &[u8]) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ ends_with(&self, p: &[u8]) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ equals(&self, o: &[u8]) → bool ! ∅` — bằng nhau từng byte (`==` KHÔNG có cho lát; dùng hàm này)
  - hiệu ứng: `∅`; abort: không
- `ƒ contains_byte(&self, b: u8) → bool ! ∅` — Có ít nhất một byte b.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ contains(&self, p: &[u8]) → bool ! ∅` — Lát rỗng luôn khớp.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ find_byte(&self, from_: usize, b: u8) → Option<usize> ! ∅` — vị trí byte đầu tiên bằng `b` tại hoặc sau `from_`
  - hiệu ứng: `∅`; abort: không (trả `None` nếu không có)
- `ƒ find_byte_or_end(&self, from_: usize, b: u8) → usize ! ∅ ⊲ result >= from_` — vị trí byte `b` đầu tiên tại hoặc sau `from`, hoặc `max(len, from)` nếu không có. Hậu điều kiện `result >= from` cho phép vòng lặp tách dòng `⟳ pos < n ↓ n - pos { end ≔ b.find_byte_or_end(pos, 10u8); …; pos ← end + 1usize; }` được M8 chứng minh dừng
  - hiệu ứng: `∅`; abort: không (có hậu điều kiện `result >= from`)
- `ƒ find(&self, p: &[u8]) → Option<usize> ! ∅` — vị trí đầu tiên của dãy `p` (mẫu rỗng ⇒ Some(0)); tìm ngây thơ O(n·m)
  - hiệu ứng: `∅`; abort: không (mẫu rỗng ⇒ `Some(0)`)
- `ƒ trim_ascii(&self) → &[u8] ! ∅` — bỏ khoảng trắng ASCII ở hai đầu
  - hiệu ứng: `∅`; abort: không
- `ƒ parse_u64(&self) → Result<u64, ParseError> ! ∅` — u64 thập phân không dấu
  - hiệu ứng: `∅`; abort: không (trả `Err(ParseError)`: Empty > Invalid > Overflow)
- `ƒ parse_f64(&self) → Result<f64, ParseError> ! ∅` — f64 theo văn phạm và làm tròn của `str::parse::<f64>` của Rust, đúng toán cả khi Rust cắt số mũ ở 65 536 (xem `parse_f64_bits`)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ parse_i64(&self) → Result<i64, ParseError> ! ∅` — i64 thập phân với `-` tuỳ chọn (không có `+`)
  - hiệu ứng: `∅`; abort: không (trả `Err(ParseError)`)

### `⊐ str`

- `ƒ starts_with(&self, p: &str) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ ends_with(&self, p: &str) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ find(&self, p: &str) → Option<usize> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ parse_u64(&self) → Result<u64, ParseError> ! ∅`
  - hiệu ứng: `∅`; abort: không (trả `Err(ParseError)`)
- `ƒ parse_f64(&self) → Result<f64, ParseError> ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ parse_i64(&self) → Result<i64, ParseError> ! ∅`
  - hiệu ứng: `∅`; abort: không (trả `Err(ParseError)`)
- `ƒ trim(&self) → &str ! ∅` — Kiểm kê GĐ1 (2026-11-30): bỏ khoảng trắng ASCII (space, tab, `\n`, `\r`) ở hai đầu / đầu / cuối. Cắt ở byte ASCII nên luôn ở biên ký tự.
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ trim_start(&self) → &str ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ trim_end(&self) → &str ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ field_end(&self, from_: usize, sep: u8) → usize ! ∅ ⊲ result >= from_` — cuối trường bắt đầu tại `from_`: vị trí byte `sep` đầu tiên tại/sau `from_`, hoặc `max(len, from_)`. Hậu điều kiện cho phép vòng tách trường `⟳ pos < n ↓ n - pos { e ≔ s.field_end(pos, 44u8); f ≔ s.slice(pos, e); …; pos ← e + 1usize; }` được M8 chứng minh dừng. `sep` nên là ASCII (byte < 128): cắt ở byte nối của ký tự nhiều byte ⇒ `slice` abort `slice_range` (fail-closed, không bao giờ ra `&str` hỏng)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ Cap<Out>`

- `ƒ write_i64(&self, n: i64) ! {io}`
  - hiệu ứng: `{io}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ write_hex(&self, n: u64) ! {io}`
  - hiệu ứng: `{io}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ write_byte(&self, b: u8) ! {io}`
  - hiệu ứng: `{io}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ write_f64(&self, x: f64) ! {io}` — `f64` dạng ngắn nhất đúng như `format!("{:?}")` của Rust (xem `fmt_f64`)
  - hiệu ứng: `{io}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <'a> Vec<'a, u8>`

- `ƒ push_str(&!self, s: &str) ! {mem}`
  - hiệu ứng: `{mem}`; abort: như `Vec::push` cho từng byte
- `ƒ push_u64(&!self, n: u64) ! {mem}`
  - hiệu ứng: `{mem}`; abort: như `Vec::push`
- `ƒ push_i64(&!self, n: i64) ! {mem}`
  - hiệu ứng: `{mem}`; abort: như `Vec::push`
- `ƒ push_f64(&!self, x: f64) ! {mem}`
  - hiệu ứng: `{mem}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ flush_to(&!self, o: &Cap<Out>) ! {io}` — BỘ GHI ĐỆM opt-in (Kiểm kê GĐ1 2026-11-30, ROADMAP 1.2; stdout của gt-rt VẪN không đệm theo Q75): gom byte bằng `push_*` rồi ghi MỘT lần. Ghi ra stdout rồi làm rỗng bộ đệm (giữ dung lượng). Lỗi ghi ⇒ abort `io_error` như `write_bytes`; byte chưa `flush_to` KHÔNG tự ghi khi kết thúc.
  - hiệu ứng: `{io}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <T: Ord + Copy> [T]`

- `ƒ sort(&!self) ! ∅`
  - hiệu ứng: `∅`; abort: không (sắp xếp tại chỗ; heapsort, KHÔNG ổn định)

### `⊐ Hash for u64`

- `ƒ hash(&self) → u64 ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ Hash for usize`

- `ƒ hash(&self) → u64 ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <'a> Ord for Bytes<'a>`

- `ƒ cmp(&self, o: &Self) → Ordering ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <'a> Hash for Bytes<'a>`

- `ƒ hash(&self) → u64 ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### `⊐ <'a, K: Copy + Ord + Hash, V: Copy> HashMap<'a, K, V>`

- `ƒ new(a: &'a Arena) → HashMap<'a, K, V> ! {mem}`
  - hiệu ứng: `{mem}`; abort: không
- `ƒ len(&self) → usize ! ∅` — số khoá đang sống
  - hiệu ứng: `∅`; abort: không
- `ƒ find(&self, k: &K) → Option<usize> ! ∅` — chỉ số trong `ents` của entry sống có khoá `k`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ get(&self, k: &K) → Option<V> ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ contains_key(&self, k: &K) → bool ! ∅`
  - hiệu ứng: `∅`; abort: không
- `ƒ place(&!self, idx0: usize) ! ∅` — đặt `ents[idx0]` vào ô trống đầu tiên của chuỗi dò (bảng luôn còn ô trống: tải < 1/2); không làm gì nếu `ents[idx0]` đã có ô (xem V4-24 dưới) V4-24: nội bộ của `insert`/`rebuild` (công khai do FREEZE) và TOÀN PHẦN + IDEMPOTENT: `cap == 0` ⇒ không làm gì; gặp ô `== idx0 + 1` (đã đặt) ⇒ dừng không ghi. Bất biến: ô chỉ bị xoá khi `rebuild` (đặt lại toàn bộ) ⇒ entry đã đặt luôn nằm trên chuỗi dò của nó TRƯỚC ô trống đầu tiên ⇒ kiểm trùng đúng; mỗi chỉ số `ents` xuất hiện ≤ 1 lần trong `slots` ⇒ số ô dùng ≤ `ents.len()` ≤ cap/2 (`insert` kiểm `(ents.len()+1)·2 > cap` trước `push`) ⇒ luôn còn ô trống. `idx0` ngoài biên ⇒ abort `index` (lớn tiếng).
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ rebuild(&!self, newcap_: usize) ! {mem}` — dựng lại với `newcap_` ô: bỏ entry đã xoá, rồi đặt lại mọi entry sống
  - hiệu ứng: `{mem}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ insert(&!self, k: K, v: V) ! {mem}` — thêm hoặc ghi đè
  - hiệu ứng: `{mem}`; abort: nếu cấp phát arena thất bại (bảng nở khi cần)
- `ƒ remove(&!self, k: &K) → bool ! ∅` — xoá khoá; true nếu có
  - hiệu ứng: `∅`; abort: không
- `ƒ entry_count(&self) → usize ! ∅` — duyệt: số ô entry (kể cả đã xoá) và entry thứ `i` nếu còn sống
  - hiệu ứng: `∅`; abort: không
- `ƒ entry_at(&self, i: usize) → Option<(K, V)> ! ∅`
  - hiệu ứng: `∅`; abort: không (trả `None` nếu ngoài biên hoặc entry đã xoá)

### `⊐ <'a, T: Copy> Slab<'a, T>`

- `ƒ new(a: &'a Arena) → Slab<'a, T> ! {mem}`
  - hiệu ứng: `{mem}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ len(&self) → usize ! ∅` — số phần tử đang sống
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ capacity(&self) → usize ! ∅` — số ô từng cấp (không bao giờ giảm) == số phần tử sống tối đa từng có
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ insert(&!self, v: T) → SlabKey ! {mem}` — thêm `v`, trả khoá; tái dùng ô trống gần nhất nếu có
  - hiệu ứng: `{mem}`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ get(&self, k: SlabKey) → Option<T> ! ∅` — phần tử của khoá `k`, hoặc None nếu đã xoá (kể cả khi ô đã được tái dùng cho phần tử khác)
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ contains(&self, k: SlabKey) → bool ! ∅`
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ set(&!self, k: SlabKey, v: T) → bool ! ∅` — ghi đè phần tử của khoá `k`; false nếu khoá không còn sống
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)
- `ƒ remove(&!self, k: SlabKey) → Option<T> ! ∅` — xoá phần tử của khoá `k` (trả nó); ô vào danh sách trống, thế hệ tăng nên mọi bản sao của `k` hết hiệu lực
  - hiệu ứng: `∅`; abort: toàn phần theo thiết kế (xem mặc định ở trên)

### Nội bộ (công khai vì các impl dùng chung; KHÔNG dựa vào, có thể đổi)

`parse_digits`, `first_non_ws`, `end_after_last_non_ws`, `swap_at`, `sift_down`, `next_cap`, `Ent`
