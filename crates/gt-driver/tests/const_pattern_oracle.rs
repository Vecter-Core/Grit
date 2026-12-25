//! Hằng làm pattern (edition 2, ADR-P2-18) — oracle vi sai. Chương trình ngẫu nhiên viết HAI lần: một bản pattern dùng tên hằng (trần, qua module, hằng tính từ hằng),
//! một bản pattern dùng literal mang cùng giá trị. Hai bản phải cho CÙNG phán quyết; bản hằng được nhận thì kết quả trên mọi đầu vào phải khớp mô hình Rust độc lập.
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// (tên viết ở bản hằng, literal tương đương, giá trị)
struct K {
    name: String,
    lit: String,
    value: i64,
}

/// Hằng `i8` với nhiều cách khai: literal, hằng khác ± literal, tích, phủ định, trong module.
fn consts(r: &mut Rng) -> (String, Vec<K>) {
    let (mut top, mut inner) = (String::new(), String::new());
    let mut ks: Vec<K> = Vec::new();
    for i in 0..6 {
        let (expr, value) = match (r.below(4), ks.iter().position(|k| !k.name.contains("::"))) {
            (1, Some(j)) => {
                let d = r.below(3) as i64;
                (format!("{} + {d}i8", ks[j].name), ks[j].value + d)
            }
            (2, Some(j)) => (format!("-{}", ks[j].name), -ks[j].value),
            (3, _) => {
                let (a, b) = (r.below(3) as i64, r.below(3) as i64 - 1);
                (format!("{a}i8 * {b}i8"), a * b)
            }
            _ => {
                let v = r.below(7) as i64 - 3;
                (format!("{v}i8"), v)
            }
        };
        let name = if r.below(4) == 0 {
            inner.push_str(&format!("  ◈ □ M{i}: i8 ≔ {}i8;\n", value));
            format!("m::M{i}")
        } else {
            top.push_str(&format!("□ K{i}: i8 ≔ {expr};\n"));
            format!("K{i}")
        };
        ks.push(K {
            name,
            lit: format!("{value}i8"),
            value,
        });
    }
    (format!("▦ m {{\n{inner}}}\n{top}"), ks)
}

/// (văn bản bản hằng, văn bản bản literal, tập giá trị khớp; `None` = mọi giá trị)
fn part(r: &mut Rng, ks: &[K]) -> (String, String, Option<Vec<i64>>) {
    match r.below(3) {
        0 => ("_".into(), "_".into(), None),
        n => {
            let picks: Vec<&K> = (0..n).map(|_| &ks[r.below(6) as usize]).collect();
            (
                picks
                    .iter()
                    .map(|k| k.name.clone())
                    .collect::<Vec<_>>()
                    .join(" | "),
                picks
                    .iter()
                    .map(|k| k.lit.clone())
                    .collect::<Vec<_>>()
                    .join(" | "),
                Some(picks.iter().map(|k| k.value).collect()),
            )
        }
    }
}

fn program(seed: u64) -> (String, String, u64) {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let (decls, ks) = consts(&mut r);
    let last_wild = r.below(5) != 0;
    let n = 1 + r.below(4) as usize;
    let (mut named, mut lits, mut arms) = (String::new(), String::new(), Vec::new());
    for k in 0..n {
        let a = part(&mut r, &ks);
        let b = part(&mut r, &ks);
        let res = 10 + k as u64 * 7;
        named.push_str(&format!("    (Some({}), {}) ↦ {res}u64,\n", a.0, b.0));
        lits.push_str(&format!("    (Some({}), {}) ↦ {res}u64,\n", a.1, b.1));
        arms.push((a.2, b.2, res));
    }
    let tail = if last_wild {
        "    _ ↦ 1u64,\n"
    } else {
        "    (None, _) ↦ 1u64,\n"
    };
    let build = |body: &str| {
        format!(
            "{decls}ƒ f(x: Option<i8>, y: i8) → u64 ! ∅ {{\n  ⌥ (x, y) {{\n{body}{tail}  }}\n}}\nƒ main() → u64 ! ∅ {{\n  μacc ≔ 0u64;\n  μx ≔ -7i8;\n  ⟳ x < 7i8 ↓ 7i8 - x {{\n    μy ≔ -7i8;\n    ⟳ y < 7i8 ↓ 7i8 - y {{\n      acc ← acc *% 31u64 +% f(Some(x), y);\n      y ← y + 1i8;\n    }}\n    x ← x + 1i8;\n  }}\n  acc +% f(None, 0i8)\n}}\n"
        )
    };
    let hit = |set: &Option<Vec<i64>>, v: i64| set.as_ref().is_none_or(|s| s.contains(&v));
    let mut acc = 0u64;
    for x in -7..7i64 {
        for y in -7..7i64 {
            let res = arms
                .iter()
                .find(|a| hit(&a.0, x) && hit(&a.1, y))
                .map_or(1, |a| a.2);
            acc = acc.wrapping_mul(31).wrapping_add(res);
        }
    }
    (build(&named), build(&lits), acc.wrapping_add(1))
}

/// (mã lỗi, kết quả chạy nếu không lỗi)
fn run(src: &str) -> (Vec<String>, Option<u64>) {
    let opts = Options {
        edition: 2,
        ..Options::default()
    };
    let mut res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &opts,
    )
    .expect("đầu vào hợp lệ");
    let mut errs: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| d.code.as_str().to_string())
        .collect();
    errs.sort();
    errs.dedup();
    if !errs.is_empty() {
        return (errs, None);
    }
    let art = res.take_gated().expect("cổng mở");
    let r = gt_driver::runner::run_main(art);
    assert_eq!(r.end, RunEnd::Normal, "thông dịch {:?}\n{src}", r.end);
    let v = r.value.expect("giá trị");
    let v = v.strip_prefix("Int(").unwrap_or(&v);
    (
        errs,
        v.split(',').next().and_then(|s| s.trim().parse().ok()),
    )
}

#[test]
fn constant_patterns_behave_like_the_literals_they_name() {
    let (mut accepted, mut rejected) = (0usize, 0usize);
    for seed in 1..=150u64 {
        let (named, lits, want) = program(seed);
        let (a, b) = (run(&named), run(&lits));
        assert_eq!(a, b, "#{seed}: bản hằng khác bản literal\n{named}\n{lits}");
        if a.0.is_empty() {
            assert_eq!(a.1, Some(want), "#{seed}: chọn nhánh sai\n{named}");
            accepted += 1;
        } else {
            assert_eq!(a.0, ["E0305"], "#{seed}: lỗi ngoài dự kiến\n{named}");
            rejected += 1;
        }
    }
    assert!(
        accepted >= 90 && rejected >= 10,
        "{accepted} nhận / {rejected} đỏ"
    );
}
