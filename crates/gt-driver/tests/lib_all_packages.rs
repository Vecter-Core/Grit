//! Khi tắt llvm, chạy check và đối chiếu MIR với kết quả kỳ vọng.
//! Nạp chung để bắt cả xung đột D7 giữa các gói không phụ thuộc nhau (LB-1).
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::{Options, RunEnd, check, runner::run_main};
use gt_resolve::SourceInput;
use std::{fs, path::Path};

fn collect(dir: &Path, inputs: &mut Vec<SourceInput>) {
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if path.is_dir() {
            collect(&path, inputs);
        } else if path.extension().is_some_and(|s| s == "gt") {
            inputs.push(SourceInput {
                name: path.file_name().unwrap().to_str().unwrap().to_owned(),
                text: fs::read_to_string(path).unwrap(),
            });
        }
    }
}
#[test]
fn all_library_packages_work_together() {
    let mut inputs = Vec::new();
    let mut packages = Vec::new();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
    for entry in fs::read_dir(lib).unwrap() {
        let pkg = entry.unwrap().path();
        if pkg.ends_with("core") || !pkg.join("rig.toml").is_file() {
            continue;
        }
        packages.push(pkg.file_name().unwrap().to_str().unwrap().to_owned());
        collect(&pkg.join("src"), &mut inputs);
    }
    inputs.sort_by(|a, b| a.name.cmp(&b.name));
    let byte = b'A';
    let adler = ((1 + byte as u32) << 16) | (1 + byte as u32);
    let hash = (2166136261u32 ^ byte as u32).wrapping_mul(16777619);
    let mut sample = 0x9e3779b97f4a7c15u64;
    sample = (sample ^ (sample >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    sample = (sample ^ (sample >> 27)).wrapping_mul(0x94d049bb133111eb);
    sample ^= sample >> 31;
    let formatted = format!(r#"A\"A\"{:x}"#, 42);
    let src = format!(
        r#"ƒ main() → u64 ! {{mem}} {{
 ar ≔ Arena::new();
 docq ≔ ⌥ toml::parse(&ar,"[a.b]\nx=[1.25,true,]") {{ Ok(d) ↦ d, Err(_) ↦ {{ ⏎ 11u64; }} }};
 valq ≔ ⌥ toml::get(&docq,"a.b.x[1]") {{ Some(v) ↦ v, None ↦ {{ ⏎ 12u64; }} }};
 ⎇ valq.tree.as_bool(valq.node) ≠ Some(true) {{ ⏎ 13u64; }} ⇝ {{ }}
 ⎇ ¬gritlex::is_literal(87usize) {{ ⏎ 14u64; }} ⇝ {{ }}
 big_libo ≔ bigint::from_u64(&ar,1u64);
 cols_libo ≔ [true,false];
 tab_libo ≔ table::new(&ar,&cols_libo);
 ⌥ glob::matches("*","a") {{ Ok(true) ↦ {{}}, _ ↦ {{ ⏎ 1u64; }} }}
 μq ≔ collections::Deque::new(&ar);
 q.push_back(7u64); q.push_back(9u64);
 μout ≔ Vec::new(&ar);
 csv::write_field_into(&!out,"A".as_bytes(),44u8);
 json::write_string_into(&!out,"A");
 μrng ≔ random::SplitMix64::new(0u64);
 sample ≔ rng.next_u64();
 data_ ≔ [{byte}u8];
 μerrors_ ≔ 0u64;
 ⎇ ¬(q.len() == {count}usize ∧ q.pop_front() == Some(7u64) ∧ q.pop_front() == Some(9u64)) {{ errors_ ← errors_ + 1u64; }} ⇝ {{ }}
 ⎇ ¬(out.len() == {length}usize ∧ out.as_slice().starts_with("A\"A\"".as_bytes())) {{ errors_ ← errors_ + 2u64; }} ⇝ {{ }}
 ⎇ ¬(sample == {sample}u64) {{ errors_ ← errors_ + 4u64; }} ⇝ {{ }}
 ⎇ ¬(bitops::lo32(sample) == {low}u32) {{ errors_ ← errors_ + 8u64; }} ⇝ {{ }}
 ⎇ ¬(checksum::adler32(&data_[..1usize]) == {adler}u32) {{ errors_ ← errors_ + 16u64; }} ⇝ {{ }}
 ⎇ ¬(hashes::fnv1a32(&data_[..1usize]) == {hash}u32) {{ errors_ ← errors_ + 32u64; }} ⇝ {{ }}
 ⎇ ¬(encoding::hex_encoded_len(7usize) == Some({hex}usize)) {{ errors_ ← errors_ + 64u64; }} ⇝ {{ }}
 ⎇ ¬(std::is_ascii_ws(32u8) == {ws} ∧ ¬std::is_ascii_ws(65u8)) {{ errors_ ← errors_ + 128u64; }} ⇝ {{ }}
 ⎇ ¬(strutil::eq_ignore_ascii_case("A","a") == {equal} ∧ ¬strutil::eq_ignore_ascii_case("A","b")) {{ errors_ ← errors_ + 256u64; }} ⇝ {{ }}
 ⎇ numfmt::u64_into(&!out,42u64,16u32,false,numfmt::default_spec()) ∧ out.len() == {total}usize ∧ out.as_slice().starts_with("{formatted}".as_bytes()) {{ }} ⇝ {{ errors_ ← errors_ + 512u64; }}
 ⎇ datetime::days_from_civil(1970i64,2u32,1u32) == Some({january}i64) {{ }} ⇝ {{ errors_ ← errors_ + 1024u64; }}
 ⎇ intmath::isqrt(81u64) == 9u64 ∧ args::number("7",1usize,1u64,9u64) == Ok(7u64) {{ }} ⇝ {{ errors_ ← errors_ + 2048u64; }}
 errors_
}}"#,
        january = 31, // Tháng 1 có 31 ngày.
        total = 4 + format!("{:x}", 42).len(),
        count = [7u64, 9].len(),
        ws = b' '.is_ascii_whitespace(),
        equal = "A".eq_ignore_ascii_case("a"),
        length = "A".len() + r#""A""#.len(),
        low = sample as u32,
        hex = 7 * 2
    );
    inputs.push(SourceInput {
        name: "main.gt".into(),
        text: src.clone(),
    });
    run_library_sample(inputs, packages, src);
}

fn run_library_sample(inputs: Vec<SourceInput>, packages: Vec<String>, src: String) {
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
    for pkg in packages {
        assert!(
            src.match_indices(&format!("{pkg}::")).any(|(i, _)| src[..i]
                .chars()
                .next_back()
                .is_none_or(|c| c != '_' && !c.is_alphanumeric())),
            "Thiếu lời gọi cho {pkg}"
        );
    }
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = attestation(&res, &mir_dump(res.open_gate().unwrap()));
        let dir = lib_temp::TempDir::new(std::thread::current().name().unwrap_or("all"));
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
fn libq_byte_search_checked_arithmetic_and_toml() {
    let mut inputs = Vec::new();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
    for package in ["std", "intmath", "json", "toml", "csv"] {
        collect(&lib.join(package).join("src"), &mut inputs);
    }
    let src = r#"ƒ main() → u64 ! {mem} {
 ar ≔ Arena::new();
 bq ≔ "abc".as_bytes();
 ⎇ ¬bq.contains_byte(98u8) ∨ bq.contains_byte(0u8) ∨ ¬bq.contains("".as_bytes()) ∨ ¬bq.contains("bc".as_bytes()) ∨ bq.contains("ac".as_bytes()) { ⏎ 10u64; } ⇝ { }
 docq ≔ ⌥ toml::parse(&ar,"[a.b]\nx=[1.25,true,]") { Ok(d) ↦ d, Err(_) ↦ { ⏎ 11u64; } };
 ⎇ toml::get_table(&docq,"a").is_none() ∨ ¬toml::get_table(&docq,"a.b.x").is_none() { ⏎ 17u64; } ⇝ { }
 ⌥ toml::parse(&ar,"[a]\nx=1__2") { Err(e) ↦ { ⎇ e.row ≠ 2usize ∨ e.col ≠ 4usize { ⏎ 14u64; } ⇝ { } }, Ok(_) ↦ { ⏎ 15u64; } }
 ⌥ intmath::checked_div_i32(-7i32,3i32) { Ok(-2i32) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_div_i32(1i32,0i32) { Err(intmath::DivError::Zero) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_div_i32(0i32-2147483647i32-1i32,-1i32) { Err(intmath::DivError::Overflow) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_rem_i32(-7i32,3i32) { Ok(-1i32) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_rem_i32(1i32,0i32) { Err(intmath::DivError::Zero) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_rem_i32(0i32-2147483647i32-1i32,-1i32) { Err(intmath::DivError::Overflow) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_div_i64(-7i64,3i64) { Ok(-2i64) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_div_i64(1i64,0i64) { Err(intmath::DivError::Zero) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_div_i64(0i64-9223372036854775807i64-1i64,-1i64) { Err(intmath::DivError::Overflow) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_rem_i64(-7i64,3i64) { Ok(-1i64) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_rem_i64(1i64,0i64) { Err(intmath::DivError::Zero) ↦ {}, _ ↦ { ⏎ 16u64; } }
 ⌥ intmath::checked_rem_i64(0i64-9223372036854775807i64-1i64,-1i64) { Err(intmath::DivError::Overflow) ↦ {}, _ ↦ { ⏎ 16u64; } }

 μv ≔ Vec::new(&ar);
 parts ≔ ["".as_bytes()];
 csv::write_record_into(&!v,&parts,44u8);
 ⎇ ¬v.as_slice().equals("\"\"\r\n".as_bytes()) { ⏎ 18u64; } ⇝ { }
 0u64
}"#;
    inputs.push(SourceInput {
        name: "main.gt".into(),
        text: src.into(),
    });
    run_library_sample(inputs, vec![], src.into());
}

#[test]
fn libt_unicode_and_quoted_fields() {
    let mut inputs = Vec::new();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
    for package in ["std", "strutil", "csv", "gritlex", "toml", "json"] {
        collect(&lib.join(package).join("src"), &mut inputs);
    }
    inputs.push(SourceInput {
        name: "bits.gt".into(),
        text: "◈ ƒ one() → u64 ! ∅ { 1u64 }".into(),
    });
    let src = r##"ƒ main() → u64 ! {mem,div} {
 ar ≔ Arena::new();
 μv ≔ Vec::new(&ar);
 csv::write_quoted_field_into(&!v,"".as_bytes());
 csv::write_quoted_field_into(&!v,"abc".as_bytes());
 csv::write_quoted_field_into(&!v,"a\"b".as_bytes());
 ⎇ ¬v.as_slice().equals("\"\"\"abc\"\"a\"\"b\"".as_bytes()) { ⏎ bits::one(); } ⇝ { }
 ⌥ toml::parse(&ar,"# header\r\n\n[t]\nx=1\ninvalid") { Err(e) ↦ { ⎇ e.row ≠ 5usize ∨ e.col ≠ 1usize { ⏎ 13u64; } ⇝ { } }, Ok(_) ↦ { ⏎ 14u64; } }
 ⎇ ¬gritlex::is_xid_start(120u32) ∨ gritlex::is_xid_start(95u32) ∨ ¬gritlex::is_xid_continue(95u32) { ⏎ 2u64; } ⇝ { }
 ⎇ ¬gritlex::is_xid_start(1072u32) ∨ gritlex::is_xid_start(769u32) ∨ ¬gritlex::is_xid_continue(769u32) { ⏎ 3u64; } ⇝ { }
 ⎇ gritlex::unicode_script(120u32) ≠ Some(25usize) ∨ gritlex::unicode_script(1072u32) ≠ Some(8usize) { ⏎ 4u64; } ⇝ { }
 ⎇ gritlex::is_xid_continue(1114112u32) ∨ ¬gritlex::unicode_script(55296u32).is_none() { ⏎ 5u64; } ⇝ { }
 ⎇ ¬gritlex::is_nfc("é") ∨ ¬gritlex::is_nfkc("Việt") ∨ gritlex::is_nfkc("Ａ") { ⏎ 6u64; } ⇝ { }
 decomposed ≔ [101u8,204u8,129u8];
 bad ≔ [255u8];
 ⎇ ¬strutil::from_utf8(&ar,&bad).is_none() ∨ strutil::from_utf8(&ar,"".as_bytes()) ≠ Some("") { ⏎ 9u64; } ⇝ { }
 ⎇ strutil::from_utf8(&ar,"Việt".as_bytes()) ≠ Some("Việt") { ⏎ 10u64; } ⇝ { }
 complex_ ≔ [195u8,170u8,204u8,163u8];
 ⌥ strutil::from_utf8(&ar,&complex_) {
   Some(s) ↦ { ⎇ gritlex::is_nfc(s) { ⏎ 11u64; } ⇝ { } },
   None ↦ { ⏎ 12u64; }
 }
 ⌥ strutil::from_utf8(&ar,&decomposed) {
   Some(t) ↦ { ⎇ gritlex::is_nfc(t) ∨ gritlex::is_nfkc(t) { ⏎ 7u64; } ⇝ { } },
   None ↦ { ⏎ 8u64; }
 }
 0u64
}"##;
    inputs.push(SourceInput {
        name: "main.gt".into(),
        text: src.into(),
    });
    run_library_sample(inputs, Vec::new(), src.into());
}
