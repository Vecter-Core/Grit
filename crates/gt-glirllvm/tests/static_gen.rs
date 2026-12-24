//! ADR-P2-02 Q8 bước S4 — bộ sinh `static_gen`: chương trình MỘT luồng có 3 static kiểm tra và 1–4 `■` (số nguyên, mảng, struct, `Atomic<u32>`, `Mutex<u32, L>` + `with` hằng),
//! khởi tạo phụ thuộc nhau qua hàm (có khi bắc cầu, có khi tới static khai SAU), `main` cập nhật/đọc; thỉnh thoảng một static có khởi tạo tràn số
//! (abort TRƯỚC `main`). Mỗi seed so BỐN đường: exe trực tiếp (MIR→LLVM) ≡ exe qua GLIR ≡ thông dịch GLIR ≡ thông dịch MIR; module GLIR qua verifier + IR Guard.
//! Seed abort có hai static abort KHÁC loại (`BAD` chờ `WAIT`, `ABAD` độc lập) ở vị trí ngẫu nhiên; loại abort dự kiến tính bằng luật §16 viết lại ở đây.
#[path = "../../gt-driver/tests/support/test_dir.rs"]
mod test_dir;
use test_dir::TestDir;

mod support;
use gt_driver::{Options, RunEnd, check};
use gt_resolve::SourceInput;
use support::{Built, build_both, glir_interp, same};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Int,
    Arr,
    Pt,
    Atom,
    Mtx,
}

struct Prog {
    src: String,
    /// loại abort dự kiến khi khởi tạo
    aborts: Option<&'static str>,
    kinds: Vec<Kind>,
    /// có static đọc một static khai SAU nó trong văn bản
    forward_dep: bool,
    /// có khởi tạo đọc static bắc cầu (qua hai hàm)
    transitive: bool,
}

