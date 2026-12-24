//! GRIT_DIFGEN_SEED chọn hạt đầu, GRIT_DIFGEN_N chọn số chương trình mỗi bộ.
//! GRIT_DIFGEN_GRITC chỉ dùng khi chạy tay để thử lại bản cũ hoặc đột biến.
#![cfg(feature = "llvm")]
use std::{env, fs, process::Command};

#[path = "difgen/temps.rs"]
mod temps;
#[path = "difgen/wide.rs"]
mod wide;
#[path = "difgen/xrc.rs"]
mod xrc;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // SplitMix64, kể cả hạt 0.
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn setting(name: &str, default: u64) -> u64 {
    env::var_os(name).map_or(default, |v| v.to_str().unwrap().parse().unwrap())
}

type Generator<const K: usize> = fn(&mut Rng, u64, &mut [usize; K]) -> (String, u32);
fn batch<const K: usize>(name: &str, profiles: &[&str], generate: Generator<K>) {
    let start = setting("GRIT_DIFGEN_SEED", 621224);
    let n = setting("GRIT_DIFGEN_N", 24);
    assert!(n > 0);
    let compiler =
        env::var_os("GRIT_DIFGEN_GRITC").unwrap_or_else(|| env!("CARGO_BIN_EXE_gritc").into());
    let rt = gt_driver::native::runtime_lib_path().unwrap();
    let dir = env::temp_dir().join(format!("difgen-{name}-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("case.gt");
    let mut counts = [0; K];
    let mut passed = 0;
    for i in 0..n {
        let seed = start.wrapping_add(i);
        let (src, want) = generate(&mut Rng(seed), seed, &mut counts);
        fs::write(&path, &src).unwrap();
        let mut ok = true;
        for &profile in profiles {
            // gritc run tự chọn đuôi exe.
            let mut cmd = Command::new(&compiler);
            cmd.env("GRIT_RT_LIB", &rt).arg("run");
            if profile == "interpreter" {
                cmd.arg("--backend=interpreter");
            } else {
                cmd.arg("--backend=llvm")
                    .arg(format!("--profile={profile}"));
            }
            let out = cmd.arg(&path).output().unwrap();
            let result = format!(
                "{}\n{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let got = result.lines().find_map(|line| {
                let (_, value) = line.split_once("main trả về ")?;
                let number = value
                    .strip_prefix("Int(")
                    .and_then(|v| v.split_once(','))
                    .map_or(value, |(v, _)| v);
                number.trim().parse::<u32>().ok()
            });
            if !out.status.success() || got != Some(want) {
                eprintln!(
                    "{name} seed={seed} profile={profile} expected={want} {}\n{result}\n{src}",
                    out.status
                );
                ok = false;
            }
        }
        passed += u64::from(ok);
    }
    fs::remove_dir_all(dir).unwrap();
    eprintln!(
        "{name} seed={start} n={n} mismatches={} coverage={counts:?}",
        n - passed
    );
    assert_eq!(passed, n);
    if start == 621224 && n >= 24 {
        assert!(counts.iter().all(|&c| c > 0), "{counts:?}");
    }
}

#[test]
fn difgen_temporary_drops() {
    batch("temps", &["dev", "release-o2"], temps::generate);
}

#[test]
fn difgen_wide_enums() {
    batch(
        "wide",
        &["interpreter", "dev", "release", "release-o2"],
        wide::generate,
    );
}

#[test]
fn difgen_xrc_backends() {
    batch("xrc", &["interpreter", "dev", "release-o2"], xrc::generate);
}
