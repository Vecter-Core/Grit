//! FB-V4-05 (Gemini V4-05, kiểm độc lập Opus §17.1/§17.3): thứ tự đánh giá TRÁI → PHẢI và "move tại điểm đánh giá" (semantics §3a). Bộ sinh: ba biến `k0 k1 k2` kiểu `K`
//! (không `Copy`, trường `v: u64`), ba toán hạng ngẫu nhiên — `kI` (MOVE), `kI.v` (ĐỌC trường Copy), literal — đặt vào lời gọi 3 đối số, tuple phẳng hoặc tuple lồng.
//! Mô hình ĐỘC LẬP (Rust, không chạy checker): duyệt các toán hạng theo thứ tự văn bản; `kI` đã bị move rồi mà gặp `kI` hay `kI.v` ⇒ vi phạm. Khẳng định: có vi phạm ⇔
//! `gritc check` ĐỎ với E0401 (và KHÔNG mã lỗi nào khác); không vi phạm ⇔ XANH (không mã E nào). Trước sửa: `take(k, k.v + 1)` / `(k, k.v)` XANH (đọc sau move lọt: `is_read_only`
//! coi `Path` là chỉ-đọc nên `stabilize` không chụp toán hạng MOVE) và `(k.v, (k, 1))` ĐỎ oan (tuple trong dựng trước rồi mới đọc `k.v`).
use gt_driver::{Options, check};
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
