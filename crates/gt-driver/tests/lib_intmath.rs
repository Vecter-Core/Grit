#![cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::{
    Options, check,
    pipeline::{attestation, mir_dump},
};
use gt_resolve::SourceInput;

fn expected(x: u64, y: u64) -> String {
    let (mut a, mut b) = (x, y);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let lcm = x.checked_div(a).map_or(Some(0), |q| q.checked_mul(y));
    let ceil = (y != 0).then(|| x.div_ceil(y));
    let opt = |v: Option<u64>| v.map_or_else(|| "-".to_string(), |n| n.to_string());
    format!(
        "{} {} {} {} {} {} {} {} {}",
        x.isqrt(),
        a,
        x.abs_diff(y),
        u8::from(x.is_power_of_two()),
        opt(lcm),
        opt(ceil),
        opt(x.checked_next_multiple_of(y)),
        opt(x.checked_ilog2().map(u64::from)),
        opt(x.checked_ilog10().map(u64::from))
    )
}

#[test]
fn intmath_matches_rust() {
    let src = r#"
ƒ emit(out: &Cap<Out>, v: Option<u64>) ! {io} {
 out.write_str(" ");
 ⌥ v { Some(n) ↦ out.write_u64(n), None ↦ out.write_str("-") }
}
ƒ parse(s: &str) → u64 ! {div} {
 ⌥ s.parse_u64() { Ok(n) ↦ n, Err(_) ↦ core::abort("input") }
}
ƒ main() ! {io,div} {
 env ≔ root_env();
 out ≔ root_out();
 n ≔ env.arg_count();
 μi ≔ 1usize;
 ⟳ i < n ↓ n - i {
 x ≔ parse(env.arg(i));
 y ≔ parse(env.arg(i+1usize));
 out.write_u64(intmath::isqrt(x));
 out.write_str(" ");
 out.write_u64(intmath::gcd(x,y));
 out.write_str(" ");
 out.write_u64(intmath::abs_diff(x,y));
 out.write_str(⎇ intmath::is_power_of_two(x) { " 1" } ⇝ { " 0" });
 emit(&out,intmath::lcm(x,y));
 emit(&out,intmath::div_ceil(x,y));
 emit(&out,intmath::next_multiple_of(x,y));
 emit(&out,intmath::ilog2(x));
 emit(&out,intmath::ilog10(x));
 out.write_str("\n");
 i ← i+2usize;
 }
}
"#;
    let inputs = inputs(src);
    let res = check(&inputs, &Options::default()).unwrap();
    for d in &res.report.diagnostics {
        assert!(
            !d.code.as_str().starts_with('E'),
            "{} {}",
            d.code.as_str(),
            d.message
        );
    }
    let dir = lib_temp::TempDir::new("intmath");
    let exe = dir.join("math.exe");
    let art = res.open_gate().unwrap();
    let att = attestation(&res, &mir_dump(art));
    gt_driver::native::build_exe_profile(
        res.open_gate().unwrap(),
        &exe,
        false,
        &att,
        gt_codegen_llvm::Opt::Dev,
    )
    .unwrap();
    let edges = [
        0,
        1,
        2,
        3,
        4,
        9,
        10,
        11,
        1 << 63,
        u64::MAX - 1,
        u64::MAX,
        (u32::MAX as u64).pow(2),
    ];
    let mut pairs = Vec::new();
    for x in edges {
        for y in edges {
            pairs.push((x, y));
        }
    }
    let mut seed = 42u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed
    };
    for i in 0..5000 {
        pairs.push((next(), if i % 2 == 0 { next() } else { next() % 1000 }));
    }
    for batch in pairs.chunks(256) {
        let r = std::process::Command::new(&exe)
            .args(
                batch
                    .iter()
                    .flat_map(|(x, y)| [x.to_string(), y.to_string()]),
            )
            .output()
            .unwrap();
        assert!(r.status.success(), "{:?}", r);
        let output = String::from_utf8(r.stdout).unwrap();
        assert_eq!(output.lines().count(), batch.len());
        for (&(x, y), line) in batch.iter().zip(output.lines()) {
            assert_eq!(line, expected(x, y), "x={x}, y={y}");
        }
    }
}

fn inputs(src: &str) -> [SourceInput; 5] {
    [
        ("std.gt", include_str!("../../../lib/std/src/std.gt")),
        (
            "std_ord.gt",
            include_str!("../../../lib/std/src/std_ord.gt"),
        ),
        (
            "std_ord_int.gt",
            include_str!("../../../lib/std/src/std_ord_int.gt"),
        ),
        (
            "intmath.gt",
            include_str!("../../../lib/intmath/src/intmath.gt"),
        ),
        ("main.gt", src),
    ]
    .map(|(name, text)| SourceInput {
        name: name.into(),
        text: text.into(),
    })
}

#[test]
fn abs_diff_proves_progress() {
    for bound in [30, 29] {
        let src = format!(
            "ƒ step(x: u64, start: u64) ! ∅ ⊳ x <= 30u64 {{ μn ≔ start; ⟳ n > {bound}u64 ↓ n {{ n ← intmath::abs_diff(x, 30u64); }} }}"
        );
        let res = check(&inputs(&src), &Options::default()).unwrap();
        assert_eq!(res.verdict.allows_output(), bound == 30);
        if res.verdict.allows_output() {
            let report = res.checks_report.as_ref().unwrap();
            assert!(!report.kept.iter().any(|c| c.kind == "post"
                && c.status == "kept_not_proven"
                && (c.func == "intmath::abs_diff")));
        }
        assert_eq!(
            res.report
                .diagnostics
                .iter()
                .any(|d| d.code.as_str() == "E0702"),
            bound == 29
        );
    }
}
