//! Oracle Rust cho các hàm thư viện thêm cùng apps/logstat: datetime::parse_rfc3339,
//! numfmt::ratio_into, strutil::{glob_match, byte_char_count, pad_*_bytes_into},
//! csv::column_index, collections::percentile.
//! Khi tắt llvm chạy check và MIR cho nhóm thuần; khi bật llvm chạy thêm exe cho mọi ca.
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::{Options, RunEnd, check, runner::run_main};
use gt_resolve::SourceInput;

const SOURCES: [(&str, &str); 8] = [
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
        "strutil.gt",
        include_str!("../../../lib/strutil/src/strutil.gt"),
    ),
    (
        "numfmt.gt",
        include_str!("../../../lib/numfmt/src/numfmt.gt"),
    ),
    (
        "datetime.gt",
        include_str!("../../../lib/datetime/src/datetime.gt"),
    ),
    ("csv.gt", include_str!("../../../lib/csv/src/csv.gt")),
    (
        "collections.gt",
        include_str!("../../../lib/collections/src/collections.gt"),
    ),
];

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

fn run(name: &str, src: &str, pure: bool) {
    let mut inputs: Vec<SourceInput> = SOURCES
        .iter()
        .map(|(n, t)| SourceInput {
            name: (*n).to_string(),
            text: (*t).to_string(),
        })
        .collect();
    inputs.push(SourceInput {
        name: "main.gt".into(),
        text: src.to_string(),
    });
    let mut res = check(&inputs, &Options::default()).expect("đầu vào hợp lệ");
    let codes: Vec<String> = res
        .report
        .diagnostics
        .iter()
        .filter(|d| d.code.as_str().starts_with('E'))
        .map(|d| format!("{}: {}", d.code.as_str(), d.message))
        .collect();
    assert!(codes.is_empty(), "{name}: gritc từ chối: {codes:?}\n{src}");
    assert!(res.verdict.allows_output(), "{name}: cổng đóng");
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let dir = lib_temp::TempDir::new(name);
        let att = {
            let art = res.open_gate().expect("cổng mở");
            attestation(&res, &mir_dump(art))
        };
        let exe = dir.join("t.exe");
        gt_driver::native::build_exe_profile(
            res.open_gate().expect("cổng"),
            &exe,
            true,
            &att,
            gt_codegen_llvm::Opt::Dev,
        )
        .unwrap_or_else(|e| panic!("{name}: backend lỗi: {e}"));
        let r = gt_driver::native::run_exe_timeout(&exe, Some(std::time::Duration::from_secs(60)));
        assert_eq!(r.end, RunEnd::Normal, "{name}: exe {:?}", r.end);
        let got: Option<u64> = r.value.as_deref().and_then(|v| v.trim().parse().ok());
        assert_eq!(got, Some(0), "{name}: ca hỏng đầu tiên (exe)\n{src}");
    }
    if pure {
        let r = run_main(res.take_gated().expect("cổng mở"));
        assert_eq!(r.end, RunEnd::Normal, "{name}: MIR {:?}", r.end);
        let got = r.value.as_deref().unwrap_or_default();
        assert!(
            got.starts_with("Int(0,"),
            "{name}: ca hỏng đầu tiên (MIR) {got}\n{src}"
        );
    }
}

/// `main` trả 0 nếu mọi điều kiện đúng, ngược lại số thứ tự (từ 1) của điều kiện sai.
/// Chia thành nhiều hàm để không vượt giới hạn cỡ hàm.
fn program(effects: &str, checks: &[(String, String)]) -> String {
    let mut src = String::new();
    let mut calls = String::new();
    for (i, (setup, cond)) in checks.iter().enumerate() {
        src += &format!("ƒ c{i}() → bool ! {effects} {{ {setup} {cond} }}\n");
        calls += &format!("⎇ ¬c{i}() {{ ⏎ {}u64; }} ⇝ {{ }}\n", i + 1);
    }
    src + &format!("ƒ main() → u64 ! {effects} {{ {calls} 0u64 }}\n")
}

#[test]
fn percentile_oracle() {
    let mut rng = Rng(11);
    let mut checks = Vec::new();
    for case in 0..40 {
        let n = 1 + rng.below(12) as usize;
        let mut v: Vec<u64> = (0..n).map(|_| rng.below(1000)).collect();
        v.sort_unstable();
        let pct = match case {
            0 => 0,
            1 => 100,
            2 => 101,
            _ => rng.below(101),
        };
        let list = v.iter().map(|x| format!("{x}u64")).collect::<Vec<_>>();
        let want = if pct > 100 {
            "None ↦ true, Some(_) ↦ false".to_string()
        } else {
            let rank = (pct as usize * n).div_ceil(100).max(1);
            format!("Some(x) ↦ x == {}u64, None ↦ false", v[rank - 1])
        };
        checks.push((
            format!("a ≔ [{}];", list.join(", ")),
            format!("⌥ collections::percentile(&a, {pct}u32) {{ {want} }}"),
        ));
    }
    run("percentile", &program("∅", &checks), true);
}

