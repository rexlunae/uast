//! `preprocess FILE [-DNAME[=value]] [-Idir] [-isystem dir] [-x c++] [-include-defines FILE]`:
//! prints the preprocessed text, for comparing with a compiler's `-E -P`.
use std::path::{Path, PathBuf};
use uast_preprocessor::{Config, FileSystem, preprocess};

fn main() {
    let mut args = std::env::args().skip(1);
    let file = PathBuf::from(args.next().expect("file"));
    let mut config = Config::default();
    while let Some(arg) = args.next() {
        if let Some(d) = arg.strip_prefix("-D") {
            config.defines.push(d.to_string());
        } else if let Some(i) = arg.strip_prefix("-I") {
            config.include_dirs.push(i.into());
        } else if arg == "-isystem" {
            config.system_dirs.push(args.next().unwrap().into());
        } else if arg == "-x" {
            config.cplusplus = args.next().unwrap() == "c++";
        } else if arg == "-q" {
            let q = args.next().unwrap();
            let (k, v) = q.rsplit_once('=').unwrap();
            config.queries.insert(k.to_string(), v.parse().unwrap());
        } else if arg == "-defines" {
            // The output of `cc -dM -E`.
            for line in std::fs::read_to_string(args.next().unwrap())
                .unwrap()
                .lines()
            {
                if let Some(rest) = line.strip_prefix("#define ") {
                    let (name, value) = rest.split_once(' ').unwrap_or((rest, ""));
                    config.defines.push(format!("{name}={value}"));
                }
            }
        }
    }
    match preprocess(Path::new(&file), &config, &mut FileSystem) {
        Ok(out) => println!("{}", out.text),
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
