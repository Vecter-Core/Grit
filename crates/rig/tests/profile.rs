//! `rig build|run --profile=…` chuyển đúng hồ sơ tối ưu của gritc; mặc định vẫn `dev`.
#![cfg(feature = "llvm")]
use std::path::Path;
use std::process::{Command, Output};

fn rig(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rig"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("chạy rig")
}

#[test]
fn build_and_run_accept_the_gritc_profiles() {
    let root = std::env::temp_dir().join(format!("rig-profile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("tạo thư mục");
    assert_eq!(rig(&root, &["new", "p"]).status.code(), Some(0));
    let dir = root.join("p");
    let exe = dir.join("target").join("p.exe");
    let dev = rig(&dir, &["run"]);
    assert_eq!(dev.status.code(), Some(0), "{dev:?}");
    let dev_bytes = std::fs::read(&exe).expect("exe dev");
    for profile in ["--profile=release", "--profile=release-o2"] {
        let r = rig(&dir, &["run", profile]);
        assert_eq!(r.status.code(), Some(0), "{profile}: {r:?}");
        assert_eq!(r.stdout, dev.stdout, "{profile}");
        assert_ne!(std::fs::read(&exe).expect("exe"), dev_bytes, "{profile}");
    }
    assert_eq!(
        rig(&dir, &["build", "--profile=dev"]).status.code(),
        Some(0)
    );
    assert_eq!(std::fs::read(&exe).expect("exe"), dev_bytes);
    // hồ sơ lạ và lệnh không dựng exe: dùng sai, không lặng lẽ bỏ qua
    for args in [
        &["build", "--profile=fast"][..],
        &["check", "--profile=release"][..],
    ] {
        assert_eq!(rig(&dir, args).status.code(), Some(12), "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&root);
}
