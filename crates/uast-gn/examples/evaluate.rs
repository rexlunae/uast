//! Evaluates the GN build at a source root and prints what it holds:
//! `cargo run --release --example evaluate -- <root> [build dir]`.
use std::time::Instant;
use uast_gn::{FileSystem, Settings, evaluate};

fn main() {
    let mut args = std::env::args().skip(1);
    let root = args.next().expect("a source root");
    let build_dir = args.next().unwrap_or_else(|| "out/Default".into());
    let started = Instant::now();
    match evaluate(Settings::new(&root, &build_dir), &mut FileSystem) {
        Ok(graph) => {
            let compiled = graph.targets.values().filter(|t| t.kind.compiles()).count();
            println!(
                "{} targets ({} compiled, {} by default), {} toolchains, in {:.1?}",
                graph.targets.len(),
                compiled,
                graph.default_targets.len(),
                graph.toolchains.len(),
                started.elapsed()
            );
        }
        Err(e) => {
            eprintln!("error after {:.1?}: {e}", started.elapsed());
            std::process::exit(1);
        }
    }
}
