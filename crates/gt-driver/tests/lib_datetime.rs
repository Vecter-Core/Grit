//! Lịch Gregory tính từ đầu năm bằng chu kỳ 400 năm, đối chiếu MIR và LLVM.
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::{Options, RunEnd, check, runner::run_main};
use gt_resolve::SourceInput;

fn model(y: i64, m: usize, d: i64) -> (i64, i64) {
    let leap = |n: i64| n % 4 == 0 && (n % 100 != 0 || n % 400 == 0);
    let months = [
        31,
        28 + i64::from(leap(y)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut z = (y.div_euclid(400) - 5) * 146097 + 10957;
    for n in 0..y.rem_euclid(400) {
        z += 365 + i64::from(leap(n));
    }
    (
        z + months[..m - 1].iter().sum::<i64>() + d - 1,
        months[m - 1],
    )
}
fn format_checks(y: i64, m: usize, d: i64, time: i64) -> String {
    let secs = model(y, m, d).0 * 86400 + time;
    let expected = format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        time / 60 % 60,
        time % 60
    );
    format!(
        r#"ƒ formatted() → bool ! {{mem}} {{
 ar ≔ Arena::new();
 μout ≔ Vec::new(&ar);
 out.push(255u8);
 t ≔ ⌥ datetime::from_unix({secs}i64) {{ Some(v) ↦ v, None ↦ {{ ⏎ false; }} }};
 ⎇ ¬datetime::format_iso_into(&!out,t) ∨ out.len()!=21usize {{ ⏎ false; }} ⇝ {{ }}
 ⎇ out.as_slice()[0usize]!=255u8 {{ ⏎ false; }} ⇝ {{ }}
 bytes_ ≔ out.as_slice();
 b ≔ &bytes_[1usize..21usize];
 μi ≔ 0usize;
 ⟳ i < 20usize ↓ 20usize - i {{
   ⎇ b[i]!="{expected}".as_bytes()[i] {{ ⏎ false; }} ⇝ {{ }}
   i ← i + 1usize;
 }}
 ⌥ Text::from_utf8(&ar,b) {{ Some(v) ↦ datetime::parse_iso(v.as_str())==Some(t), None ↦ false }}
}}
ƒ rejected(secs:i64) → bool ! {{mem}} {{
 ar ≔ Arena::new();
 μout ≔ Vec::new(&ar);
 out.push(255u8);
 t ≔ ⌥ datetime::from_unix(secs) {{ Some(v) ↦ v, None ↦ {{ ⏎ false; }} }};
 ¬datetime::format_iso_into(&!out,t) ∧ out.len()==1usize ∧ out.as_slice()[0usize]==255u8
}}
"#
    )
}

fn verify(src: String) {
    let inputs = [
        SourceInput {
            name: "datetime.gt".into(),
            text: include_str!("../../../lib/datetime/src/datetime.gt").into(),
        },
        SourceInput {
            name: "main.gt".into(),
            text: src,
        },
    ];
    let mut res = check(&inputs, &Options::default()).unwrap();
    for d in &res.report.diagnostics {
        assert!(
            !d.code.as_str().starts_with('E'),
            "{} {}",
            d.code.as_str(),
            d.message
        );
    }
    assert!(res.verdict.allows_output());
    assert_eq!(res.verdict, gt_driver::Verdict::Green);
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = attestation(&res, &mir_dump(res.open_gate().unwrap()));
        let dir = lib_temp::TempDir::new("datetime");
        let exe = dir.join("all.exe");
        gt_driver::native::build_exe_profile(
            res.open_gate().unwrap(),
            &exe,
            true,
            &att,
            gt_codegen_llvm::Opt::Dev,
        )
        .unwrap();
        let run =
            gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(30)));
        assert_eq!(run.end, RunEnd::Normal);
        assert_eq!(run.value.unwrap().trim(), "0");
    }
    let run = run_main(res.take_gated().unwrap());
    assert_eq!(run.end, RunEnd::Normal);
    assert!(
        run.value.as_deref().unwrap().starts_with("Int(0,"),
        "{:?}",
        run.value
    );
}