fn glob(s: &[char], p: &[char]) -> bool {
    match p.first() {
        None => s.is_empty(),
        Some('*') => (0..=s.len()).any(|i| glob(&s[i..], &p[1..])),
        Some('?') => !s.is_empty() && glob(&s[1..], &p[1..]),
        Some(c) => s.first() == Some(c) && glob(&s[1..], &p[1..]),
    }
}

#[test]
fn glob_and_char_count_oracle() {
    let mut rng = Rng(12);
    let mut checks = vec![];
    let mut hits = 0;
    for _ in 0..150 {
        let mut word = |abc: &[char], max: u64| -> String {
            (0..rng.below(max))
                .map(|_| abc[rng.below(abc.len() as u64) as usize])
                .collect()
        };
        let s = word(&['a', 'b', 'ệ', '🦀'], 7);
        let p = word(&['a', 'b', 'ệ', '🦀', '*', '*', '?'], 6);
        let chars = |x: &str| x.chars().collect::<Vec<_>>();
        let want = glob(&chars(&s), &chars(&p));
        hits += usize::from(want);
        checks.push((
            String::new(),
            format!(
                "strutil::glob_match({s:?}, {p:?}) == {want} ∧ strutil::byte_char_count({s:?}.as_bytes()) == {}usize",
                s.chars().count()
            ),
        ));
    }
    assert!((20..130).contains(&hits), "bộ sinh lệch: {hits}");
    run("glob", &program("∅", &checks), true);
}

/// Giây Unix theo cách đếm ngày trực tiếp, không dùng công thức của thư viện.
fn unix(y: i64, mo: u32, d: u32, seconds: i64) -> i64 {
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let month = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut days: i64 = (1970..y).map(|k| if leap(k) { 366 } else { 365 }).sum();
    days -= (y..1970)
        .map(|k| if leap(k) { 366 } else { 365 })
        .sum::<i64>();
    days += month[..mo as usize - 1].iter().sum::<i64>();
    days += i64::from(mo > 2 && leap(y)) + i64::from(d) - 1;
    days * 86400 + seconds
}

#[test]
fn parse_rfc3339_oracle() {
    let mut rng = Rng(13);
    let mut checks = Vec::new();
    for case in 0..80 {
        let y = 1896 + rng.below(250) as i64;
        let mo = 1 + rng.below(12) as u32;
        let d = 1 + rng.below(28) as u32;
        let (h, mi, s) = (rng.below(24), rng.below(60), rng.below(60));
        let (oh, om) = (rng.below(24), rng.below(60));
        let off = (oh * 3600 + om * 60) as i64;
        let date = format!("{y:04}-{mo:02}-{d:02}");
        let sep = ['T', 't', ' '][case % 3];
        let (text, secs) = match case % 6 {
            0 => (date, 0),
            1 => (
                format!("{date}{sep}{h:02}:{mi:02}"),
                (h * 3600 + mi * 60) as i64,
            ),
            2 => (
                format!("{date}{sep}{h:02}:{mi:02}:{s:02}Z"),
                (h * 3600 + mi * 60 + s) as i64,
            ),
            3 => (
                format!("{date}{sep}{h:02}:{mi:02}:{s:02}.125+{oh:02}:{om:02}"),
                (h * 3600 + mi * 60 + s) as i64 - off,
            ),
            4 => (
                format!("{date}{sep}{h:02}:{mi:02}-{oh:02}:{om:02}"),
                (h * 3600 + mi * 60) as i64 + off,
            ),
            _ => (
                format!("{date}{sep}{h:02}:{mi:02}:{s:02}"),
                (h * 3600 + mi * 60 + s) as i64,
            ),
        };
        checks.push((
            String::new(),
            format!(
                "⌥ datetime::parse_rfc3339({text:?}) {{ Some(t) ↦ ⌥ datetime::to_unix(t) {{ Some(x) ↦ x == {}i64, None ↦ false }}, None ↦ false }}",
                unix(y, mo, d, secs)
            )
            .replace("== -", "== 0i64 - "),
        ));
    }
    for bad in [
        "",
        "2026-13-01",
        "2026-02-29",
        "2026-01-01T",
        "2026-01-01T24:00",
        "2026-01-01T10",
        "2026-01-01T10:60",
        "2026-01-01X10:00",
        "2026-01-01T10:00:00.",
        "2026-01-01T10:00:00+7:00",
        "2026-01-01T10:00:00+24:00",
        "2026-01-01T10:00Zx",
        "2026-01-01T10:00:5",
        "2026/01/01",
    ] {
        checks.push((
            String::new(),
            format!("datetime::parse_rfc3339({bad:?}).is_none()"),
        ));
    }
    run("rfc3339", &program("∅", &checks), true);
}

