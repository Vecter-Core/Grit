//! Khi tắt llvm, chạy check và đối chiếu MIR với kết quả kỳ vọng.
//! Nạp chung để bắt cả xung đột D7 giữa các gói không phụ thuộc nhau (LB-1).
#[cfg(feature = "llvm")]
#[path = "support/lib_temp.rs"]
mod lib_temp;
use gt_driver::{Options, RunEnd, check, runner::run_main};
use gt_resolve::SourceInput;
use std::{fs, path::Path};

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
        for file in fs::read_dir(pkg.join("src")).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_some_and(|s| s == "gt") {
                inputs.push(SourceInput {
                    name: path.file_name().unwrap().to_str().unwrap().to_owned(),
                    text: fs::read_to_string(path).unwrap(),
                });
            }
        }
    }
    inputs.sort_by(|a, b| a.name.cmp(&b.name));
    let byte = b'A';
    let adler = ((1 + byte as u32) << 16) | (1 + byte as u32);
    let hash = (2166136261u32 ^ byte as u32).wrapping_mul(16777619);
    let mut sample = 0x9e3779b97f4a7c15u64;
    sample = (sample ^ (sample >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    sample = (sample ^ (sample >> 27)).wrapping_mul(0x94d049bb133111eb);
    sample ^= sample >> 31;
    let src = format!(
        r#"ƒ main() → u64 ! {{mem}} {{
 ar ≔ Arena::new();
 μq ≔ collections::Deque::new(&ar);
 q.push_back(7u64);
 μout ≔ Vec::new(&ar);
 json::write_string_into(&!out,"A");
 μrng ≔ random::SplitMix64::new(0u64);
 sample ≔ rng.next_u64();
 data_ ≔ [{byte}u8];
 ⎇ q.len() == {count}usize ∧ out.len() == {length}usize
 ∧ sample == {sample}u64
 ∧ bitops::lo32(sample) == {low}u32
 ∧ checksum::adler32(&data_[..1usize]) == {adler}u32
 ∧ hashes::fnv1a32(&data_[..1usize]) == {hash}u32
 ∧ encoding::hex_encoded_len(7usize) == Some({hex}usize)
 ∧ std::is_ascii_ws(32u8) == {ws}
 ∧ strutil::eq_ignore_ascii_case("A","a") == {equal} {{ 1u64 }} ⇝ {{ 0u64 }}
}}"#,
        count = [7u64].len(),
        ws = b' '.is_ascii_whitespace(),
        equal = "A".eq_ignore_ascii_case("a"),
        length = r#""A""#.len(),
        low = sample as u32,
        hex = 7 * 2
    );
    inputs.push(SourceInput {
        name: "main.gt".into(),
        text: src.clone(),
    });
    let mut res = check(&inputs, &Options::default()).unwrap();
    for d in &res.report.diagnostics {
        assert!(
            !d.code.as_str().starts_with('E'),
            "{} {}",
            d.code.as_str(),
            d.message
        );
    }
    for pkg in packages {
        assert!(src.contains(&format!("{pkg}::")), "Thiếu lời gọi cho {pkg}");
    }
    #[cfg(feature = "llvm")]
    {
        use gt_driver::pipeline::{attestation, mir_dump};
        let att = attestation(&res, &mir_dump(res.open_gate().unwrap()));
        let dir = lib_temp::TempDir::new("all");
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
        assert_eq!(run.value.unwrap().trim(), "1");
    }
    let run = run_main(res.take_gated().unwrap());
    assert_eq!(run.end, RunEnd::Normal);
    assert!(
        run.value.as_deref().unwrap().starts_with("Int(1,"),
        "{:?}",
        run.value
    );
}
