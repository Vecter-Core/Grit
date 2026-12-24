//! FB-PURX-2: bộ sinh hợp đồng có ghi. Ghi biến của hàm (`v ←`, `&!v`, qua `&!`) ⇒ phải E0902; chỉ ghi biến khai trong hợp đồng ⇒ `--checks=proven`
//! phải cho đúng kết quả của `--checks=all` (xoá nhầm một kiểm tra thì kết quả khác nhau).
use gt_driver::runner::run_main;
use gt_driver::{Options, check};
use gt_oblig::driver::Checks;
use gt_resolve::SourceInput;

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).expect("nhỏ")
    }
    fn expr(&mut self, vars: &[&str]) -> String {
        let v = vars[self.below(vars.len())];
        match self.below(4) {
            0 | 1 => v.to_owned(),
            2 => format!("{}u32", self.below(7)),
            _ => format!("({v} +% {}u32)", self.below(4)),
        }
    }
    fn cond(&mut self, vars: &[&str]) -> String {
        let op = ["<", "<=", "==", ">", ">="][self.below(5)];
        format!("{} {op} {}", self.expr(vars), self.expr(vars))
    }
    /// Khối hợp đồng ghi vào `target` (`t` là biến riêng của hợp đồng).
    fn contract(&mut self, vars: &[&str], target: &str) -> String {
        let mut all = vars.to_vec();
        all.push("t");
        let mut s = format!("{{ μt ≔ {}; ", self.expr(vars));
        for _ in 0..=self.below(3) {
            let e = self.expr(&all);
            match self.below(4) {
                0 => s += &format!("{target} ← {e}; "),
                1 => {
                    let c = self.cond(&all);
                    s += &format!("⎇ {c} {{ {target} ← {e}; }}; ");
                }
                2 => s += &format!("{{ e ≔ {e}; put(&!{target}, e); }}; "),
                _ => s += &format!("{{ e ≔ {e}; q ≔ &!{target}; *q ← e; }}; "),
            }
        }
        let c = self.cond(&["t", vars[vars.len() - 1]]);
        format!("{s}{c} }}")
    }
    fn program(&mut self, target: &str) -> String {
        let vw = ["v", "w"];
        let all = ["v", "w", "r"];
        let pre = match self.below(3) {
            0 => String::new(),
            1 => format!(" ⊳ {}", self.cond(&vw)),
            _ => format!(" ⊳ {}", self.contract(&vw, target)),
        };
        let post = self.contract(&["v", "w", "result"], target);
        let (b, c, d) = (self.cond(&all), self.below(7), self.below(7));
        let used = ["v - r", "r - w", "w - r", "r / (v - 1u32)"][self.below(4)];
        let body = ["v - w", "w - v", "v", "v / (w - 1u32)"][self.below(4)];
        format!(
            "ƒ put(p: &!u32, n: u32) ! ∅ {{ *p ← n; }}\n\
             ƒ f(μv: u32, w: u32) → u32 ! ∅{pre} ⊲ {post} {{ {body} }}\n\
             ƒ g(v: u32, w: u32) → u32 ! ∅ {{ r ≔ f(v, w); ⎇ {b} {{ {used} }} ⇝ {{ r }} }}\n\
             ƒ main() → u32 ! ∅ {{ g({c}u32, {d}u32) }}\n"
        )
    }
}

/// Mã lỗi, hoặc kết cục chạy bằng thông dịch.
fn outcome(src: &str, checks: Checks) -> (Vec<String>, String) {
    let mut res = check(
        &[SourceInput {
            name: "main.gt".to_string(),
            text: src.to_string(),
        }],
        &Options {
            checks,
            ..Options::default()
        },
    )
    .expect("check");
    let codes = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.level == gt_diag::Level::Error)
        .map(|d| format!("{} {}", d.code.as_str(), d.message))
        .collect();
    let end = match res.take_gated() {
        Some(art) => {
            let r = run_main(art);
            format!("{:?} {:?}", r.end, r.value)
        }
        None => "đỏ".to_owned(),
    };
    (codes, end)
}

#[test]
fn contracts_write_only_their_own_variables_and_proofs_agree_with_execution() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut finished, mut aborted) = (0, 0);
    for i in 0..400 {
        let outside = i % 4 == 0;
        let src = rng.program(if outside { "v" } else { "t" });
        let (codes, all) = outcome(&src, Checks::All);
        if outside {
            assert!(
                codes
                    .iter()
                    .any(|c| c.starts_with("E0902") && c.contains("ghi trạng thái qua `v`")),
                "{codes:?}\n{src}"
            );
            continue;
        }
        assert!(
            codes
                .iter()
                .all(|c| c.starts_with("E06") || c.starts_with("E0901")),
            "{codes:?}\n{src}"
        );
        assert_eq!(all, outcome(&src, Checks::Proven).1, "{src}");
        finished += usize::from(all.starts_with("Normal"));
        aborted += usize::from(all.starts_with("Aborted"));
    }
    assert!(
        finished > 40 && aborted > 40,
        "bộ sinh mất tác dụng: {finished} chạy xong, {aborted} abort"
    );
}
