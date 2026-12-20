#![forbid(unsafe_code)]
fn main() {
    let mut args = Vec::new();
    for (i, arg) in std::env::args_os().enumerate().skip(1) {
        match arg.into_string() {
            Ok(s) => args.push(s),
            Err(raw) => {
                eprintln!("rig: đối số thứ {i} không phải UTF-8: {raw:?}");
                std::process::exit(rig::cli::E_PROJECT);
            }
        }
    }
    std::process::exit(rig::cli::main(args));
}
