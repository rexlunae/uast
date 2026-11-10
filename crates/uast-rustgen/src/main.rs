//! `uast-rustgen`: compile a UAST into Rust, or fail saying why.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use uast_rustgen::{Error, RustProgram};

const USAGE: &str = "\
Usage: uast-rustgen [--source FILE] [--output DIR [--name NAME]] [INPUT]

Compile a UAST into Rust. INPUT (default: standard input, also `-`) is either
UAST notation or a serde-JSON `Uast`. Notation carries its own text; a JSON
tree's spans index the source it was parsed from, given with --source.

Without --output, writes main.rs to standard output. With --output, creates
DIR as a Cargo package (Cargo.toml and src/main.rs); DIR must not exist.

Exits 1, writing nothing, when the UAST cannot be translated exactly.";

struct Arguments {
    input: Option<PathBuf>,
    source: Option<PathBuf>,
    output: Option<PathBuf>,
    name: Option<String>,
}

fn main() -> ExitCode {
    let arguments = match parse_arguments(std::env::args().skip(1)) {
        Ok(Some(arguments)) => arguments,
        Ok(None) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn parse_arguments(mut args: impl Iterator<Item = String>) -> Result<Option<Arguments>, String> {
    let mut parsed = Arguments {
        input: None,
        source: None,
        output: None,
        name: None,
    };
    while let Some(arg) = args.next() {
        let mut value = |flag: &str| args.next().ok_or_else(|| format!("{flag} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--source" => parsed.source = Some(value("--source")?.into()),
            "--output" | "-o" => parsed.output = Some(value("--output")?.into()),
            "--name" => parsed.name = Some(value("--name")?),
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(format!("unknown option {flag}"));
            }
            input => {
                if parsed.input.replace(input.into()).is_some() {
                    return Err("only one INPUT may be given".into());
                }
            }
        }
    }
    if parsed.name.is_some() && parsed.output.is_none() {
        return Err("--name needs --output".into());
    }
    Ok(Some(parsed))
}

fn run(arguments: &Arguments) -> Result<(), String> {
    let input = match arguments.input.as_deref() {
        None => read_stdin()?,
        Some(path) if path.as_os_str() == "-" => read_stdin()?,
        Some(path) => std::fs::read_to_string(path)
            .map_err(|e| format!("error: cannot read {}: {e}", path.display()))?,
    };
    let is_json = matches!(input.trim_start().chars().next(), Some('{' | '"'));
    let (result, source) = if is_json {
        let source = match &arguments.source {
            Some(path) => std::fs::read_to_string(path)
                .map_err(|e| format!("error: cannot read {}: {e}", path.display()))?,
            None => String::new(),
        };
        (uast_rustgen::compile_json(&input, &source), source)
    } else {
        if arguments.source.is_some() {
            return Err(
                "error: --source applies to JSON input; notation carries its own text".into(),
            );
        }
        (uast_rustgen::compile_notation(&input), input.clone())
    };
    let program = result.map_err(|e| report(&e, &source))?;
    match &arguments.output {
        None => std::io::stdout()
            .write_all(program.main_rs.as_bytes())
            .map_err(|e| format!("error: cannot write output: {e}")),
        Some(dir) => write_package(dir, arguments.name.as_deref(), &program),
    }
}

fn read_stdin() -> Result<String, String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("error: cannot read standard input: {e}"))?;
    Ok(input)
}

fn write_package(
    dir: &std::path::Path,
    name: Option<&str>,
    program: &RustProgram,
) -> Result<(), String> {
    let name = match name {
        Some(name) => name.to_string(),
        None => dir
            .file_name()
            .and_then(|n| n.to_str())
            .map(package_name)
            .ok_or_else(|| {
                format!(
                    "error: cannot derive a package name from {}; pass --name",
                    dir.display()
                )
            })?,
    };
    if dir.exists() {
        return Err(format!(
            "error: {} already exists; choose a new directory",
            dir.display()
        ));
    }
    let src = dir.join("src");
    std::fs::create_dir_all(&src)
        .map_err(|e| format!("error: cannot create {}: {e}", src.display()))?;
    std::fs::write(dir.join("Cargo.toml"), program.cargo_toml(&name))
        .and_then(|()| std::fs::write(src.join("main.rs"), &program.main_rs))
        .map_err(|e| format!("error: cannot write the package: {e}"))?;
    println!("Created {}", dir.display());
    Ok(())
}

fn package_name(dir: &str) -> String {
    let name: String = dir
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name
    } else {
        format!("uast_{name}")
    }
}

/// Renders an error with line:column positions when the source is known.
fn report(error: &Error, source: &str) -> String {
    let mut message = format!("error: {error}");
    let located: Vec<String> = error
        .spans()
        .into_iter()
        .filter_map(|span| {
            let start = usize::try_from(span.start).ok()?;
            let prefix = source.get(..start)?;
            let line = prefix.matches('\n').count() + 1;
            let column = prefix.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
            Some(format!("  at {line}:{column}"))
        })
        .collect();
    if !located.is_empty() && !source.is_empty() {
        message.push('\n');
        message.push_str(&located.join("\n"));
    }
    message
}
