//! FB-V4-06 (Gemini V4-06; mở rộng FB-V3-32): điều kiện bool dựng từ LITERAL (`true`/`false`) qua `¬ ∧ ∨ ⇒` không được làm MIR gấp nhánh/thân vòng chết:
//! mọi nhánh và thân vòng vẫn phải qua M6/M7/M8 (CFG giữ `switchInt` trên hằng; chỉ `completeness` gấp). Bộ sinh: cây điều kiện ngẫu nhiên với lá
//! `true`/`false`/`opq(true)`/`opq(false)` (`opq` = hàm đồng nhất để có lá không phải literal). Mô hình ĐỘC LẬP (không chạy checker): một nhánh/thân chứa vòng
//! vô hạn `⟳ { }` (không `div`) LUÔN là E0701 dù điều kiện là gì, nên MỌI chương trình sinh ra phải ĐỎ và có E0701; và `⟳ C { }` (không biến thể
//! suy được từ điều kiện bool) cũng E0701. Trước sửa: `¬literal`, vế literal của `∧ ∨ ⇒` và `⟳ literal` bị gấp thành `Goto` nên nhánh chết biến mất ⇒ XANH.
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

/// (văn bản, chỉ gồm literal, có `¬`, có `∧ ∨ ⇒`) của một cây điều kiện ngẫu nhiên
fn cond(r: &mut Rng, depth: u32) -> (String, bool, bool, bool) {
    let pick = if depth == 0 { 0 } else { r.below(6) };
    match pick {
        0 | 1 => match r.below(4) {
            0 => ("true".to_string(), true, false, false),
            1 => ("false".to_string(), true, false, false),
            2 => ("opq(true)".to_string(), false, false, false),
            _ => ("opq(false)".to_string(), false, false, false),
        },
        2 => {
            let (s, lit, _, bin) = cond(r, depth - 1);
            (format!("¬({s})"), lit, true, bin)
        }
        _ => {
            let (a, la, na, _) = cond(r, depth - 1);
            let (b, lb, nb, _) = cond(r, depth - 1);
            let op = ["∧", "∨", "⇒"][r.below(3) as usize];
            (format!("({a} {op} {b})"), la && lb, na || nb, true)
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
fn dead_branches_and_loop_bodies_under_literal_conditions_still_reach_the_termination_check_fb_v4_06()
 {
    let mut r = Rng(0x5EED_0006_BA11);
    // [chỉ literal, có ¬, có ∧∨⇒, nhánh then, nhánh else, vòng]
    let mut tally = [0u32; 6];
    for case in 0..240 {
        let (c, lit, has_not, has_bin) = cond(&mut r, 3);
        let (kind, body) = match case % 3 {
            0 => (3, format!("⎇ {c} {{ ⟳ {{ }} }}")),
            1 => (4, format!("⎇ {c} {{ }} ⇝ {{ ⟳ {{ }} }}")),
            _ => (5, format!("⟳ {c} {{ }}")),
        };
        let src =
            format!("ƒ opq(b: bool) → bool ! ∅ {{ b }}\nƒ main() → u32 ! ∅ {{ {body} 0u32 }}\n");
        let got = codes(&src);
        assert!(
            got.iter().any(|x| x == "E0701"),
            "#{case}: điều kiện `{c}` làm một nhánh/thân vòng biến mất khỏi M8 (mã đo được {got:?})\n{src}"
        );
        tally[kind] += 1;
        if lit {
            tally[0] += 1;
        }
        if has_not {
            tally[1] += 1;
        }
        if has_bin {
            tally[2] += 1;
        }
    }
    for (k, n) in [
        "chỉ literal",
        "có ¬",
        "có ∧ ∨ ⇒",
        "nhánh then",
        "nhánh else",
        "vòng",
    ]
    .iter()
    .enumerate()
    {
        assert!(tally[k] >= 20, "bộ sinh quá ít ca `{n}`: {tally:?}");
    }
}
