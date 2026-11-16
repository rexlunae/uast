//! Runs a Rust program's `main` in the evaluator:
//! `run [--extern name=root.rs[:feature,...]]... <file> [args...]`, with
//! this process's environment and working directory. Each `--extern` is a
//! crate the program depends on, listed before the crates that use it.

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    let mut dependencies = vec![];
    while args.peek().is_some_and(|a| a == "--extern") {
        args.next();
        let spec = args.next().expect("--extern name=root.rs[:features]");
        let (name, rest) = spec.split_once('=').expect("--extern name=root.rs");
        let (root, features) = match rest.split_once(':') {
            Some((root, features)) => (
                root,
                features.split(',').map(str::to_string).collect::<Vec<_>>(),
            ),
            None => (rest, vec![]),
        };
        dependencies.push((name.to_string(), root.into(), features));
    }
    let file = args.next().expect("a Rust file to run");
    let mut host = uast_rust::RustHost::default();
    host.passthrough = true;
    match uast_rust::run_crates(std::path::Path::new(&file), &dependencies, host) {
        Ok(finished) => std::process::exit(finished.status),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
}
