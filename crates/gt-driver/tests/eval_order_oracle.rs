//! FB-V4-05 (Gemini V4-05, kiểm độc lập Opus §17.1/§17.3): thứ tự đánh giá TRÁI → PHẢI và "move tại điểm đánh giá" (semantics §3a). Bộ sinh: ba biến `k0 k1 k2` kiểu `K`
//! (không `Copy`, trường `v: u64`), ba toán hạng ngẫu nhiên — `kI` (MOVE), `kI.v` (ĐỌC trường Copy), literal — đặt vào lời gọi 3 đối số, tuple phẳng hoặc tuple lồng.
//! Mô hình ĐỘC LẬP (Rust, không chạy checker): duyệt các toán hạng theo thứ tự văn bản; `kI` đã bị move rồi mà gặp `kI` hay `kI.v` ⇒ vi phạm. Khẳng định: có vi phạm ⇔
//! `gritc check` ĐỎ với E0401 (và KHÔNG mã lỗi nào khác); không vi phạm ⇔ XANH (không mã E nào). Trước sửa: `take(k, k.v + 1)` / `(k, k.v)` XANH (đọc sau move lọt: `is_read_only`
//! coi `Path` là chỉ-đọc nên `stabilize` không chụp toán hạng MOVE) và `(k.v, (k, 1))` ĐỎ oan (tuple trong dựng trước rồi mới đọc `k.v`).
use gt_driver::runner::run_main;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Clone, Copy)]
enum Opd {
    Move(usize),
    Read(usize),
    Lit,
}

impl Opd {
    fn text(self) -> String {
        match self {
            Opd::Move(i) => format!("k{i}"),
            Opd::Read(i) => format!("k{i}.v + 1u64"),
            Opd::Lit => "7u64".to_string(),
        }
    }
}

fn codes(src: &str) -> Vec<String> {
    let res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ");
    let mut v: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| d.code.as_str().to_string())
        .collect();
    v.sort();
    v.dedup();
    v
}

