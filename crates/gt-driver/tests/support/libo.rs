#[path = "lib_temp.rs"]
mod lib_temp;
use gt_driver::{
    Options, check,
    pipeline::{attestation, mir_dump},
};
use gt_resolve::SourceInput;
use std::{fs, process::Command};

pub fn run(pkg: &str, body: &str, input: &str) -> Vec<u8> {
    let dir = lib_temp::TempDir::new(pkg);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib");
    let mut sources = vec![];
    for file in [
        "std/src/std.gt",
        "std/src/std_ord.gt",
        "std/src/std_ord_int.gt",
        &format!("{pkg}/src/{pkg}.gt"),
    ] {
        sources.push(SourceInput {
            name: file.split('/').next_back().unwrap().into(),
            text: fs::read_to_string(root.join(file)).unwrap(),
        });
    }
    let main = r#"
ƒ main() ! {io,mem,div} {
 inp ≔ root_in(); out ≔ root_out(); pool ≔ Arena::new();
 data ≔ ⌥ inp.read_all() { Ok(f) ↦ f.bytes(), Err(_) ↦ core::abort("stdin") };
 txt ≔ ⌥ Text::from_utf8(&pool,data) { Some(v) ↦ v, None ↦ core::abort("utf8") };
 s ≔ txt.as_str(); μi ≔ 0usize; μstart ≔ 0usize; μmid ≔ 0usize;
 ⟳ i < data.len() ↓ data.len() - i {
 ⎇ data[i] == 32u8 { mid ← i; } ⇝ {}
 ⎇ data[i] == 10u8 {
 a ≔ Arena::new();
 row(&a,&out,s.slice(start,mid),s.slice(mid + 1usize,i));
 start ← i + 1usize;
 } ⇝ {}
 i ← i + 1usize;
 }
}
"#;
    sources.push(SourceInput {
        name: "main.gt".into(),
        text: format!("{body}\n{main}"),
    });
    let res = check(&sources, &Options::default()).unwrap();
    for d in &res.report.diagnostics {
        if d.code.as_str().starts_with('E') {
            eprintln!("{} {}", d.code.as_str(), d.message);
        }
    }
    let art = res.open_gate().unwrap();
    let att = attestation(&res, &mir_dump(art));
    let exe = dir.join("test.exe");
    gt_driver::native::build_exe_profile(art, &exe, true, &att, gt_codegen_llvm::Opt::Dev).unwrap();
    let path = dir.join("stdin");
    fs::write(&path, input).unwrap();
    let r = Command::new(exe)
        .stdin(fs::File::open(path).unwrap())
        .output()
        .unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    r.stdout
}