fn make(seed: u64) -> Prog {
    let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    for _ in 0..4 {
        r.next();
    }
    let n = 1 + r.below(4) as usize;
    let kinds: Vec<Kind> = (0..n)
        .map(|_| match r.below(5) {
            0 => Kind::Int,
            1 => Kind::Arr,
            2 => Kind::Pt,
            3 => Kind::Atom,
            _ => Kind::Mtx,
        })
        .collect();
    // tên theo chỉ số tạo; thứ tự văn bản xáo trộn
    let mut text_order: Vec<usize> = (0..n).collect();
    for i in (1..n).rev() {
        let j = r.below(i as u64 + 1) as usize;
        text_order.swap(i, j);
    }
    let int_ids: Vec<usize> = (0..n).filter(|&i| kinds[i] == Kind::Int).collect();
    let mut decl: Vec<String> = vec![String::new(); n];
    let mut funcs = String::new();
    let mut forward_dep = false;
    let mut transitive = false;
    // phụ thuộc: Int/Atom khởi tạo bằng hàm đọc các Int có chỉ số NHỎ HƠN (không vòng)
    let dep_expr =
        |r: &mut Rng, i: usize, funcs: &mut String, fwd: &mut bool, tr: &mut bool| -> String {
            let lower: Vec<usize> = int_ids.iter().copied().filter(|&j| j < i).collect();
            let mut e = format!("{}u32", 1 + r.below(50));
            if !lower.is_empty() && r.below(3) != 0 {
                let j = lower[r.below(lower.len() as u64) as usize];
                if text_order.iter().position(|&x| x == j) > text_order.iter().position(|&x| x == i)
                {
                    *fwd = true;
                }
                if r.below(2) == 0 {
                    // bắc cầu: f{i} gọi h{i} đọc S{j}
                    funcs.push_str(&format!("ƒ h{i}() → u32 ! ∅ {{ S{j} +% 3u32 }}\n"));
                    e = "h".to_string() + &i.to_string() + "() +% " + &e;
                    *tr = true;
                } else {
                    e = format!("S{j} +% {e}");
                }
            }
            funcs.push_str(&format!("ƒ f{i}() → u32 ! ∅ {{ {e} }}\n"));
            format!("f{i}()")
        };
    for i in 0..n {
        decl[i] = match kinds[i] {
            Kind::Int => {
                let c = dep_expr(&mut r, i, &mut funcs, &mut forward_dep, &mut transitive);
                format!("■ S{i}: u32 ≔ {c};\n")
            }
            Kind::Arr => format!(
                "■ S{i}: [u32; 3] ≔ [{}u32, {}u32, {}u32];\n",
                r.below(100),
                r.below(100),
                r.below(100)
            ),
            Kind::Pt => format!(
                "■ S{i}: P ≔ P {{ a: {}u32, b: {}u64 }};\n",
                r.below(100),
                r.below(1000)
            ),
            Kind::Atom => {
                let c = dep_expr(&mut r, i, &mut funcs, &mut forward_dep, &mut transitive);
                format!("■ S{i}: Atomic<u32> ≔ Atomic::new({c});\n")
            }
            Kind::Mtx => format!(
                "■ S{i}: Mutex<u32, Lo> ≔ Mutex::new({}u32);\n",
                r.below(100)
            ),
        };
    }
    let aborts = r.below(8) == 0;
    let mut src = String::from(
        "// expect: pass\n#level(\"1\")\n▢ Lo { }\n▢ P { a: u32, b: u64 }\n⊐ Copy for P { }\nƒ addm(v: &!u32, n: u32) → u32 ! ∅ { *v ← *v +% n; *v }\nƒ big(x: u8) → u8 ! ∅ { x + x }\nƒ divi(x: u8) → u8 ! ∅ { 1u8 / x }\n",
    );
    src.push_str(&funcs);
    for &i in &text_order {
        src.push_str(&decl[i]);
    }
    let aborts = if aborts {
        let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
        let first = lines
            .iter()
            .position(|l| l.starts_with('■'))
            .unwrap_or(lines.len());
        for l in [
            "■ BAD: u8 ≔ big(WAIT);",
            "■ ABAD: u8 ≔ divi(0u8);",
            "■ WAIT: u8 ≔ big(100u8);",
        ] {
            let at = r.below((lines.len() - first + 1) as u64) as usize;
            lines.insert(first + at, l.into());
        }
        src = lines.join("\n") + "\n";
        // §16: chọn dòng khai SỚM NHẤT đã đủ phụ thuộc, lặp tới khi gặp dòng abort
        let mut waiting: Vec<&String> = lines
            .iter()
            .filter(|l| {
                ["■ BAD", "■ ABAD", "■ WAIT"]
                    .iter()
                    .any(|p| l.starts_with(p))
            })
            .collect();
        loop {
            let waits = waiting.iter().any(|l| l.starts_with("■ WAIT"));
            let k = waiting
                .iter()
                .position(|l| !(waits && l.starts_with("■ BAD")))
                .expect("luôn còn dòng sẵn sàng");
            let l = waiting.remove(k);
            if l.starts_with("■ BAD") {
                break Some("overflow");
            }
            if l.starts_with("■ ABAD") {
                break Some("div_by_zero");
            }
        }
    } else {
        None
    };
    // Khởi tạo hai lần làm tăng COUNT. Drop nhầm cuối main gây tràn.
    src.push_str(
        "▢ Watch { n: u8 }
⊐ Drop for Watch { ƒ drop(&!self) ! ∅ { self.n ← big(self.n); } }
■ WATCH: Watch ≔ Watch { n: 200u8 };
■ COUNT: Atomic<u32> ≔ Atomic::new(0u32);
ƒ tick() → u32 ! ∅ { COUNT.fetch_add(1u32, AtomicOrdering::SeqCst) }
■ ONCE: u32 ≔ tick();
",
    );
    // main: chuỗi biểu thức (không cần local mutable): a{k+1} = a{k} +% (…) với số học bao quanh u64
    src.push_str("ƒ main() → u64 ! {lock(Lo)} {\n  a0 ≔ WATCH.n as u64 +% ONCE as u64 +% COUNT.load(AtomicOrdering::SeqCst) as u64;\n");
    let mut k = 0;
    let mut step = |src: &mut String, e: String| {
        src.push_str(&format!("  a{} ≔ a{k} +% ({e});\n", k + 1));
        k += 1;
    };
    for (i, kind) in kinds.iter().enumerate().take(n) {
        match kind {
            Kind::Int => step(&mut src, format!("S{i} as u64")),
            Kind::Arr => {
                let idx = r.below(3);
                src.push_str(&format!("  i{i} ≔ {idx}usize;\n"));
                step(&mut src, format!("S{i}[i{i}] as u64"));
            }
            Kind::Pt => {
                src.push_str(&format!("  q{i} ≔ S{i};\n"));
                step(&mut src, format!("q{i}.b +% (S{i}.a as u64)"));
            }
            Kind::Atom => {
                let d = r.below(9);
                src.push_str(&format!(
                    "  o{i} ≔ S{i}.fetch_add({d}u32, AtomicOrdering::SeqCst);\n"
                ));
                step(
                    &mut src,
                    format!("(o{i} as u64) +% (S{i}.load(AtomicOrdering::SeqCst) as u64)"),
                );
            }
            Kind::Mtx => {
                let d = r.below(9);
                src.push_str(&format!("  m{i} ≔ S{i}.with(addm, {d}u32);\n"));
                step(&mut src, format!("m{i} as u64"));
            }
        }
    }
    if aborts.is_some() {
        // nhắc `ABAD` trước: thứ tự nhắc không được quyết định thứ tự khởi tạo
        step(&mut src, "ABAD as u64".into());
        step(&mut src, "BAD as u64".into());
    }
    src.push_str(&format!("  a{k}\n}}\n"));
    Prog {
        src,
        aborts,
        kinds,
        forward_dep,
        transitive,
    }
}