#[test]
fn operands_are_evaluated_left_to_right_and_a_move_happens_at_its_evaluation_point_fb_v4_05() {
    let mut r = Rng(0x5EED_0005_E7A1);
    // [vi phạm, hợp lệ, đọc-rồi-move hợp lệ, move-rồi-đọc vi phạm, lồng, lời gọi, tuple]
    let mut tally = [0u32; 7];
    for case in 0..360 {
        let ops: Vec<Opd> = (0..3)
            .map(|_| match r.below(5) {
                0 | 1 => Opd::Move(r.below(3) as usize),
                2 | 3 => Opd::Read(r.below(3) as usize),
                _ => Opd::Lit,
            })
            .collect();
        let mut moved = [false; 3];
        let (mut bad, mut read_then_move, mut move_then_read) = (false, false, false);
        let mut read = [false; 3];
        for o in &ops {
            match *o {
                Opd::Move(i) => {
                    if moved[i] {
                        bad = true;
                    }
                    read_then_move |= read[i] && !moved[i];
                    moved[i] = true;
                }
                Opd::Read(i) => {
                    if moved[i] {
                        bad = true;
                        move_then_read = true;
                    }
                    read[i] = true;
                }
                Opd::Lit => {}
            }
        }
        let t: Vec<String> = ops.iter().map(|o| o.text()).collect();
        let (shape, expr) = match case % 3 {
            0 => (5, format!("sink3({}, {}, {})", t[0], t[1], t[2])),
            1 => (6, format!("sink(({}, {}, {}))", t[0], t[1], t[2])),
            _ => (4, format!("sink(({}, ({}, {})))", t[0], t[1], t[2])),
        };
        let src = format!(
            "▢ K {{ v: u64 }}\nƒ sink<T>(t: T) ! ∅ {{ }}\nƒ sink3<A, B, C>(a: A, b: B, c: C) ! ∅ {{ }}\nƒ main() → u64 ! ∅ {{\n  k0 ≔ K {{ v: 1u64 }};\n  k1 ≔ K {{ v: 2u64 }};\n  k2 ≔ K {{ v: 3u64 }};\n  {expr};\n  0u64\n}}\n"
        );
        let got = codes(&src);
        let want: Vec<String> = if bad {
            vec!["E0401".to_string()]
        } else {
            Vec::new()
        };
        assert_eq!(
            got, want,
            "#{case}: thứ tự đánh giá/move sai (mô hình: vi phạm = {bad})\n{src}"
        );
        tally[if bad { 0 } else { 1 }] += 1;
        tally[2] += u32::from(read_then_move && !bad);
        tally[3] += u32::from(move_then_read);
        tally[shape] += 1;
    }
    for (k, n) in [
        "vi phạm",
        "hợp lệ",
        "đọc rồi move hợp lệ",
        "move rồi đọc",
        "tuple lồng",
        "lời gọi 3 đối số",
        "tuple phẳng",
    ]
    .iter()
    .enumerate()
    {
        assert!(tally[k] >= 30, "bộ sinh quá ít ca `{n}`: {tally:?}");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// ORACLE GIÁ TRỊ LÚC CHẠY (V4-05, nợ của MUT_V4_05: 9 đột biến `is_read_only` SỐNG vì `check` không đổi phán quyết, chỉ thứ tự đọc/ghi lúc chạy).
// Chương trình ngẫu nhiên: ô nhớ `x`, `y`, `m[0..3]` (i64); biểu thức gồm đọc chỗ (`x`, `m[1usize]`, `m[bumpi(&!y)]`), lời gọi GHI (`bump(&!x)`:
// `*c ← (3·*c + 1) % 1000`, trả giá trị mới), phép cộng, phủ định, ép kiểu, chiếu trường tuple/mảng/struct vừa dựng. Đặt làm toán hạng của lời gọi,
// tuple, mảng, struct literal. MÔ HÌNH ĐỘC LẬP (Rust, không dùng gritc): đánh giá trái → phải theo văn bản, mỗi chỗ đọc ngay lúc gặp. Khẳng định: `check`
// XANH không E-mã, thông dịch MIR chạy `Normal` và trả ĐÚNG giá trị mô hình. Đột biến làm `is_read_only` lỏng ⇒ toán hạng chỗ không được chụp trước một
// biểu thức sau có ghi ⇒ giá trị lệch mô hình. Ca phân biệt (phủ): mô hình "LƯỜI" (chỗ đọc dời tới cuối danh sách anh em) cho giá trị KHÁC.

#[derive(Clone)]
enum Ex {
    Lit(i64),
    /// ô 0=`x` 1=`y` 2..4=`m[0usize..2usize]`
    Cell(usize),
    Bump(usize),
    /// `m[bumpi(&!c)]` (c ∈ {x, y})
    IdxM(usize),
    Add(Box<Ex>, Box<Ex>),
    Neg(Box<Ex>),
    Cast(Box<Ex>),
    /// `(a, b).i`
    TupP(Box<Ex>, Box<Ex>, usize),
    /// `[a, b][iusize]`
    ArrP(Box<Ex>, Box<Ex>, usize),
    /// `S { p: a, q: b, r: 0 }.q|p`
    StrP(Box<Ex>, Box<Ex>, usize),
}

const CELLS: [&str; 5] = ["x", "y", "m[0usize]", "m[1usize]", "m[2usize]"];

impl Ex {
    fn text(&self) -> String {
        match self {
            Ex::Lit(n) => format!("{n}i64"),
            Ex::Cell(c) => CELLS[*c].to_string(),
            Ex::Bump(c) => format!("bump(&!{})", CELLS[*c]),
            Ex::IdxM(c) => format!("m[bumpi(&!{})]", CELLS[*c]),
            Ex::Add(a, b) => format!("({} +% {})", a.text(), b.text()),
            Ex::Neg(a) => format!("(-{})", a.text()),
            Ex::Cast(a) => format!("({} as i64)", a.text()),
            Ex::TupP(a, b, i) => format!("({}, {}).{i}", a.text(), b.text()),
            Ex::ArrP(a, b, i) => format!("[{}, {}][{i}usize]", a.text(), b.text()),
            Ex::StrP(a, b, i) => format!(
                "S {{ p: {}, q: {}, r: 0i64 }}.{}",
                a.text(),
                b.text(),
                ["p", "q"][*i]
            ),
        }
    }
}

type St = [i64; 5];

fn bump(st: &mut St, c: usize) -> i64 {
    st[c] = st[c].wrapping_mul(3).wrapping_add(1).rem_euclid(1000);
    st[c]
}

/// `lazy == false`: mô hình chuẩn (trái → phải, đọc ngay). `lazy == true`: chỗ đọc của các toán hạng ANH EM bị dời tới sau cùng (chỉ để đo ca phân biệt).
fn eval(e: &Ex, st: &mut St, lazy: bool) -> i64 {
    match e {
        Ex::Lit(n) => *n,
        Ex::Cell(c) => st[*c],
        Ex::Bump(c) => bump(st, *c),
        Ex::IdxM(c) => {
            st[*c] = (st[*c] + 1) % 1000;
            st[2 + (st[*c] % 3) as usize]
        }
        Ex::Add(a, b) => {
            let v = eval_list(&[a, b], st, lazy);
            v[0].wrapping_add(v[1])
        }
        Ex::Neg(a) => eval(a, st, lazy).wrapping_neg(),
        Ex::Cast(a) => eval(a, st, lazy),
        Ex::TupP(a, b, i) | Ex::ArrP(a, b, i) | Ex::StrP(a, b, i) => {
            eval_list(&[a, b], st, lazy)[*i]
        }
    }
}

fn eval_list(es: &[&Ex], st: &mut St, lazy: bool) -> Vec<i64> {
    if !lazy {
        return es.iter().map(|e| eval(e, st, false)).collect();
    }
    // pha 1: toán hạng không phải chỗ chạy theo thứ tự; chỗ chỉ tính vị trí (và chạy hiệu ứng chỉ số của `m[bumpi(..)]`); pha 2: đọc các chỗ
    let mut slots: Vec<Result<i64, usize>> = Vec::new();
    for e in es {
        slots.push(match e {
            Ex::Cell(c) => Err(*c),
            Ex::IdxM(c) => {
                st[*c] = (st[*c] + 1) % 1000;
                Err(2 + (st[*c] % 3) as usize)
            }
            _ => Ok(eval(e, st, true)),
        });
    }
    slots
        .into_iter()
        .map(|s| s.unwrap_or_else(|c| st[c]))
        .collect()
}

fn gen_ex(r: &mut Rng, depth: u32) -> Ex {
    let leaf = depth == 0 || r.below(5) < 2;
    if leaf {
        return match r.below(10) {
            0 => Ex::Lit(r.below(9) as i64 + 1),
            1..=3 => Ex::Cell([0, 1, 3][r.below(3) as usize]),
            4..=6 => Ex::Bump([0, 1, 3][r.below(3) as usize]),
            _ => Ex::IdxM(r.below(2) as usize),
        };
    }
    let a = Box::new(gen_ex(r, depth - 1));
    let b = Box::new(gen_ex(r, depth - 1));
    match r.below(7) {
        0 | 1 => Ex::Add(a, b),
        2 => Ex::Neg(a),
        3 => Ex::Cast(a),
        4 => Ex::TupP(a, b, r.below(2) as usize),
        5 => Ex::ArrP(a, b, r.below(2) as usize),
        _ => Ex::StrP(a, b, r.below(2) as usize),
    }
}

const RT_PRELUDE: &str = "▢ S { p: i64, q: i64, r: i64 }
ƒ bump(c: &!i64) → i64 ! ∅ { *c ← (*c *% 3 +% 1) % 1000; *c }
ƒ bumpi(c: &!i64) → usize ! ∅ { *c ← (*c +% 1) % 1000; (*c % 3) as usize }
ƒ f3(p: i64, q: i64, r: i64) → i64 ! ∅ { p *% 1000003 +% q *% 1009 +% r }
ƒ tup(t: (i64, i64, i64)) → i64 ! ∅ { t.0 *% 1000003 +% t.1 *% 1009 +% t.2 }
ƒ tup2(t: (i64, (i64, i64))) → i64 ! ∅ { t.0 *% 1000003 +% t.1.0 *% 1009 +% t.1.1 }
ƒ arr(t: [i64; 3]) → i64 ! ∅ { t[0] *% 1000003 +% t[1] *% 1009 +% t[2] }
ƒ st(s: S) → i64 ! ∅ { s.p *% 1000003 +% s.q *% 1009 +% s.r }
";

fn mix(v: &[i64; 3]) -> i64 {
    v[0].wrapping_mul(1_000_003)
        .wrapping_add(v[1].wrapping_mul(1009))
        .wrapping_add(v[2])
}

fn run_value(src: &str) -> Result<(RunEnd, Option<String>), Vec<String>> {
    let mut res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options::default(),
    )
    .expect("đầu vào hợp lệ");
    let errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect();
    if !errs.is_empty() || !res.verdict.allows_output() {
        return Err(errs);
    }
    let rep = run_main(res.take_gated().expect("sản phẩm"));
    Ok((rep.end, rep.value))
}

#[test]
fn runtime_values_follow_the_left_to_right_model_fb_v4_05() {
    let mut r = Rng(0x5EED_0005_0B5E);
    let (mut distinguishing, mut shapes) = (0u32, [0u32; 5]);
    let n: usize = std::env::var("GT_EVAL_ORDER_PROGRAMS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(700);
    for case in 0..n {
        let ops: Vec<Ex> = (0..3).map(|_| gen_ex(&mut r, 2)).collect();
        let t: Vec<String> = ops.iter().map(Ex::text).collect();
        let shape = case % 5;
        let call = match shape {
            0 => format!("f3({}, {}, {})", t[0], t[1], t[2]),
            1 => format!("tup(({}, {}, {}))", t[0], t[1], t[2]),
            2 => format!("arr([{}, {}, {}])", t[0], t[1], t[2]),
            3 => format!("st(S {{ p: {}, q: {}, r: {} }})", t[0], t[1], t[2]),
            _ => format!("tup2(({}, ({}, {})))", t[0], t[1], t[2]),
        };
        let src = format!(
            "{RT_PRELUDE}ƒ main() → i64 ! ∅ {{\n  μx ≔ 5i64;\n  μy ≔ 7i64;\n  μm ≔ [11i64, 22i64, 33i64];\n  q ≔ {call};\n  q *% 31i64 +% x *% 17i64 +% y *% 13i64 +% m[0usize] *% 7i64 +% m[1usize] *% 5i64 +% m[2usize]\n}}\n"
        );
        let fin = |st: &St, v: [i64; 3]| -> i64 {
            mix(&v)
                .wrapping_mul(31)
                .wrapping_add(st[0].wrapping_mul(17))
                .wrapping_add(st[1].wrapping_mul(13))
                .wrapping_add(st[2].wrapping_mul(7))
                .wrapping_add(st[3].wrapping_mul(5))
                .wrapping_add(st[4])
        };
        let model = |lazy: bool| {
            let mut st: St = [5, 7, 11, 22, 33];
            let refs: Vec<&Ex> = ops.iter().collect();
            let v = eval_list(&refs, &mut st, lazy);
            fin(&st, [v[0], v[1], v[2]])
        };
        let want = model(false);
        distinguishing += u32::from(model(true) != want);
        shapes[shape] += 1;
        let (end, value) = match run_value(&src) {
            Ok(x) => x,
            Err(errs) => panic!(
                "#{case}: `check` ĐỎ ({errs:?}) trên chương trình hợp lệ theo mô hình\n{src}"
            ),
        };
        assert!(
            matches!(end, RunEnd::Normal),
            "#{case}: thông dịch không chạy bình thường: {end:?}\n{src}"
        );
        let got = value.expect("giá trị");
        let got = got
            .strip_prefix("Int(")
            .and_then(|i| i.split(',').next())
            .unwrap_or(&got)
            .to_string();
        assert_eq!(
            got,
            want.to_string(),
            "#{case}: giá trị lúc chạy lệch mô hình trái→phải (có thể đọc/ghi sai thứ tự)\n{src}"
        );
    }
    assert!(
        distinguishing >= n as u32 / 8,
        "bộ sinh quá ít ca phân biệt thứ tự: {distinguishing}/{n}"
    );
    assert!(shapes.iter().all(|&c| c as usize >= n / 6), "{shapes:?}");
}

/// V4-38e (đột biến `all → any` ở `stabilize`, sống ở lô đầu): giá trị kiểu hàm làm CALLEE được đọc TRƯỚC mọi đối số (semantics §3a), kể cả khi một đối số đứng sau gán lại chính nó
/// và đối số khác là literal/chỉ-đọc. Thông dịch MIR; `f` bị đọc lúc gọi (chụp thiếu) sẽ gọi `two` thay vì `one`.
#[test]
fn function_value_callee_is_read_before_later_arguments_v4_38e() {
    let prelude = "ƒ one(x: i64, y: i64) → i64 ! ∅ { x + y }\nƒ two(x: i64, y: i64) → i64 ! ∅ { x * 100i64 + y }\n";
    for (args, want) in [
        ("1i64, { f ← two; 2i64 }", 3),
        ("{ f ← two; 1i64 }, 2i64", 3),
        ("1i64, 2i64, { f ← two; 3i64 }", 6),
    ] {
        let params = if args.matches(',').count() == 2 { 3 } else { 2 };
        let defs = if params == 3 {
            "ƒ one(x: i64, y: i64, z: i64) → i64 ! ∅ { x + y + z }\nƒ two(x: i64, y: i64, z: i64) → i64 ! ∅ { x * 10000i64 + y * 100i64 + z }\n"
        } else {
            prelude
        };
        let src = format!("{defs}ƒ main() → i64 ! ∅ {{\n  μf ≔ one;\n  f({args})\n}}\n");
        let (end, value) = run_value(&src).unwrap_or_else(|e| panic!("check ĐỎ {e:?}\n{src}"));
        assert!(matches!(end, RunEnd::Normal), "{end:?}\n{src}");
        assert_eq!(
            value.as_deref(),
            Some(format!("Int({want}, I64)").as_str()),
            "callee phải được đọc trước đối số\n{src}"
        );
    }
}