#[test]
fn datetime_matches_rust() {
    assert_eq!(model(1970, 1, 1).0, 0);
    let bad = [
        "2023-13-01",
        "2023-04-31",
        "2023-00-01",
        "2023-01-00",
        "1900-02-29",
        "2023-02-29",
        "2024-01-01T24:00:00Z",
        "2024-01-01T12:60:00Z",
        "2024-01-01T12:00:60Z",
        "2024-01-01T12:00:00",
        "2024-01-01T12:00:00z",
        "2024-01-01T12:00:00Zx",
        "２０２４-01-01",
        "١24-01-01",
        "2024/01/01",
        "2024-1-01",
        "2024-01-1",
        "",
        "2024-01-01 ",
        "2024-01-01 12:00:00Z",
        "2024-01-01T12.00:00Z",
        "2024-01-01T12:00:0xZ",
        "2024-0x-01",
    ];
    let names = [
        "Date::new",
        "DateTime::new",
        "year",
        "month",
        "day",
        "date",
        "hour",
        "minute",
        "second",
        "days_from_civil",
        "civil_from_days",
        "weekday",
        "add_days",
        "diff_days",
        "from_unix",
        "to_unix",
        "parse_iso",
        "days_in_month",
        "is_leap",
        "cmp",
    ];
    let mut hits = [0; 20];
    let mut seed = 371u64;
    let mut draw = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed >> 16
    };
    for i in 0..32 {
        let y = (draw() % 2000001) as i64 - 1000000;
        let m = 1 + draw() as usize % 12;
        let d = 1 + draw() as i64 % model(y, m, 1).1;
        let fy = match i {
            0 => 0,
            1 => 9999,
            _ => (draw() % 10000) as i64,
        };
        let fm = 1 + draw() as usize % 12;
        let fd = 1 + draw() as i64 % model(fy, fm, 1).1;
        let mut src = format_checks(fy, fm, fd, draw() as i64 % 86400);
        for (j, (y, m, d)) in [
            (y, m, d),
            (1970, 1, 1),
            (2000, 2, 29),
            (0, 3, 1),
            (-1, 12, 31),
            (-1000000, 1, 1),
            (1000000, 12, 31),
            (1969, 12, 31),
        ]
        .into_iter()
        .enumerate()
        {
            let (z, len) = model(y, m, d);
            let time = if j == 7 { 86399 } else { draw() as i64 % 86400 };
            let (h, mi, s) = (time / 3600, time / 60 % 60, time % 60);
            let secs = z * 86400 + time;
            let iso = if (0..10000).contains(&y) {
                format!(
                    r#"datetime::parse_iso("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z") == Some(t) ∧ datetime::parse_iso("{y:04}-{m:02}-{d:02}") == datetime::from_unix({}i64)"#,
                    z * 86400
                )
            } else {
                "true".into()
            };
            src += &format!(
                r#"ƒ case{j}() → bool ! ∅ {{
 a ≔ ⌥ datetime::Date::new({y}i64,{m}u32,{d}u32) {{ Some(v) ↦ v, None ↦ {{ ⏎ false; }} }};
 t ≔ ⌥ datetime::DateTime::new(a,{h}u32,{mi}u32,{s}u32) {{ Some(v) ↦ v, None ↦ {{ ⏎ false; }} }};
 b ≔ ⌥ datetime::civil_from_days(0i64) {{ Some(v) ↦ v, None ↦ {{ ⏎ false; }} }};
 n ≔ ⌥ datetime::days_from_civil({y}i64,{m}u32,{d}u32) {{ Some(v) ↦ v, None ↦ {{ ⏎ false; }} }};
 a.year()=={y}i64 ∧ a.month()=={m}u32 ∧ a.day()=={d}u32 ∧ t.date()==a ∧ t.hour()=={h}u32 ∧ t.minute()=={mi}u32 ∧ t.second()=={s}u32
 ∧ n=={z}i64 ∧ datetime::civil_from_days(n)==Some(a) ∧ datetime::weekday(a)=={w}u32 ∧ datetime::diff_days(a,b)==n ∧ datetime::add_days(b,n)==Some(a)
 ∧ a.cmp(&b)==Ordering::{ord:?} ∧ datetime::from_unix({secs}i64)==Some(t) ∧ datetime::to_unix(t)==Some({secs}i64)
 ∧ datetime::is_leap({y}i64)=={leap} ∧ datetime::days_in_month({y}i64,{m}u32)==Some({len}u32) ∧ {iso}
}}
"#,
                w = (z + 3).rem_euclid(7),
                ord = z.cmp(&0),
                leap = model(y, 2, 1).1 == 29
            );
        }
        src += &format!(
            r#"ƒ main() → u64 ! {{mem}} {{
 ⎇ ¬formatted() ∨ ¬rejected(-62167219201i64) ∨ ¬rejected(253402300800i64) {{ ⏎ 4u64; }} ⇝ {{ }}
 lo ≔ 0i64 - 9223372036854775807i64 - 1i64;
 hi ≔ 9223372036854775807i64;
 base ≔ ⌥ datetime::civil_from_days(1i64) {{ Some(v) ↦ v, None ↦ {{ ⏎ 2u64; }} }};
 ⎇ case0() ∧ case1() ∧ case2() ∧ case3() ∧ case4() ∧ case5() ∧ case6() ∧ case7()
 ∧ ¬datetime::parse_iso("{}").is_some() ∧ ¬datetime::days_from_civil(1900i64,2u32,29u32).is_some()
 ∧ ¬datetime::Date::new(1000001i64,1u32,1u32).is_some() ∧ ¬datetime::days_in_month(-1000001i64,1u32).is_some()
 ∧ ¬datetime::civil_from_days({}i64).is_some() ∧ ¬datetime::civil_from_days({}i64).is_some()
 ∧ ¬datetime::add_days(base,hi).is_some() ∧ ¬datetime::add_days(base,lo).is_some()
 ∧ ¬datetime::from_unix(lo).is_some() ∧ ¬datetime::from_unix(hi).is_some() {{ 0u64 }} ⇝ {{ 1u64 }}
}}"#,
            bad[i % bad.len()],
            model(-1000000, 1, 1).0 - 1,
            model(1000000, 12, 31).0 + 1
        );
        for (k, name) in names.iter().enumerate() {
            hits[k] += usize::from(src.contains(&format!("{name}(")));
        }
        verify(src);
    }
    assert!(hits.iter().all(|&n| n >= 30));
}