#[test]
fn static_programs_agree_on_four_paths() {
    let seeds: u64 = std::env::var("GT_STATIC_GEN_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    let dir = TestDir::new("gt-static-gen");
    let (mut compared, mut aborted, mut fwd, mut trans) = (0usize, 0usize, 0usize, 0usize);
    let mut overflow = 0usize;
    let mut with_kind = [0usize; 5];
    let mut statics_total = 0usize;
    let mut bad: Vec<String> = Vec::new();
    for seed in 1..=seeds {
        let p = make(seed);
        let res = match check(
            &[SourceInput {
                name: "main.gt".into(),
                text: p.src.clone(),
            }],
            &Options::default(),
        ) {
            Ok(r) => r,
            Err(e) => {
                bad.push(format!("seed {seed}: check lỗi {e:?}\n{}", p.src));
                continue;
            }
        };
        let Some(art) = res.open_gate() else {
            bad.push(format!("seed {seed}: cổng đóng\n{}", p.src));
            continue;
        };
        let b = match build_both(&res, art, &dir, &format!("g{seed}")) {
            Built::Ok(b) => b,
            Built::Skip(w) => {
                bad.push(format!("seed {seed}: không so được ({w})\n{}", p.src));
                continue;
            }
            Built::Bad(e) => {
                bad.push(format!("seed {seed}: lỗi đường GLIR: {e}\n{}", p.src));
                continue;
            }
        };
        let v = gt_glir::verify(&b.glir);
        if !v.is_empty() || !b.guard.is_empty() {
            bad.push(format!(
                "seed {seed}: verifier {v:?} / Guard {:?}\n{}",
                b.guard, p.src
            ));
            continue;
        }
        let stem = format!("g{seed}");
        let d = support::run(&dir, &stem, "d");
        let g = support::run(&dir, &stem, "g");
        if !same(&d, &g) {
            bad.push(format!(
                "seed {seed}: trực tiếp {d:?} ≠ qua GLIR {g:?}\n{}",
                p.src
            ));
            continue;
        }
        if let Some(i) = glir_interp(&b, Some(false))
            && !same(&i, &g)
        {
            bad.push(format!(
                "seed {seed}: thông dịch GLIR {i:?} ≠ exe {g:?}\n{}",
                p.src
            ));
            continue;
        }
        match support::mir_obs(art, 2_000_000) {
            support::MirRef::Run(m) => {
                let end = m.abort.map_or(RunEnd::Normal, RunEnd::Aborted);
                assert!(
                    m.status == Ok(if p.aborts.is_some() { 70 } else { 0 })
                        && end == g.end
                        && m.value == g.value,
                    "seed {seed}: MIR {end:?} {:?} ≠ exe {g:?}\n{}",
                    m.value,
                    p.src
                );
            }
            support::MirRef::Skip(e) => panic!("seed {seed}: MIR {e}\n{}", p.src),
        }
        let expect = p
            .aborts
            .map_or(RunEnd::Normal, |k| RunEnd::Aborted(k.into()));
        if g.end != expect {
            bad.push(format!(
                "seed {seed}: kết thúc {:?}, dự kiến {expect:?}\n{}",
                g.end, p.src
            ));
            continue;
        }
        compared += 1;
        aborted += usize::from(p.aborts.is_some());
        overflow += usize::from(p.aborts == Some("overflow"));
        fwd += usize::from(p.forward_dep);
        trans += usize::from(p.transitive);
        statics_total += b.glir.statics.len();
        for k in &p.kinds {
            with_kind[*k as usize] += 1;
        }
    }
    println!(
        "static_gen: {compared}/{seeds} seed so được; abort khởi tạo {aborted} ({overflow} tràn số); đọc static khai SAU {fwd}; phụ thuộc bắc cầu {trans}; số static trong module GLIR {statics_total}; theo loại [Int,Arr,Pt,Atom,Mtx] {with_kind:?}"
    );
    assert!(
        bad.is_empty(),
        "{} lệch/lỗi:\n{}",
        bad.len(),
        bad.join("\n----\n")
    );
    assert!(
        compared as u64 >= seeds.min(100),
        "so được quá ít: {compared}"
    );
    if seeds >= 100 {
        assert!(
            aborted >= 3
                && (1..aborted).contains(&overflow)
                && fwd >= 5
                && trans >= 3
                && with_kind.iter().all(|c| *c >= 5),
            "bộ sinh thiếu đa dạng"
        );
    }
}