/// Thập phân của num/den làm tròn hoà về chẵn, sinh từng chữ số bằng chia tay.
fn ratio(num: u64, den: u64, digits: u32) -> String {
    let den = u128::from(den);
    let mut whole = u128::from(num) / den;
    let mut rest = u128::from(num) % den;
    let mut frac = Vec::new();
    for _ in 0..digits {
        rest *= 10;
        frac.push((rest / den) as u8);
        rest %= den;
    }
    let last_odd = frac.last().map_or(whole % 2 == 1, |d| d % 2 == 1);
    if rest * 2 > den || (rest * 2 == den && last_odd) {
        let mut carry = true;
        for d in frac.iter_mut().rev() {
            if carry {
                carry = *d == 9;
                *d = (*d + 1) % 10;
            }
        }
        whole += u128::from(carry);
    }
    let tail: String = frac.iter().map(|d| char::from(b'0' + d)).collect();
    if tail.is_empty() {
        whole.to_string()
    } else {
        format!("{whole}.{tail}")
    }
}

fn expect_bytes(build: &str, want: &str) -> (String, String) {
    (
        format!("μar ≔ Arena::new(); μv ≔ Vec::new(&ar); v.push(35u8); {build}"),
        format!("v.as_slice().equals({:?}.as_bytes())", format!("#{want}")),
    )
}

#[test]
fn vec_writers_oracle() {
    let mut rng = Rng(14);
    let mut checks = Vec::new();
    for case in 0..40 {
        let (num, den, digits) = match case {
            0 => (u64::MAX, 1, 18),
            1 => (u64::MAX, u64::MAX - 1, 18),
            2 => (1, 8, 2),
            3 => (3, 8, 2),
            4 => (5, 2, 0),
            5 => (999_999, 1_000_000, 3),
            _ => (
                rng.below(1_000_000),
                1 + rng.below(1000),
                rng.below(7) as u32,
            ),
        };
        checks.push(expect_bytes(
            &format!(
                "numfmt::ratio_into(&!v, {num}u64, {den}u64, {digits}u32, numfmt::default_spec());"
            ),
            &ratio(num, den, digits),
        ));
    }
    checks.push(expect_bytes(
        "a ≔ numfmt::ratio_into(&!v, 1u64, 0u64, 2u32, numfmt::default_spec()); b ≔ numfmt::ratio_into(&!v, 1u64, 2u64, 19u32, numfmt::default_spec()); ⎇ a ∨ b { v.push(33u8); } ⇝ { }",
        "",
    ));
    for s in ["", "a", "Việt", "🦀🦀", "abcdefgh"] {
        for width in [0usize, 3, 7] {
            let pad = " ".repeat(width.saturating_sub(s.chars().count()));
            checks.push(expect_bytes(
                &format!(
                    "strutil::pad_left_bytes_into(&!v, {s:?}.as_bytes(), {width}usize, 32u8); strutil::pad_right_bytes_into(&!v, {s:?}.as_bytes(), {width}usize, 32u8);"
                ),
                &format!("{pad}{s}{s}{pad}"),
            ));
        }
    }
    run("writers", &program("{mem}", &checks), false);
}

#[test]
fn column_index_oracle() {
    let heads = ["ts", "level", "\"a,b\"", "\"q\"\"q\"", "", "level"];
    let names = ["ts", "level", "a,b", "q\"q", "", "missing"];
    let csv = format!("{}\nx,y\n", heads.join(","));
    let mut checks = Vec::new();
    for name in names {
        let want = match names.iter().position(|n| *n == name) {
            Some(i) if name != "missing" => format!("Some(i) ↦ i == {i}usize, None ↦ false"),
            _ => "None ↦ true, Some(_) ↦ false".into(),
        };
        checks.push((
            "μar ≔ Arena::new();".to_string(),
            format!(
                "⌥ csv::parse(&ar, {csv:?}.as_bytes(), 44u8) {{ Ok(t) ↦ ⌥ csv::column_index(&t, {name:?}) {{ {want} }}, Err(_) ↦ false }}"
            ),
        ));
    }
    run("column_index", &program("{mem}", &checks), false);
}
