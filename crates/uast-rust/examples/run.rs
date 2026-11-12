//! Runs a Rust program's `main` in the evaluator: `run <file> [args...]`,
//! with this process's environment and working directory.

fn main() {
    let mut args = std::env::args().skip(1);
    let file = args.next().expect("a Rust file to run");
    let mut host = uast_rust::RustHost::default();
    host.passthrough = true;
    match uast_rust::run(std::path::Path::new(&file), host) {
        Ok(finished) => std::process::exit(finished.status),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
}
