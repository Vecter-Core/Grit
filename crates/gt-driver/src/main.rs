#![forbid(unsafe_code)]
fn main() {
    let Ok(args) = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect::<Result<Vec<_>, _>>()
    else {
        eprintln!("gritc: đối số không phải UTF-8");
        std::process::exit(3);
    };
    std::process::exit(gt_driver::cli::main(args));
}
